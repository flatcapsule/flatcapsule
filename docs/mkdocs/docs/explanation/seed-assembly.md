---
tags:
  - explanation
  - flatcapsule
---

# The seed list

Before comparison, FlatCapsule needs to know *which* libraries to compare. The host's `/usr/lib` contains thousands of shared objects, and dozens belong to the GPU and audio stacks. The rest (`libssl.so.3`, `libcurl.so.4`, `libsqlite3.so.0`) have nothing to do with graphics or sound. Running the comparator chain against every library on the host would capture hundreds of unrelated files and replace the application's tested dependencies with host copies. The process would then crash with symbol-version errors from libraries FlatCapsule should never have touched.

The seed list supplies the right list, a fixed set of entry-point sonames that sit at the top of the GPU and audio stacks. FlatCapsule assembles the seed list once, before any architecture-specific work begins. It then hands the list to the walker as the starting frontier for dependency discovery.

## Three GPU groups, three different gaps

The GPU seed list covers three groups of libraries, each addressing a different gap in what dependency-chain traversal alone would find.

**Vendor-neutral dispatchers** cover the libraries every GPU stack passes through regardless of vendor: `libEGL.so.1`, `libGL.so.1`, `libGLESv2.so.2`, `libGLX.so.0`, `libOpenGL.so.0`, `libvulkan.so.1`, the GLVND dispatch layer and the Vulkan loader. These appear in the application's own `DT_NEEDED` chain. If FlatCapsule started from the application binary, the walker would reach them automatically. FlatCapsule instead does not parse the application binary. It works on the rootfs and host alone, without knowing which application will run. The dispatchers must enter the seed list because nothing above them in the graph stays visible.

The seed list also includes the Mesa-side GLVND providers (`libEGL_mesa.so.0`, `libGLX_mesa.so.0`), the VA-API and VDPAU video-acceleration loaders, and the libdrm family (`libdrm.so.2`, `libdrm_intel.so.1`, `libdrm_amdgpu.so.1`, `libdrm_radeon.so.1`, `libdrm_nouveau.so.2`). These live beside the dispatchers, and the same `DT_NEEDED` mechanism pulls them in once the dispatchers enter the closure.

**Vulkan ICDs** cover the vendor-specific driver implementations: `libvulkan_intel.so`, `libvulkan_radeon.so`, `libvulkan_lvp.so`, and the rest of Mesa's per-vendor Vulkan drivers. The Vulkan loader loads them at runtime through `dlopen`, reading the target path from a JSON manifest under `/etc/vulkan/icd.d/`. No `DT_NEEDED` chain contains them. Without explicit seeds, the walker never reaches them. The comparator chain never compares them either. The captured set never includes them, so the application's Vulkan calls fail despite the host having working drivers.

This gap matches the one the [Vulkan ICD gap](vulkan-icd-gap.md) page describes from the loader's side. Here the gap appears from the walker's side: the walker follows `DT_NEEDED` references, but `dlopen` targets stay invisible to it. Seeding them directly gives them their sole route into the inventory.

**NVIDIA proprietary entry points** form the third group: `libcuda.so.1`, `libGLX_nvidia.so.0`, `libEGL_nvidia.so.0`, `libnvidia-ml.so.1`, and the family of `libnvidia-*` libraries the proprietary stack publishes. Like the GLVND dispatchers, some of these load through NVIDIA's own dispatch mechanism, which does not go through `DT_NEEDED`. The seed list names the stable public surface, while `libnvidia-glcore.so.*` and other release-numbered internal libraries come in transitively once the entry points enter the closure.

The NVIDIA list names the public surface alone, on purpose. The proprietary driver's internal libraries carry the driver version in their filenames (`libnvidia-glcore.so.535.183.01`). If the seed list named these by exact version, every NVIDIA driver release would require a code change. By seeding the stable public surface alone, the walker discovers whatever internal libraries the current driver version links against.

## Audio groups

The audio seed list mirrors the GPU list's structure, covering the classes of library the walker would otherwise miss.

**Client libraries** cover the desktop audio APIs: `libpulse.so.0` (PulseAudio), `libasound.so.2` (ALSA), `libpipewire-0.3.so.0` (PipeWire), and `libjack.so.0` (JACK). Like the GLVND dispatchers, these sit at the top of their stacks. An application links against one of them, and the rest of the audio stack fans out beneath it.

**SPA support plugins** cover the internal helpers PipeWire's client library loads by bare name the moment it initialises: `libspa-support.so`, `libspa-dbus.so`, and `libspa-journal.so`, the system, D-Bus, and logging support pieces without which `pw_init` cannot complete. Nothing links them. Each loads on demand and appears in no `DT_NEEDED` chain. The gap matches the Vulkan ICD gap, merely in the audio domain. Capturing `libpipewire-0.3.so.0` alone would yield a PipeWire that cannot even start.

**ALSA bridge plugins** cover libraries that `libasound.so.2` loads at runtime to bridge ALSA applications to sound servers: `libasound_module_pcm_pulse.so` (PulseAudio bridge), `libasound_module_pcm_pipewire.so` (PipeWire bridge), and similar. The walker finds them through `/etc/alsa/conf.d/*.conf` files rather than through `DT_NEEDED`. The `dlopen` pattern stays the same, and the same seeding rule applies.

## The silent-skip pattern

The seed list stays the same on every host, with about sixty GPU sonames and fifteen audio sonames that cover every vendor's entry points and every sound server's plugin layer. A host with Mesa alone will lack `libcuda.so.1`. A host running PulseAudio alone will lack `libpipewire-0.3.so.0`. The walk skips any seed that does not resolve to a file on the host, with no error and no warning. A seed that does not apply produces no entries in the closure and needs no configuration.

<!-- vale off -->
--8<-- "_glossary.md"
<!-- vale on -->
