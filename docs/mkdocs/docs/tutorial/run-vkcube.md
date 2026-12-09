---
tags:
  - tutorial
  - rootfs
  - vulkan
  - bubblewrap
  - docker
  - multilib
---

# Run vkcube with the GPU Capsule

In this tutorial we will build a driverless rootfs and a driverless Docker image. We will watch `vkcube` fail in both and then capture the host's GPU stack against each rootfs. Then we will run the same `vkcube` under bubblewrap and under Docker and watch it render. By the end you will have seen FlatCapsule do its core job: make a hardware-accelerated 3D application work inside a sandboxed rootfs that carries no drivers of its own.

## Before we start

Work in a fresh directory, with a working GPU on the host (if `vkcube` runs natively on your machine, you have what you need). Both paths need FlatCapsule. The [Bubblewrap](#bubblewrap) path also needs FlatRoot, `bwrap`, and `jq`. The [Docker](#docker) path needs Docker and `jq`.

### Get FlatCapsule

Download the latest FlatCapsule release for your host architecture and mark it executable:

```bash
wget -O ./flatcapsule {{ FLATCAPSULE_RELEASE_URL }}/flatcapsule-linux-$(uname -m)
chmod +x ./flatcapsule
```

## Bubblewrap

### Get FlatRoot

Download the latest FlatRoot release for your host architecture and mark it executable:

```bash
wget -O ./flatroot {{ FLATROOT_RELEASE_URL }}/flatroot-linux-$(uname -m)
chmod +x ./flatroot
```

### Install bubblewrap and jq

bubblewrap (`bwrap`) provides the sandbox. `jq` reads the paths FlatCapsule records in the manifest. Both come in every modern Linux distribution's package archive:

```bash
sudo apt install bubblewrap jq     # Debian / Ubuntu
sudo dnf install bubblewrap jq     # Fedora / RHEL
sudo pacman -S bubblewrap jq       # Arch
```

??? note "32-bit (i386) alternative: host precondition"

    FlatCapsule captures whatever GPU stack exists on the host for the rootfs's architecture. If your host has only 64-bit graphics drivers installed — the default on most desktop distributions — the i386 closure walks but every seed soname resolves to nothing, the captured-libs directory comes out empty, and the final step's binds do nothing.

    Check whether your host has at least one i386 Vulkan ICD before continuing:

    ```bash
    ls /usr/lib/i386-linux-gnu/libvulkan_intel.so 2>/dev/null \
      || ls /usr/lib/i386-linux-gnu/libvulkan_radeon.so 2>/dev/null \
      || ls /usr/lib/i386-linux-gnu/libGLX_nvidia.so.0 2>/dev/null
    ```

    If nothing comes back, install your distro's 32-bit graphics stack through whatever mechanism your distro provides (Debian/Ubuntu via i386 multiarch, Arch via the `multilib` repo, and so on) — that part is outside FlatCapsule's scope.

### Build the rootfs

Install a minimal Debian Bookworm rootfs with `vkcube` and the Vulkan loader, but no GPU driver ICDs:

```bash
./flatroot --from debian:bookworm install -o ./gpu-rootfs vulkan-tools
```

FlatRoot resolves dependencies and downloads the packages in parallel. It then extracts them into `./gpu-rootfs`. The extracted tree contains the Vulkan loader (`libvulkan1`), `vkcube` itself, the X11 client libraries, glibc, and the rest of the minimal Debian base.

??? note "32-bit (i386) alternative"

    Pass `--arch i686` to fetch i386 packages from Debian's archive instead of the host's native architecture:

    ```bash
    ./flatroot --from debian:bookworm --arch i686 install -o ./gpu-rootfs vulkan-tools
    ```

    The result is the same kind of rootfs — Vulkan loader, `vkcube`, X11 client libraries, glibc, the minimal Debian base — but every binary and every shared library is 32-bit ELF. The rootfs's PT_INTERP path is `/lib/ld-linux.so.2`, not `/lib64/ld-linux-x86-64.so.2`.

### Try vkcube without FlatCapsule

Sandbox into the rootfs with bubblewrap and run vkcube:

```bash
bwrap \
  --bind ./gpu-rootfs / \
  --proc /proc \
  --dev /dev \
  --dev-bind /dev/dri /dev/dri \
  --ro-bind /sys /sys \
  --tmpfs /tmp \
  --ro-bind /tmp/.X11-unix /tmp/.X11-unix \
  --setenv DISPLAY "${DISPLAY}" \
  -- /usr/bin/vkcube
```

vkcube fails. You will see something like *"Cannot find a compatible Vulkan installable client driver"* or *"vkEnumeratePhysicalDevices reported zero accessible devices"*.

This state has no drivers. The next step fixes it.

### Capture the host's GPU stack

Run FlatCapsule against the rootfs and the host:

```bash
./flatcapsule generate \
  ./gpu-rootfs \
  ./capture \
  --host / \
  --host-prefix /run/host \
  --kind gpu
```

`--kind gpu` restricts the capture to the GPU stack. `--host-prefix /run/host` tells FlatCapsule the sandbox-side path where the consumer will bind the host filesystem. FlatCapsule emits captured-libs symlink targets with that prefix. Pick whatever path your consumer will use. The same prefix must appear on both sides: the `--ro-bind` destination below and the `--host-prefix` here.

Output looks like:

```
flatcapsule: kinds: gpu
flatcapsule: arches: x86_64-linux-gnu
flatcapsule: x86_64-linux-gnu: 58 captured, ld-linux override = /usr/lib/x86_64-linux-gnu/ld-linux-x86-64.so.2
flatcapsule: wrote manifest to ./capture/manifest.json
```

Look at the manifest:

```bash
cat ./capture/manifest.json
```

The manifest carries one entry per architecture. Each entry gives the captured-libs directory path, the rootfs's PT_INTERP destination, and the relative path to the rewritten ICD directory, alongside the host's ld-linux path when the capture took it.

### Run vkcube with the captured stack

FlatCapsule's manifest describes the bind operations to layer on top of the basic sandbox. It binds the host filesystem at `/run/host` and the captured-libs directory inside the sandbox, then prepends the captured directory to `LD_LIBRARY_PATH`. It binds the rewritten ICD directory at `/etc/vulkan/icd.d/`. When the capture took the host's libc, it also binds the host's ld-linux over the rootfs's PT_INTERP target.

That last bind has two complications. FlatCapsule records `path_file_ld_linux_override` when the host's libc wins the comparison. When the rootfs already carries an equal-or-newer glibc, the manifest stores `null` and leaves no loader to override. Bubblewrap also cannot bind onto `/lib64/ld-linux-x86-64.so.2`: that path on Debian points through a symlink, and bwrap fails when it tries to create a file inside a symlinked directory. The destination must instead name the canonical real-file path that the symlink chain resolves to.

Build the bwrap arguments as an array, then append the ld-linux bind when the manifest carries one:

```bash
bwrap_args=(
  --bind ./gpu-rootfs /
  --proc /proc
  --dev /dev
  --dev-bind /dev/dri /dev/dri
  --ro-bind /sys /sys
  --tmpfs /tmp
  --ro-bind /tmp/.X11-unix /tmp/.X11-unix
  --setenv DISPLAY "${DISPLAY}"
  --ro-bind / /run/host
  --ro-bind ./capture/lib/x86_64-linux-gnu /usr/lib/flatcapsule/x86_64-linux-gnu
  --ro-bind ./capture/etc/vulkan/icd.d /etc/vulkan/icd.d
  --setenv LD_LIBRARY_PATH /usr/lib/flatcapsule/x86_64-linux-gnu
)

# jq prints "null" when libc was not captured (e.g. a rootfs whose glibc is
# newer than the host's); only when it is a real path is there a loader to override.
ld_linux_src=$(jq -r '.archs[] | select(.tuple=="x86_64-linux-gnu") | .path_file_ld_linux_override' ./capture/manifest.json)
if [ "$ld_linux_src" != "null" ]; then
  # ld_linux_dest is where the kernel actually opens ld-linux at execve time,
  # the canonical real-file path the rootfs's PT_INTERP symlink chain resolves to.
  ld_linux_dest=$(bwrap --bind ./gpu-rootfs / -- readlink -f /lib64/ld-linux-x86-64.so.2)
  bwrap_args+=( --ro-bind "$ld_linux_src" "$ld_linux_dest" )
fi

bwrap "${bwrap_args[@]}" -- /usr/bin/vkcube
```

A spinning cube appears. vkcube prints `Selected GPU 0: <your GPU>` and renders.

FlatCapsule adds these binds:

- `--ro-bind / /run/host`: exposes the host filesystem at `/run/host` so the captured symlinks resolve.
- `--ro-bind ./capture/lib/x86_64-linux-gnu /usr/lib/flatcapsule/x86_64-linux-gnu`: places the captured-libs directory inside the sandbox at a known path.
- `--setenv LD_LIBRARY_PATH …`: tells the linker to find captured libraries before it reaches the rootfs's own library tree.
- `--ro-bind ./capture/etc/vulkan/icd.d /etc/vulkan/icd.d`: gives the Vulkan loader the rewritten ICD manifests, replacing the rootfs's empty directory.
- `--ro-bind "$ld_linux_src" "$ld_linux_dest"` adds the conditional bind when `path_file_ld_linux_override` holds a path. It overrides the rootfs's ld-linux with the host's and preserves the matched-pair invariant.

The same rootfs that failed two steps ago renders now, with the same files, the same Vulkan loader, and the same `vkcube` binary. The bind operations let `ld.so` find the host's drivers through the captured-libs directory, and the rewritten ICD manifests let the Vulkan loader pick the right driver.

??? note "32-bit (i386) alternative"

    The capture command is unchanged — FlatCapsule reads the architecture from the rootfs — but it reports the `i386-linux-gnu` tuple, and the rootfs's PT_INTERP is the 32-bit loader `/lib/ld-linux.so.2`, not `/lib64/ld-linux-x86-64.so.2`. The run uses the same array-plus-conditional shape with those two substitutions:

    ```bash
    bwrap_args=(
      --bind ./gpu-rootfs /
      --proc /proc
      --dev /dev
      --dev-bind /dev/dri /dev/dri
      --ro-bind /sys /sys
      --tmpfs /tmp
      --ro-bind /tmp/.X11-unix /tmp/.X11-unix
      --setenv DISPLAY "${DISPLAY}"
      --ro-bind / /run/host
      --ro-bind ./capture/lib/i386-linux-gnu /usr/lib/flatcapsule/i386-linux-gnu
      --ro-bind ./capture/etc/vulkan/icd.d /etc/vulkan/icd.d
      --setenv LD_LIBRARY_PATH /usr/lib/flatcapsule/i386-linux-gnu
    )

    ld_linux_src=$(jq -r '.archs[] | select(.tuple=="i386-linux-gnu") | .path_file_ld_linux_override' ./capture/manifest.json)
    if [ "$ld_linux_src" != "null" ]; then
      ld_linux_dest=$(bwrap --bind ./gpu-rootfs / -- readlink -f /lib/ld-linux.so.2)
      bwrap_args+=( --ro-bind "$ld_linux_src" "$ld_linux_dest" )
    fi

    bwrap "${bwrap_args[@]}" -- /usr/bin/vkcube
    ```

    This renders only if the host precondition from the start of the tutorial held — the host actually carries a 32-bit GPU stack for FlatCapsule to capture. If the capture came back empty (`i386-linux-gnu: 0 captured`), no rewritten ICD directory is written, so the `--ro-bind ./capture/etc/vulkan/icd.d` line fails on the missing path — revisit the i386 host precondition above rather than the binds here.

## Docker

Docker runs the captured stack as a container. The bundle takes the form of a regular image, so the resolver needs the image's filesystem exported once. The same manifest then drives `docker run` instead of `bwrap`.

### Build the image

Create `Dockerfile.vkcube`:

```dockerfile
FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends vulkan-tools
```

`--no-install-recommends` keeps a driver ICD out of the image. Build it:

```bash
docker build -f Dockerfile.vkcube -t vkcube-rootfs .
```

### Try the image without FlatCapsule

Run the image with the host GPU and display, but no capture:

```bash
docker run --rm --device /dev/dri \
  -e DISPLAY="$DISPLAY" \
  -v /tmp/.X11-unix:/tmp/.X11-unix:ro \
  -e XAUTHORITY=/root/.Xauthority \
  -v "$HOME/.Xauthority:/root/.Xauthority:ro" \
  vkcube-rootfs /usr/bin/vkcube
```

vkcube fails with the same missing-ICD message as the bubblewrap baseline. That failure proves the image carries no driver.

### Export the image rootfs

`flatcapsule generate` reads a rootfs directory, so export the image's filesystem once:

```bash
mkdir -p ./img-rootfs
cid=$(docker create vkcube-rootfs)
docker export "$cid" | tar -C ./img-rootfs -x
docker rm "$cid"
```

### Capture against the image rootfs

```bash
./flatcapsule generate ./img-rootfs ./capture-docker \
  --host / \
  --host-prefix /run/host \
  --kind gpu
```

Keep `--host-prefix /run/host`: the Docker run below binds the host filesystem at that path, as the bubblewrap run does.

### Run vkcube in the container

The manifest records the architecture, the captured-libs directory, the conditional ld-linux override, and a `binds` list. Read the fields:

```bash
tuple=$(jq -r '.archs[0].tuple' ./capture-docker/manifest.json)
lib_rel=$(jq -r '.archs[0].path_dir_lib' ./capture-docker/manifest.json)
ld_src=$(jq -r '.archs[0].path_file_ld_linux_override' ./capture-docker/manifest.json)
ld_dst=$(jq -r '.archs[0].path_file_pt_interp_canonical' ./capture-docker/manifest.json)
```

Each `binds` entry names a source under the capture directory and one or more sandbox destinations. The GPU entries cover the rewritten ICD directory and the GBM tree, so build the mount arguments from the list rather than from a hardcoded path:

```bash
bind_opt=()
while IFS=$'\t' read -r src dst; do
  bind_opt+=(-v "$PWD/capture-docker/$src:$dst:ro")
done < <(jq -r '.binds[] | select(.kind=="gpu") | .path_rel_src as $s | .paths_dst[] | "\($s)\t\(.)"' ./capture-docker/manifest.json)

ld_opt=()
if [ "$ld_src" != "null" ]; then ld_opt=(-v "$ld_src:$ld_dst:ro"); fi
```

Then run:

```bash
docker run --rm --device /dev/dri \
  -e DISPLAY="$DISPLAY" \
  -v /tmp/.X11-unix:/tmp/.X11-unix:ro \
  -e XAUTHORITY=/root/.Xauthority \
  -v "$HOME/.Xauthority:/root/.Xauthority:ro" \
  -v /:/run/host:ro \
  -v "$PWD/capture-docker/$lib_rel:/usr/lib/flatcapsule/$tuple:ro" \
  -e LD_LIBRARY_PATH="/usr/lib/flatcapsule/$tuple" \
  "${bind_opt[@]}" \
  "${ld_opt[@]}" \
  vkcube-rootfs /usr/bin/vkcube
```

A spinning cube appears, with the same `Selected GPU 0` line as the bubblewrap run. The same capture could drive another consumer unchanged, because the manifest records the decisions and leaves their application to that consumer. `docker/validate-docker-vkcube.sh` runs this whole sequence as a script.

## Clean up

Remove both rootfs trees, both capture directories, the image, the Dockerfile, and the binaries:

```bash
docker rmi vkcube-rootfs
rm -rf ./gpu-rootfs ./img-rootfs ./capture ./capture-docker ./flatroot ./flatcapsule ./Dockerfile.vkcube
```

## What we did

- Built a driverless Debian rootfs and a driverless Docker image.
- Watched `vkcube` fail in both because neither carried a driver.
- Ran FlatCapsule against each rootfs and the host.
- Ran `vkcube` with the manifest's binds under bubblewrap and under Docker, and watched both render against the host's GPU.

<!-- vale off -->
--8<-- "_glossary.md"
<!-- vale on -->
