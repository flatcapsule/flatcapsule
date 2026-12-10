<h1 align="center">FlatCapsule</h1>

<p align="center">
  Bring host-native GPU acceleration and sound to any self-contained Linux bundle.
</p>

---

[Quickstart](#quickstart) · [Introduction](#introduction) · [Usage](#usage) · [How it works](#how-it-works) · [Related work](#related-work) · [License](#license)

---

FlatCapsule captures the host's GPU and audio userspace for a self-contained Linux bundle. A bundle freezes one copy of almost every library it needs, but two stacks resist that treatment. The GPU driver's userspace half matches the kernel module the host provides. The audio client libraries match the sound server the live session runs. FlatCapsule reads the host and the bundle's own rootfs and decides library by library which side carries the newer public interface. It then writes a per-architecture tree of symlinks plus a `manifest.json`. It keeps glibc and its loader together as a matched set and rewrites Vulkan ICD manifests so the loader finds the host drivers. It imports the audio client stack matched to the running server. FlatCapsule leaves the mounts to the consumer, so any consumer with bind-mount support applies the manifest, which keeps the output usable under bubblewrap, systemd-nspawn, or an OCI runtime. FlatCapsule targets people building portable bundles who cannot know the host's driver versions at build time.

## Quickstart

This walkthrough builds a driverless Debian rootfs and captures the host's GPU stack against it. You need a Linux host with a working GPU, `bwrap`, and `jq`.

Download the two static release binaries and mark them executable:

```bash
curl -Lo flatroot https://github.com/flatroot/flatroot/releases/latest/download/flatroot-linux-$(uname -m)
curl -Lo flatcapsule https://github.com/flatcapsule/flatcapsule/releases/latest/download/flatcapsule-linux-$(uname -m)
chmod +x flatroot flatcapsule
```

Build a Debian rootfs that carries `vkcube` and the Vulkan loader, with the GPU driver left to the host:

```bash
./flatroot --from debian:bookworm install -o ./rootfs vulkan-tools
```

FlatRoot resolves the dependency closure and downloads the packages. It writes the tree to `./rootfs` as your user.

Capture the host's GPU stack against that rootfs:

```bash
./flatcapsule generate ./rootfs ./capture --host / --host-prefix /run/host --kind gpu
```

FlatCapsule reads the rootfs and the host and keeps the host copies whose interfaces win. It writes the result to `./capture` and reports to stderr:

```
flatcapsule: kinds: gpu
flatcapsule: arches: x86_64-linux-gnu
flatcapsule: x86_64-linux-gnu: <N> captured, ld-linux override = <path>
flatcapsule: wrote manifest to ./capture/manifest.json
```

The captured count and the loader path depend on the host and the rootfs. `./capture/lib/x86_64-linux-gnu/` holds one symlink per captured library. `./capture/etc/vulkan/icd.d/` holds the rewritten ICD manifests. `./capture/manifest.json` records the binds a consumer applies.

Apply that output under bubblewrap and run `vkcube`:

```bash
tuple=$(jq -r '.archs[0].tuple' ./capture/manifest.json)
lib_rel=$(jq -r '.archs[0].path_dir_lib' ./capture/manifest.json)
ld_src=$(jq -r '.archs[0].path_file_ld_linux_override' ./capture/manifest.json)
ld_dst=$(jq -r '.archs[0].path_file_pt_interp_canonical' ./capture/manifest.json)

bwrap_args=(
  --bind ./rootfs /
  --proc /proc
  --dev /dev
  --dev-bind /dev/dri /dev/dri
  --ro-bind /sys /sys
  --tmpfs /tmp
  --ro-bind /tmp/.X11-unix /tmp/.X11-unix
  --setenv DISPLAY "$DISPLAY"
  --setenv XAUTHORITY "/run/host${XAUTHORITY:-$HOME/.Xauthority}"
  --ro-bind / /run/host
  --ro-bind "./capture/$lib_rel" "/usr/lib/flatcapsule/$tuple"
  --ro-bind ./capture/etc/vulkan/icd.d /etc/vulkan/icd.d
  --setenv LD_LIBRARY_PATH "/usr/lib/flatcapsule/$tuple"
)
if [ "$ld_src" != "null" ]; then bwrap_args+=(--ro-bind "$ld_src" "$ld_dst"); fi

bwrap "${bwrap_args[@]}" -- /usr/bin/vkcube
```

A spinning cube appears and vkcube prints `Selected GPU 0: <your GPU>`. For the same output under Docker and the full walkthrough, continue with [Run vkcube in a driverless rootfs](https://flatcapsule.github.io/docs/master/tutorial/run-vkcube/).

## Introduction

A GPU driver comes in two halves. The user's distribution provides the kernel module. Mesa or the NVIDIA proprietary stack provides the userspace library, which renders for the application by talking to that kernel module over a private interface. Each half needs the exact kernel module that matches its build. A bundle that freezes its own copy of the userspace half breaks on a target machine whose kernel module differs: acceleration stops, or the program crashes. A machine with different hardware needs a different copy. Audio has the same shape one layer up: an application links the PulseAudio, ALSA, PipeWire, or JACK client APIs, and the live session decides which sound server answers. In both cases the version that works lives on the host, and the bundle takes it at launch.

This project provides:

1. **A per-library newest-interface decision.** For every library in the closure, three comparators run in order (exported version definitions via `DT_VERDEF`, then the full exported symbol set, then the filename version), and the side with the wider interface wins. The captured stack then mixes host and bundle libraries in one tree.
2. **A glibc matched-set with loader override.** glibc's members communicate through private symbols that change per release, so FlatCapsule takes the whole family from one side, the host or the rootfs. When FlatCapsule takes the host libc, the manifest carries the matched `ld-linux` override the consumer must bind, because a captured libc needs its matching loader, and a libc paired with the bundle's loader crashes before `main`.
3. **Vulkan ICD rewriting.** Vulkan drivers load through `dlopen` from ICD manifests with an absolute path, bypassing the library search path FlatCapsule controls. FlatCapsule rewrites those manifests to a bare basename, so the loader reaches the captured drivers.
4. **Audio client-library import.** A minimal rootfs contains the base packages, so FlatCapsule imports the host's (`libpulse`, `libasound`, `libpipewire`), matched to the running server. It moves the ALSA-to-server bridge plugins and PipeWire SPA support plugins into their loader-expected directories and emits an ALSA redirect. It mirrors the host's audio data trees and records the detected sound server. The consumer binds the server socket itself.
5. **A consumer-agnostic manifest.** The output reduces to a declarative `manifest.json` of binds and overrides. FlatCapsule leaves the application to a consumer, so any tool that can bind-mount can apply it.

## Usage

**GPU stack.** FlatCapsule walks the GPU closure and keeps the host copies whose interfaces win, so a driverless bundle renders through the host's. [Run vkcube in a driverless rootfs](https://flatcapsule.github.io/docs/master/tutorial/run-vkcube/)

**Audio stack.** It imports the host's client libraries, matched to the live sound server and its ALSA and PipeWire plugins, so a soundless bundle still reaches the host's audio. [Run Firefox in a soundless rootfs](https://flatcapsule.github.io/docs/master/tutorial/run-firefox/)

**Both stacks.** A single run captures both closures at once, sharing one walk and one manifest. [CLI reference](https://flatcapsule.github.io/docs/master/reference/cli/)

**Architecture coverage.** One rootfs can run more than one architecture, and the output covers each architecture's libraries in its own tree. [CLI reference](https://flatcapsule.github.io/docs/master/reference/cli/)

## How it works

FlatCapsule writes a per-architecture directory of symlinks that point at the host's libraries, plus a `manifest.json` that lists what a sandbox must bind. It builds that output in a fixed order, starting from the bundle's root filesystem and the host filesystem.

It begins by detecting the architectures the root filesystem can execute, because each architecture carries its own libraries. From there it collects the libraries the graphics and audio stacks need, starting with the client libraries the application links and following each library's dependencies.

Once it has the full set, FlatCapsule compares every library that exists in both the bundle and the host. The comparison has three steps, in order. It looks at the exported version definitions, then the full exported symbol set, then the filename version, and the copy with the newer interface wins. A newer host Mesa replaces the bundle's, while a newer bundled `libstdc++` stays. glibc stays the one exception. Its libraries arrive as one release and share private symbols, so FlatCapsule takes the entire family from one side and never mixes host and bundle copies. When the host's glibc wins, the manifest records the host's program loader (`ld-linux`), because a glibc started by the bundle's loader crashes before `main`.

After the comparison, each requested stack gets its own work. For the GPU stack, FlatCapsule rewrites the Vulkan driver manifests, replacing the absolute library path with a bare filename, so the Vulkan loader finds the captured driver through its normal search path. For the audio stack, it imports the host's client libraries (`libpulse`, `libasound`, `libpipewire`) matched to the live sound server, then copies the host's ALSA bridge and PipeWire SPA plugins into the output directory, in the directories those client libraries load them from, along with the host's audio configuration trees.

At the end, FlatCapsule writes the symlinks and the manifest. The consumer applies the binds in the manifest, so the same output works unchanged under bubblewrap, systemd-nspawn, or an OCI runtime.

The [architecture](https://flatcapsule.github.io/docs/master/architecture/packages/) and [explanation](https://flatcapsule.github.io/docs/master/explanation/) docs cover each stage in depth.

## Related work

FlatCapsule stands apart through the combination it brings together in one static binary. That combination covers a per-library newest-interface decision, a glibc matched-set with loader override, Vulkan ICD rewriting, audio client-library import, and a consumer-agnostic manifest as the sole output. Each family below covers part of that ground, and within its own niche some remain the better choice.

**Segregated-linking driver capsules.** [libcapsule](https://gitlab.collabora.com/vivek/libcapsule) and its `capsule-capture-libs` tool, as Valve's [pressure-vessel / Steam Linux Runtime](https://gitlab.steamos.cloud/steamrt/steam-runtime-tools) consumes them, provide the direct prior art and the production-scale reference: pressure-vessel "combines application-level libraries from the Steam Runtime with graphics drivers from the host operating system," takes lower-level libraries such as libc, libdrm and libX11 from whichever side, host or container runtime, appears newer. It keeps libc shared between the captured and runtime libraries and exposes the result as a symlink `overrides` tree bind-mounted by bubblewrap with the host visible at `/run/host`. That tree carries the same closure walk, newest-interface decision, glibc matched-set, and symlink output FlatCapsule produces. The difference comes down to packaging and scope: pressure-vessel keeps that work inside the Steam Runtime launch path, whereas FlatCapsule emits a standalone, consumer-agnostic manifest and treats the audio stack as a first-class target. If you distribute on Steam, pressure-vessel remains the battle-tested choice.

**Runtime and provider-slot driver stacks.** [Flatpak](https://docs.flatpak.org/en/latest/extension.html) supplies GPU userspace through `org.freedesktop.Platform.GL` extension points, auto-selecting a version-exact NVIDIA extension that matches the host kernel module, and Snap achieves the same result through the `gpu-2404` content interface whose [gpu-snap](https://github.com/canonical/gpu-snap) helper wires an ABI-matched `mesa-2404`/`nvidia-2404` provider into the consuming snap. Both approaches see wide deployment and give exact host-driver matching for the proprietary NVIDIA case. Their unit of selection picks a whole extension or provider to match the host, while FlatCapsule decides library by library and mixes origins within one stack. They also carry their own Mesa, so the host's Mesa stays out.

**Container GPU injection.** The [NVIDIA Container Toolkit](https://github.com/NVIDIA/nvidia-container-toolkit), and the vendor-agnostic Container Device Interface spec it generates, injects the host NVIDIA userspace driver (matched to the host kernel module) into OCI containers so images need not know the driver version. [Apptainer](https://apptainer.org/docs/user/main/gpu.html)'s `--nv`/`--rocm` and [Distrobox](https://github.com/89luca89/distrobox)'s `--nvidia` bind the host driver libraries into a container against a configured list. These tools form the industry standard for GPU-in-container work, and CDI's declarative spec-of-mounts offers the closest analog to FlatCapsule's manifest output. Because the host driver stays authoritative, they mount it wholesale as one unit, glibc included, and centre on NVIDIA. If you need NVIDIA acceleration inside OCI containers, the NVIDIA Container Toolkit does that.

**Nix host scanning and provisioning.** [nix-gl-host](https://github.com/numtide/nix-gl-host) comes closest to FlatCapsule's mechanism on the Nix side. It scans the host for the OpenGL/CUDA drivers and exposes them to a Nix-built binary through `LD_LIBRARY_PATH` while patching ELF runpaths for isolation. [nixGL](https://github.com/nix-community/nixGL) takes the opposite path. It wraps a program with Nix-built Mesa/NVIDIA drivers (and detects the host NVIDIA version to build a matching derivation). Both solve host-kernel matching within the Nix world. Both keep to Nix-built drivers and cover the GPU. If your application already lives in a Nix closure, these fit that world directly.

**Audio bridging.** Every approach here, FlatCapsule included, reaches the host's sound server through the same step. The client connects over the server's UNIX socket, which the sandbox must bind. The approaches differ in where the *client libraries* come from. [Flatpak](https://docs.flatpak.org/en/latest/sandbox-permissions.html)'s `--socket=pulseaudio` and PipeWire's `pw-container` provide the client libraries inside the sandbox's own runtime at a fixed version and forward the socket. FlatCapsule instead imports the host's client libraries, matched to the live server, and moves the ALSA and SPA plugins those clients load by name. The consumer binds the socket. Pressure-vessel's general newest-library pass also brings in audio client libraries, inside its general closure. FlatCapsule's audio import stands apart as a dedicated step. If your bundle already provides client libraries that match the host's server, forwarding the socket alone stays simpler. FlatCapsule proves worthwhile when the bundle needs the host's client stack, or when the builder would rather the host supply it.


## License

Apache License 2.0. See [LICENSE](LICENSE).
