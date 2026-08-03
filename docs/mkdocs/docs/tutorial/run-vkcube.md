---
tags:
  - tutorial
  - rootfs
  - vulkan
  - bubblewrap
  - multilib
---

# Run vkcube with the GPU Capsule

In this tutorial we will build a Debian rootfs that does not ship GPU drivers, watch `vkcube` fail to render inside it, run FlatCapsule to capture the host's GPU stack against the rootfs's view, and then watch the same `vkcube` render against the host's hardware. By the end you will have seen FlatCapsule do its core job — making a hardware-accelerated 3D application work inside a sandboxed rootfs that ships no drivers of its own.

## Before we start

Work in a fresh directory. You will need three pieces of tooling on the host, plus a working GPU on the host (if `vkcube` runs natively on your machine, you have what you need).

### Get FlatRoot

Download the latest FlatRoot release for your host architecture and mark it executable:

```bash
wget -O ./flatroot {{ FLATROOT_RELEASE_URL }}/flatroot-linux-$(uname -m)
chmod +x ./flatroot
```

### Get FlatCapsule

Download the latest FlatCapsule release the same way:

```bash
wget -O ./flatcapsule {{ FLATCAPSULE_RELEASE_URL }}/flatcapsule-linux-$(uname -m)
chmod +x ./flatcapsule
```

### Install bubblewrap and jq

bubblewrap (`bwrap`) is the sandbox; `jq` reads the path FlatCapsule records in the manifest. Both are in every modern Linux distribution's package archive:

```bash
sudo apt install bubblewrap jq     # Debian / Ubuntu
sudo dnf install bubblewrap jq     # Fedora / RHEL
sudo pacman -S bubblewrap jq       # Arch
```

??? note "32-bit (i386) alternative — host precondition"

    FlatCapsule captures whatever GPU stack exists on the host for the rootfs's architecture. If your host has only 64-bit graphics drivers installed — the default on most desktop distributions — the i386 closure walks but every seed soname resolves to nothing, the captured-libs directory comes out empty, and the final step's binds do nothing.

    Check whether your host has at least one i386 Vulkan ICD before continuing:

    ```bash
    ls /usr/lib/i386-linux-gnu/libvulkan_intel.so 2>/dev/null \
      || ls /usr/lib/i386-linux-gnu/libvulkan_radeon.so 2>/dev/null \
      || ls /usr/lib/i386-linux-gnu/libGLX_nvidia.so.0 2>/dev/null
    ```

    If nothing comes back, install your distro's 32-bit graphics stack through whatever mechanism your distro provides (Debian/Ubuntu via i386 multiarch, Arch via the `multilib` repo, and so on) — that part is outside FlatCapsule's scope.

## Build the rootfs

Install a minimal Debian Bookworm rootfs with `vkcube` and the Vulkan loader, but no GPU driver ICDs:

```bash
./flatroot --from debian:bookworm install -o ./gpu-rootfs vulkan-tools
```

FlatRoot resolves dependencies, downloads the packages in parallel, and extracts them into `./gpu-rootfs`. The result is the Vulkan loader (`libvulkan1`), `vkcube` itself, the X11 client libraries, glibc, and the rest of the minimal Debian base.

??? note "32-bit (i386) alternative"

    Pass `--arch i686` to fetch i386 packages from Debian's archive instead of the host's native architecture:

    ```bash
    ./flatroot --from debian:bookworm --arch i686 install -o ./gpu-rootfs vulkan-tools
    ```

    The result is the same kind of rootfs — Vulkan loader, `vkcube`, X11 client libraries, glibc, the minimal Debian base — but every binary and every shared library is 32-bit ELF. The rootfs's PT_INTERP path is `/lib/ld-linux.so.2`, not `/lib64/ld-linux-x86-64.so.2`.

## Try vkcube without FlatCapsule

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

This is the no-drivers state. The next step fixes it.

## Capture the host's GPU stack

Run FlatCapsule against the rootfs and the host:

```bash
./flatcapsule generate \
  ./gpu-rootfs \
  ./capture \
  --host / \
  --host-prefix /run/host \
  --kind gpu
```

`--kind gpu` restricts the capture to the GPU stack. `--host-prefix /run/host` tells FlatCapsule the sandbox-side path where the consumer will bind the host filesystem; captured-libs symlink targets are emitted with that prefix. Pick whatever path your consumer will use — the only constraint is that the same prefix appears on both sides (the `--ro-bind` destination below and the `--host-prefix` here).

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

You will see one entry per architecture, the captured-libs directory path, the host's ld-linux path, the rootfs's PT_INTERP destination, and the relative path to the rewritten ICD directory.

## Run vkcube with the captured stack

FlatCapsule's manifest describes the bind operations to layer on top of the basic sandbox: bind the host filesystem at `/run/host`, bind the captured-libs directory inside the sandbox, prepend it to `LD_LIBRARY_PATH`, bind the rewritten ICD directory at `/etc/vulkan/icd.d/`, and — only when the host's libc was captured — bind the host's ld-linux over the rootfs's PT_INTERP target.

That last bind is both optional and finicky. It is *optional* because FlatCapsule records `path_file_ld_linux_override` only when the host's libc won the comparison; when the rootfs already ships an equal-or-newer glibc the manifest stores `null` and there is no loader to override. It is *finicky* because bubblewrap can't bind directly onto `/lib64/ld-linux-x86-64.so.2` — that path on Debian is a symlink, and bwrap fails trying to create a file inside a symlinked directory — so the destination has to be the canonical real-file path the symlink chain resolves to.

Build the bwrap arguments as an array, then append the ld-linux bind only when the manifest carries one:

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

The FlatCapsule-specific binds are:

- `--ro-bind / /run/host` — exposes the host filesystem at `/run/host` so the captured symlinks resolve.
- `--ro-bind ./capture/lib/x86_64-linux-gnu /usr/lib/flatcapsule/x86_64-linux-gnu` — places the captured-libs directory inside the sandbox at a known path.
- `--setenv LD_LIBRARY_PATH …` — tells the dynamic linker to find captured libraries before falling through to the rootfs's own library tree.
- `--ro-bind ./capture/etc/vulkan/icd.d /etc/vulkan/icd.d` — gives the Vulkan loader the rewritten ICD manifests, replacing the rootfs's empty directory.
- `--ro-bind "$ld_linux_src" "$ld_linux_dest"` — the conditional bind, appended only when `path_file_ld_linux_override` is non-null: it overrides the rootfs's ld-linux with the host's, preserving the matched-pair invariant.

The same rootfs that failed two steps ago renders now — same files, same Vulkan loader, same `vkcube` binary. The bind operations let `ld.so` find the host's drivers through the captured-libs directory, and the rewritten ICD manifests let the Vulkan loader pick the right driver.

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

## Clean up

Remove the rootfs, the capture directory, and the binaries:

```bash
rm -rf ./gpu-rootfs ./capture ./flatroot ./flatcapsule
```

## What we did

- Built a Debian rootfs containing `vkcube` and the Vulkan loader, but no driver ICDs.
- Watched `vkcube` fail inside the bubblewrap sandbox because the rootfs had no driver to talk to.
- Ran FlatCapsule against the rootfs and the host.
- Ran `vkcube` again with the manifest's binds wired into the bubblewrap invocation, and watched it render against the host's GPU.

--8<-- "_glossary.md"
