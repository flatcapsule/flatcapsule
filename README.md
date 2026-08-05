<h1 align="center">FlatCapsule</h1>

<p align="center">
  Bring host-native GPU acceleration and sound to any self-contained Linux bundle.
</p>

---

[Abstract](#abstract) · [Quickstart](#quickstart) · [Introduction](#introduction) · [Related work](#related-work) · [How it works](#how-it-works) · [License](#license)

## Abstract

A self-contained application bundle can freeze one copy of almost every library it needs, but two stacks resist that treatment: the GPU driver's userspace half must match the kernel half shipped by the user's distribution, and the audio client libraries must match whichever sound server the host session runs — freeze stale copies and the application renders without acceleration or plays no sound. FlatCapsule reads the host and the bundle's own rootfs, decides per library which side carries the newer public interface, and emits a per-architecture tree of symlinks into the host plus a `manifest` that a sandbox runtime — bubblewrap, systemd-nspawn, an OCI runtime — binds at launch. It keeps glibc and its loader as a matched set, rewrites Vulkan ICD manifests so the loader finds the host drivers, and imports the audio client stack matched to the running sound server.

## Quickstart

Download the release binary for your architecture (`uname -m`; `x86_64`, `aarch64`, `armv7l`, `i686`, and `riscv64` are published). The binary is fully static with no interpreter dependency, so any Linux host runs it:

```bash
curl -Lo flatcapsule https://github.com/flatcapsule/flatcapsule/releases/latest/download/flatcapsule-linux-$(uname -m)
chmod +x flatcapsule
```

Point `generate` at your bundle's rootfs and an output directory. It writes the per-architecture symlink trees and the `manifest.json` a consumer binds into the sandbox, reporting to stderr and leaving stdout empty:

```bash
# Capture both the GPU and audio stacks; architectures auto-detected from the rootfs
./flatcapsule generate ./rootfs ./capture
```

```
flatcapsule: kinds: gpu+audio
flatcapsule: arches: x86_64-linux-gnu
flatcapsule: x86_64-linux-gnu: 58 captured, ld-linux override = /usr/lib/x86_64-linux-gnu/ld-linux-x86-64.so.2
flatcapsule: audio: detected server = Pipewire
flatcapsule: wrote manifest to ./capture/manifest.json
```

`./capture/lib/<tuple>/` now holds one symlink per host-winning library, each pointing at the host's real file, alongside the rewritten Vulkan ICD manifests, the arranged audio stack, and `manifest.json`. A consumer reads that manifest and applies the binds; the contract it must honour is documented in [the resolver–consumer contract](https://flatcapsule.github.io/docs/master/explanation/resolver-consumer-contract/).

Common variations:

```bash
# GPU only, one architecture
./flatcapsule generate ./rootfs ./capture --kind gpu --arch x86_64-linux-gnu

# A multilib rootfs that runs both 64- and 32-bit binaries (e.g. Wine)
./flatcapsule generate ./rootfs ./capture --arch x86_64-linux-gnu --arch i386-linux-gnu
```

For a full end-to-end walkthrough — build a rootfs, capture against it, and launch it under bubblewrap — follow the [Run vkcube in a driverless rootfs](https://flatcapsule.github.io/docs/master/tutorial/run-vkcube/) (GPU) and [Run Firefox in a soundless rootfs](https://flatcapsule.github.io/docs/master/tutorial/run-firefox/) (audio) tutorials.

To build from source: `cargo build --release` (Rust with edition-2024 support). The published static binaries are produced by the two-stage build under [`docker/`](docker/) (`Dockerfile.build.toolchain` then `Dockerfile.build.release`), which cross-compiles each release architecture to a `-linux-musl` target and validates that the result has no `NEEDED` entries.

## Introduction

A GPU driver comes in two halves: a kernel module, shipped by the user's distribution, and a userspace library — Mesa, or the NVIDIA proprietary stack — that does the application's rendering by talking to that module over a private interface. The two are a matched pair, so the userspace half only works with the exact kernel module it was built for. A bundle that freezes its own copy of that userspace half therefore either mismatches the kernel driver on the machine it lands on — no acceleration, or an outright crash — or has no copy at all for that machine's hardware. Audio has the same shape one layer up: an application links the PulseAudio, ALSA, PipeWire, or JACK client APIs, but which sound server actually answers is a property of the live session, not of the bundle. In both cases the version that works exists only on the host, and can be neither predicted at build time nor frozen.

This project provides:

1. **A per-library newest-interface decision.** For every library in the closure, three comparators run in order — exported version definitions (`DT_VERDEF`), then the full exported symbol set, then the filename version — and the side whose interface is a superset wins, so the captured stack is mixed-origin rather than an all-host or all-bundle mount.
2. **A glibc matched-set with loader override.** glibc's members communicate through private symbols that change per release, so the family is captured all-from-host or all-from-rootfs, never mixed; when the host libc is taken, the manifest carries the matched `ld-linux` override the consumer must bind, because a captured libc without its loader crashes before `main`.
3. **Vulkan ICD rewriting.** Vulkan drivers are `dlopen`ed by absolute path from ICD manifests, bypassing the library search path the capture controls; FlatCapsule rewrites those manifests to a bare basename so the loader falls through to the captured drivers.
4. **Audio capture by client-library import.** A minimal rootfs often carries no audio client libraries at all, so it imports the host's — `libpulse`, `libasound`, `libpipewire` — matched to the running server, relocates the ALSA-to-server bridge plugins and PipeWire SPA support plugins into their loader-expected directories, emits an ALSA redirect, mirrors the host's audio data trees, and records the detected sound server. The server socket itself is bound by the consumer, not here.
5. **A consumer-agnostic manifest.** The whole run reduces to a declarative `manifest.json` of binds and overrides; FlatCapsule performs none of them, so any consumer that can bind-mount can apply it.

## Related work

What sets FlatCapsule apart is the combination it brings together in one static binary: a per-library newest-interface decision, a glibc matched-set with loader override, Vulkan ICD rewriting, audio capture by client-library import, and a consumer-agnostic manifest as the sole output. Each family below covers part of that ground, and within its own niche several remain the better choice.

**Segregated-linking driver capsules.** [libcapsule](https://gitlab.collabora.com/vivek/libcapsule) and its `capsule-capture-libs` tool, as consumed by Valve's [pressure-vessel / Steam Linux Runtime](https://gitlab.steamos.cloud/steamrt/steam-runtime-tools), are the direct prior art and the reference implementation at production scale: pressure-vessel "combines application-level libraries from the Steam Runtime with graphics drivers from the host operating system," takes "lower-level libraries such as libc, libdrm and libX11 … from either the host system or the container runtime, whichever one appears to be newer," keeps libc shared between the captured and runtime libraries, and exposes the result as a symlink `overrides` tree bind-mounted by bubblewrap with the host visible at `/run/host` — the same closure-walk, newest-interface decision, glibc matched-set, and symlink-tree output FlatCapsule performs. The difference is packaging and scope: pressure-vessel's capture is internal to the Steam Runtime launch path, whereas FlatCapsule emits a standalone, consumer-agnostic manifest and treats the audio stack as a first-class capture target. If you are shipping on Steam, pressure-vessel is the battle-tested choice.

**Runtime and provider-slot driver stacks.** [Flatpak](https://docs.flatpak.org/en/latest/extension.html) supplies GPU userspace through `org.freedesktop.Platform.GL` extension points, auto-selecting a version-exact NVIDIA extension that matches the host kernel module, and Snap does the equivalent through the `gpu-2404` content interface whose [gpu-snap](https://github.com/canonical/gpu-snap) helper wires an ABI-matched `mesa-2404`/`nvidia-2404` provider into the consuming snap. Both are robust, widely deployed, and give exact host-driver matching for the proprietary NVIDIA case. Their unit of selection is a whole extension or provider chosen to match the host, not a per-library host-versus-bundle interface comparison, and they carry their own Mesa rather than reusing the host's; FlatCapsule instead decides library by library and mixes origins within one stack.

**Container GPU injection.** The [NVIDIA Container Toolkit](https://github.com/NVIDIA/nvidia-container-toolkit) (and the vendor-agnostic Container Device Interface spec it generates) injects the host NVIDIA userspace driver — matched to the host kernel module — into OCI containers so images need not know the driver version, and [Apptainer](https://apptainer.org/docs/user/main/gpu.html)'s `--nv`/`--rocm` and [Distrobox](https://github.com/89luca89/distrobox)'s `--nvidia` bind the host driver libraries into a container against a configured list. These are the industry standard for GPU-in-container, and CDI's declarative spec-of-mounts is the closest analog to FlatCapsule's manifest output. Because the host driver is authoritative (there is no bundled userspace copy to weigh it against), they mount it wholesale rather than deciding per library, are centred on NVIDIA, and do not treat glibc as a matched set. If you only need NVIDIA acceleration inside OCI containers, the NVIDIA Container Toolkit is purpose-built for exactly that.

**Nix host-scan and provisioning.** [nix-gl-host](https://github.com/numtide/nix-gl-host) is the closest Nix relative on mechanism — it dynamically scans the host for the OpenGL/CUDA drivers and exposes them to a Nix-built binary through `LD_LIBRARY_PATH`, patching ELF runpaths for isolation — while [nixGL](https://github.com/nix-community/nixGL) takes the opposite path, wrapping a program with Nix-built Mesa/NVIDIA drivers (detecting the host NVIDIA version to build a matching derivation) rather than importing host libraries. Both solve host-kernel matching within the Nix world; neither performs a bundled-versus-host newest decision and both are GPU-only. If your application already lives in a Nix closure, these fit that world directly.

**Audio bridging.** Every approach here, FlatCapsule included, ultimately reaches the host's sound server the same way — the client connects over the server's UNIX socket, which the sandbox must bind. What differs is where the *client libraries* come from. [Flatpak](https://docs.flatpak.org/en/latest/sandbox-permissions.html)'s `--socket=pulseaudio` and PipeWire's `pw-container` ship the client libraries inside the sandbox's own runtime at a fixed version and forward the socket; FlatCapsule instead imports the host's client libraries — matched to the live server — and relocates the ALSA and SPA plugins those clients load by name, with the socket bind remaining the consumer's job exactly as it is for the socket-forwarding tools. Only pressure-vessel's general newest-library capture also brings in audio client libraries, and it does not specialise for it, so FlatCapsule's audio import has no close standalone equivalent. If your bundle already ships client libraries known to match the host's server, forwarding the socket alone is simpler; FlatCapsule earns its place when the bundle carries no client stack, or none guaranteed to match whatever server the host runs.

## How it works

A capture runs one pipeline per architecture: start from the seed libraries, walk the closure, compare each library against the bundle, and capture the host copies that win — then, for a GPU capture, rewrite the Vulkan ICDs, and for an audio capture, run the audio post-walk (relocate the plugins, detect the sound server, emit the ALSA redirect, mirror the data trees) — and finally write `manifest.json`. Both post-walks draw on the single shared closure walk.

The seed libraries are the entry points a stack is reached through — the vendor-neutral GL/EGL/Vulkan/VA-API/DRM names for GPU, the client APIs for audio — plus the libraries that no static record references because they are loaded by name at runtime (Mesa's Vulkan ICDs, the ALSA bridge and PipeWire SPA plugins), which are seeded explicitly. The walk follows `DT_NEEDED` from those seeds to build the closure; the same walk serves both stacks, so a combined run does not retrace shared dependencies.

For every library that exists on both sides, FlatCapsule compares the host copy against the bundle's and takes only the newer one, so the result is a mix rather than a wholesale host mount. Take a host whose Mesa is newer than the bundle's but whose `libstdc++` is older: the host Mesa is captured and the bundle keeps its own `libstdc++`. Mounting the whole host `/usr/lib` instead would have dragged the older `libstdc++` in and broken the bundle's newer libraries that depend on it.

glibc is the one exception to that per-library rule. Its parts — `libc.so.6`, `libm`, `libpthread`, and the rest — ship as a single release and talk to one another through private symbols, so pairing a host `libc.so.6` with a bundled `libm` crashes the program before it starts. FlatCapsule decides `libc.so.6` first and then takes the entire glibc family from that same side. When it takes the host's, it also captures the host's program loader, because a host libc started by the bundle's loader would fail before `main`.

FlatCapsule writes files and mounts nothing itself: a run produces a directory of symlinks and a single `manifest.json` saying what to bind and where. Applying those binds is the consumer's job — which is why one capture works unchanged under bubblewrap, systemd-nspawn, or an OCI runtime.

The full module-by-module breakdown is in the [architecture](https://flatcapsule.github.io/docs/master/architecture/packages/) and [explanation](https://flatcapsule.github.io/docs/master/explanation/) docs.

## License

Apache License 2.0 — see [LICENSE](LICENSE).
