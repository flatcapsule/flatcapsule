---
tags:
  - explanation
  - flatcapsule
---

# The seed list

Before FlatCapsule can compare libraries, it needs to know *which* libraries to compare. The host's `/usr/lib` contains thousands of shared objects; only a few dozen belong to the GPU and audio stacks. The rest — `libssl.so.3`, `libcurl.so.4`, `libsqlite3.so.0` — have nothing to do with graphics or sound. Running the comparator chain against every library on the host would capture hundreds of unrelated files, replace the application's tested dependencies with host copies, and crash the process with symbol-version errors from libraries FlatCapsule should never have touched.

Getting the right list is the job of the seed list: a fixed set of entry-point sonames that sit at the top of the GPU and audio stacks. The seed list is assembled once, before any architecture-specific work begins, and handed to the walker as the starting frontier for dependency discovery.

## Three GPU groups, three different gaps

The GPU seed list covers three groups of libraries, each addressing a different gap in what dependency-chain traversal alone would find.

**Vendor-neutral dispatchers** are the libraries every GPU stack passes through regardless of vendor. `libEGL.so.1`, `libGL.so.1`, `libGLESv2.so.2`, `libGLX.so.0`, `libOpenGL.so.0`, `libvulkan.so.1` — the GLVND dispatch layer and the Vulkan loader. These appear in the application's own `DT_NEEDED` chain; if FlatCapsule started from the application binary, the walker would reach them automatically. But FlatCapsule does not parse the application binary — it operates on the rootfs and host alone, without knowing which application will run. The dispatchers must be in the seed list because nothing above them in the graph is visible.

The seed list also includes the Mesa-side GLVND providers (`libEGL_mesa.so.0`, `libGLX_mesa.so.0`), the VA-API and VDPAU video-acceleration loaders, and the libdrm family (`libdrm.so.2`, `libdrm_intel.so.1`, `libdrm_amdgpu.so.1`, `libdrm_radeon.so.1`, `libdrm_nouveau.so.2`). These sit alongside the dispatchers and are pulled in through the same `DT_NEEDED` mechanism once the dispatchers are in the closure.

**Vulkan ICDs** are the vendor-specific driver implementations: `libvulkan_intel.so`, `libvulkan_radeon.so`, `libvulkan_lvp.so`, and the rest of Mesa's per-vendor Vulkan drivers. These are loaded by the Vulkan loader at runtime through `dlopen`, with the target path read from a JSON manifest under `/etc/vulkan/icd.d/`. They do not appear in any `DT_NEEDED` chain. Without explicit seeds, the walker never reaches them, the comparator chain never compares them, and the captured set never includes them — the application's Vulkan calls fail despite the host having working drivers.

This is the same dlopen gap that the [Vulkan ICD gap](vulkan-icd-gap.md) page describes from the loader's side. Here the gap appears from the walker's side: the walker follows `DT_NEEDED` references, and `dlopen` targets are invisible to it. Seeding them directly is the only way they enter the inventory.

**NVIDIA proprietary entry points** form the third group: `libcuda.so.1`, `libGLX_nvidia.so.0`, `libEGL_nvidia.so.0`, `libnvidia-ml.so.1`, and the family of `libnvidia-*` libraries the proprietary stack publishes. Like the GLVND dispatchers, some of these are loaded through NVIDIA's own dispatch mechanism that does not go through `DT_NEEDED`. The seed list names the stable public surface — `libnvidia-glcore.so.*` and other release-numbered internal libraries are pulled in transitively once the entry points are in the closure.

The NVIDIA list names only the public surface intentionally. The proprietary driver's internal libraries carry the driver version in their filenames (`libnvidia-glcore.so.535.183.01`). If the seed list named these by exact version, every NVIDIA driver release would require a code change. By seeding only the stable public surface, the walker discovers whatever internal libraries the current driver version links against.

## Three audio groups

The audio seed list mirrors the GPU list's structure, covering three classes of libraries the walker would otherwise miss.

**Client libraries** are the desktop audio APIs: `libpulse.so.0` (PulseAudio), `libasound.so.2` (ALSA), `libpipewire-0.3.so.0` (PipeWire), and `libjack.so.0` (JACK). Like the GLVND dispatchers, these sit at the top of their respective stacks. An application links against one of them; the rest of the audio stack fans out beneath it.

**SPA support plugins** are the internal helpers PipeWire's client library loads by bare name the moment it initialises — `libspa-support.so`, `libspa-dbus.so`, and `libspa-journal.so`, the system, D-Bus, and logging support pieces without which `pw_init` cannot complete. Nothing links them; they are loaded on demand, so they appear in no `DT_NEEDED` chain. The gap is identical to the Vulkan ICD gap, just in the audio domain — capturing only `libpipewire-0.3.so.0` would yield a PipeWire that cannot even start.

**ALSA bridge plugins** are libraries that `libasound.so.2` loads at runtime to bridge ALSA applications to sound servers: `libasound_module_pcm_pulse.so` (PulseAudio bridge), `libasound_module_pcm_pipewire.so` (PipeWire bridge), and similar. They are discovered through `/etc/alsa/conf.d/*.conf` files, not through `DT_NEEDED`. The `dlopen` pattern is the same; the seeding requirement is the same.

## The silent-skip pattern

The seed list is the same on every host — about sixty GPU sonames and fifteen audio sonames, covering every vendor's entry points and every sound server's plugin layer. A Mesa-only host will not have `libcuda.so.1`; a PulseAudio-only host will not have `libpipewire-0.3.so.0`. Seeds that do not resolve to a file on the host are silently skipped during the walk. No error, no warning, no configuration — the seed that doesn't apply simply produces no entries in the closure.

--8<-- "_glossary.md"
