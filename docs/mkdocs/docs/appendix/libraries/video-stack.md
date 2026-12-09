---
tags:
  - appendix
  - libraries
  - video
  - vulkan
  - opengl
  - vaapi
---

# The Linux video stack

Every graphical Linux application sits on top of a stack of shared libraries. Those libraries translate high-level API calls into commands the GPU can execute. The stack looks large (a typical Vulkan application loads forty or fifty shared objects before it draws a frame), yet a small set of recurring patterns governs it. This page develops the mental model behind those patterns, so that when you encounter an unfamiliar library name you can place it at once: its purpose, why it exists and which libraries depend on it.

---

## The layered architecture

Linux exposes the GPU through four layers. From top to bottom:

1.  **The application** links against one or more high-level API libraries (Vulkan for 3D rendering and compute, OpenGL for legacy 3D and CAD, VA-API for hardware video decode).

2.  Each of those API libraries acts as a **loader**. It does not carry the API itself. Instead it discovers and `dlopen`s a vendor-specific **user-mode driver** and forwards every call to it. For Vulkan the driver goes by the name ICD (Installable Client Driver). OpenGL calls its driver a DRI driver, and VA-API calls its driver a backend.

3.  The user-mode driver talks to the **kernel** through DRM (Direct Rendering Manager). The kernel side carries one module per GPU vendor: `i915` or `xe` for Intel, `amdgpu` for AMD, `nvidia` or `nouveau` for NVIDIA.

4.  The kernel drives the **hardware**. It handles display modes, command-buffer submission, and GPU memory.

```mermaid
flowchart TB
    App["Application (game, browser, video player)"]

    subgraph APIs["Loaders (one per API)"]
      direction LR
      Vk["libvulkan.so.1"]
      GL["libGL.so.1 / libGLX.so.0 / libEGL.so.1"]
      VA["libva.so.2"]
      VP["libvdpau.so.1"]
    end

    subgraph UMD["User-mode drivers (per vendor)"]
      direction LR
      ICDs["Vulkan ICDs (radv / anv / nvidia / lvp)"]
      DRI["DRI drivers (iris / radeonsi / nouveau / swrast)"]
      VAdrv["VA-API backends (iHD / i965 / radeonsi / nvidia)"]
    end

    Kernel["DRM / KMS kernel modules (i915, amdgpu, nvidia, nouveau)"]
    HW["GPU hardware"]

    App --> APIs
    Vk --> ICDs
    GL --> DRI
    VA --> VAdrv
    VP --> VAdrv
    UMD --> Kernel
    Kernel --> HW
```

This model explains almost every
"graphics does not work" situation:

- **A loader without a driver does nothing.** Installing `libvulkan.so.1` does not give an application Vulkan. The loader needs at least one ICD that can talk to actual hardware.
- **A driver without the matching kernel module does nothing.** The user-mode driver expects a specific kernel-side counterpart. Mesa's `radeonsi` needs the `amdgpu` kernel module. NVIDIA's user-mode libraries need the `nvidia` kernel module of the exact same release.
- **Drivers vary by vendor.** "GPU support" does not come as one package. It means a per-vendor user-mode driver selected at runtime based on the hardware present. A root filesystem that bundles every Mesa driver supports Intel, AMD, and Nouveau on any machine, because the loader picks the right one.

---

## The API surfaces

Every graphics and video API on Linux follows the same loader/driver pattern. The application links against a loader shared object. The driver comes as a separate shared object that the loader discovers and `dlopen`s at runtime.

### Vulkan

Vulkan provides the modern 3D rendering and compute API. New games, GPU compute tools, and any application that needs explicit control over GPU scheduling and memory target it first.

The **loader** lives in `libvulkan.so.1`. An application links it directly and calls `vkCreateInstance` as its first Vulkan operation. The loader discovers every ICD installed on the system and asks each one which physical devices it can drive. It then presents the union to the application.

An **ICD** denotes a shared object that carries the Vulkan API for one vendor or GPU family. The loader finds ICDs by scanning for JSON manifest files in three directories, in order: `/usr/share/vulkan/icd.d/`, `/etc/vulkan/icd.d/`, and `${XDG_CONFIG_HOME}/vulkan/icd.d/` (defaulting to `~/.config/vulkan/icd.d/`). It parses every `.json` file in these directories. The key field, `library_path`, names the ICD shared object:

```json
{
    "ICD": {
        "api_version": "1.3.230",
        "library_path": "/usr/lib/x86_64-linux-gnu/libvulkan_radeon.so"
    },
    "file_format_version": "1.0.0"
}
```

The loader `dlopen`s each `library_path`, calls into the ICD to list physical devices, and aggregates the results. ICDs commonly coexist side by side. A typical Mesa install bundles RADV (AMD), ANV (Intel), NVK (Nouveau), and Lavapipe (software) in the same directory, and the loader lets the application pick.

Environment variables steer the search. `VK_DRIVER_FILES` replaces the default search entirely with a colon-separated list of manifest files or directories. `VK_ADD_DRIVER_FILES` prepends to the default search. The loader ignores both when the process runs under setuid or setgid.

### OpenGL, GLES, and EGL

OpenGL remains the legacy 3D API, three decades old and still in use by CAD tools, scientific visualisation, and older games. GLES (OpenGL for Embedded Systems) provides the mobile-targeted subset. EGL supplies the platform-agnostic window-system interface that replaced GLX on Wayland, and headless rendering relies on it.

On modern Linux all three go through **libglvnd** (the GL Vendor-Neutral Dispatch library). The application links `libGL.so.1`, `libGLX.so.0`, `libEGL.so.1`, or `libGLESv2.so.2`. These do not contain the real drivers. Each works as a dispatch stub. At runtime libglvnd decides which vendor's driver receives each call, on a per-screen basis. A Mesa driver handles an AMD screen. NVIDIA's proprietary driver handles an NVIDIA screen. Both run in the same process.

The Mesa drivers live as **DRI drivers** in `/usr/lib/${triplet}/dri/`. Each comes as a shared object named `${name}_dri.so`:

```
crocus_dri.so         # Intel Gen4-7 (Haswell and earlier)
iris_dri.so           # Intel Gen8+ (Broadwell and later)
radeonsi_dri.so       # AMD GCN and RDNA
nouveau_dri.so        # NVIDIA open-source
swrast_dri.so         # software rasteriser (fallback)
zink_dri.so           # OpenGL-over-Vulkan translation layer
virtio_gpu_dri.so     # virtualised guest
```

The libglvnd loader picks a DRI driver by matching the GPU's PCI vendor and device ID against the drivers present, then `dlopen`s the match. `LIBGL_DRIVERS_PATH` overrides the search directory, and `MESA_LOADER_DRIVER_OVERRIDE` forces a specific driver.

NVIDIA's proprietary driver bundles no DRI driver. Instead it provides `libGLX_nvidia.so.0` and `libEGL_nvidia.so.0`, which register themselves with libglvnd as vendor providers. When you set `__GLX_VENDOR_LIBRARY_NAME=nvidia` (or when an NVIDIA GPU owns the screen), libglvnd dispatches GLX calls to the NVIDIA provider instead of to a DRI driver.

### VA-API

VA-API (Video Acceleration API) provides the modern interface for hardware video decode and encode, covering H.264, H.265, AV1, and VP9. Browsers, media players, and video transcoders use it.

The **loader** lives in `libva.so.2`, plus backend connectors that let the loader work across display protocols: `libva-drm.so.2` (kernel-direct), `libva-x11.so.2`, `libva-wayland.so.2`. The **drivers** live alongside the DRI drivers in `/usr/lib/${triplet}/dri/` and follow the naming convention `${name}_drv_video.so`:

| Driver file | Hardware |
|---|---|
| `iHD_drv_video.so` | Intel Broadwell and later (the modern Intel VA-API driver) |
| `i965_drv_video.so` | Intel Gen4 to 7.5 (legacy, for Haswell and earlier) |
| `radeonsi_drv_video.so` | AMD Radeon (provided by Mesa) |
| `nouveau_drv_video.so` | Nouveau (limited support) |
| `nvidia_drv_video.so` | NVIDIA proprietary (decode support, from the `nvidia-vaapi-driver` project) |

Whenever the system holds both `iHD` and `i965`, libva prefers `iHD` for any GPU it supports. `LIBVA_DRIVER_NAME` forces a specific driver, and `LIBVA_DRIVERS_PATH` overrides the search directory.

### VDPAU

VDPAU (Video Decode and Presentation API for Unix) predates VA-API. It works on X11 alone, handles decode alone, and originated at NVIDIA. The loader lives in `libvdpau.so.1`, and drivers live under `/usr/lib/vdpau/` as `libvdpau_${name}.so.1`. Modern applications use VA-API instead. VDPAU remains for legacy software like older mpv and XBMC builds.

### NVENC and NVDEC

NVIDIA exposes hardware encode and decode through two dedicated libraries that bypass the loader/driver pattern entirely. `libnvidia-encode.so.1` provides NVENC (encode), and `libnvcuvid.so.1` provides NVDEC (decode, formerly called CUVID). Applications link them directly. No loader finds them, and no manifest or discovery mechanism plays a part. FFmpeg's `h264_nvenc` and `hevc_nvenc` codecs use NVENC, and `h264_cuvid` uses NVDEC. Both belong to the proprietary NVIDIA driver bundle and come alongside the kernel module.

### EGL and GBM in the presentation path

On modern Linux the path from a rendered frame to a visible window goes through EGL and GBM. `libEGL.so.1` (dispatched through libglvnd, like OpenGL) creates rendering surfaces tied to platform windows. `libgbm.so.1` (Generic Buffer Management) allocates GPU buffers without tying them to a specific display server. Wayland compositors, direct-to-KMS applications, and any application that needs to exchange GPU buffers with a display server without going through X11 all rely on it.

Both come alongside Mesa. On NVIDIA systems the proprietary driver provides its own `libEGL_nvidia.so.0` (registered with libglvnd) and its own GBM library (`libnvidia-egl-gbm.so.1`).

---

## The vendor driver matrix

The user-mode drivers that exist for each combination of vendor and API form a fixed matrix. Understanding it makes the difference between a root filesystem where graphics work on every machine and one where they work on the developer's machine alone.

### Intel

Intel's GPU drivers remain entirely open-source and live in Mesa. Coverage splits across hardware generations because Intel's GPU architecture changed between generations.

| API | Driver | Hardware |
|---|---|---|
| OpenGL | `iris_dri.so` | Broadwell (Gen8) and later |
| OpenGL | `crocus_dri.so` | Haswell and earlier (Gen4 to 7.5) |
| Vulkan | `libvulkan_intel.so` (ANV) | Skylake (Gen9) and later |
| Vulkan | `libvulkan_intel_hasvk.so` (HasVK) | Broadwell / Haswell (Gen8) |
| VA-API | `iHD_drv_video.so` | Broadwell and later |
| VA-API | `i965_drv_video.so` | Gen4 to 7.5 |

Hardware up to Tiger Lake uses the `i915` kernel module. Lunar Lake and later use `xe`. Bundling every Intel Mesa driver covers every Intel GPU made since 2006.

### AMD

AMD's open-source stack also lives in Mesa. The modern driver set targets GCN (Graphics Core Next, 2012) and later hardware through the `amdgpu` kernel module.

| API | Driver | Notes |
|---|---|---|
| OpenGL | `radeonsi_dri.so` | GCN 1 and later (Radeon HD 7000 series, 2012+) |
| OpenGL (legacy) | `r600_dri.so` | Pre-GCN hardware (HD 2000 to 6000) |
| Vulkan | `libvulkan_radeon.so` (RADV) | The Mesa RADV driver, the default and recommended AMD Vulkan driver |
| VA-API | `radeonsi_drv_video.so` | Provided by Mesa Gallium |
| VDPAU | `libvdpau_radeonsi.so.1` | Provided by Mesa Gallium |

AMD also published **AMDVLK**, their own open-source Vulkan driver, but AMD discontinued it in 2025. RADV now acts as the canonical AMD Vulkan driver on Linux.

### NVIDIA proprietary

NVIDIA's proprietary driver comes as a monolithic bundle. One release contains every userspace library, and that release must match the loaded `nvidia` kernel module.

| API | Library | Notes |
|---|---|---|
| OpenGL / GLX | `libGLX_nvidia.so.0` | Registers with libglvnd. libglvnd dispatches to it when `__GLX_VENDOR_LIBRARY_NAME=nvidia` or when an NVIDIA GPU owns the screen |
| OpenGL core | `libnvidia-glcore.so.${ver}` | Internal; pulled in by libGLX_nvidia |
| EGL | `libEGL_nvidia.so.0` | Registers with libglvnd as the EGL vendor |
| Vulkan | `libGLX_nvidia.so.0` | The same shared object works as both the GLX provider and the Vulkan ICD. The ICD manifest at `/usr/share/vulkan/icd.d/nvidia_icd.json` points `library_path` at this file |
| EGL/Wayland | `libnvidia-egl-wayland.so.1` | Required for Wayland compositors talking to NVIDIA hardware |
| GBM | `libnvidia-egl-gbm.so.1` | NVIDIA's GBM library |
| NVENC | `libnvidia-encode.so.1` | Hardware video encode |
| NVDEC | `libnvcuvid.so.1` | Hardware video decode |
| CUDA | `libcuda.so.1` | GPU compute; also required internally by NVENC and NVDEC |

Because the kernel module and userspace libraries must match by exact release, container images typically leave NVIDIA libraries out. Instead the container runtime binds the host's NVIDIA libraries into the container at startup. The container image provides the API loaders (`libvulkan.so.1`, libglvnd, `libva.so.2`) and the software-fallback ICDs. NVIDIA's drivers arrive from the host.

### Nouveau and NVK

The open-source NVIDIA stack lives in Mesa. The OpenGL driver comes as `nouveau_dri.so`. The Vulkan driver, **NVK**, arrives as `libvulkan_nouveau.so` with its manifest at `/usr/share/vulkan/icd.d/nouveau_icd.${arch}.json`. NVK requires the open-source `nouveau` kernel module (or the newer `nvidia-open` modules on Turing and later GPUs) and carries a functional limitation: it cannot reclock the GPU without signed firmware, so performance on consumer hardware falls below the proprietary driver. It works for desktop compositing and light 3D on Turing-and-newer GPUs where the `nvidia-open` kernel modules exist.

### Software fallback

Every Mesa install bundles two software drivers that run on the CPU:

- `swrast_dri.so`: the legacy software rasteriser used by libGL when no hardware DRI driver matches. It runs slow but correct, and it ensures OpenGL applications at least start.
- `libvulkan_lvp.so` (Lavapipe) provides a software Vulkan driver with its manifest at `/usr/share/vulkan/icd.d/lvp_icd.${arch}.json`. It proves capable, and people commonly use it in CI, in containers without GPU passthrough, and for headless rendering.

Bundling the software fallbacks costs a handful of megabytes and guarantees that every application can at least initialise, which turns "no GPU detected" from a crash into a diagnosable condition.

---

## The transitive dependency surface

The GPU stack pulls in libraries that do not themselves serve GPU work. It pulls them in because the user-mode drivers link them, and understanding why each one appears makes the full dependency graph legible.

### libdrm (the kernel interface)

`libdrm.so.2` provides the userspace side of the DRM subsystem. Every user-mode driver links it because DRM ioctls on `/dev/dri/cardN` and `/dev/dri/renderDN` carry its command buffer submissions, framebuffer allocations, and display connector queries, and libdrm wraps those ioctls in C functions. Vendor-specific sub-libraries (`libdrm_amdgpu.so.1`, `libdrm_intel.so.1`, `libdrm_nouveau.so.2`, `libdrm_radeon.so.1`) provide higher-level wrappers for each vendor's ioctl surface.

### Display protocols

The GPU driver renders frames, but a frame does nothing without a window to put it in. The display-protocol libraries bridge the two:

- **X11**: `libX11.so.6`, `libxcb.so.1`, and a family of extension libraries (`libxcb-dri3.so.0`, `libxcb-present.so.0`, `libxcb-randr.so.0`, `libxcb-sync.so.1`, `libxcb-xfixes.so.0`, `libX11-xcb.so.1`, `libXext.so.6`, `libXfixes.so.3`). These enter the closure when the application or the driver uses X11 for presentation. The Vulkan WSI layer links `libxcb.so.1` directly for `VK_KHR_xcb_surface`.
- **Wayland**: `libwayland-client.so.0`. The Vulkan WSI layer links this for `VK_KHR_wayland_surface`, and EGL links it for `EGL_EXT_platform_wayland`.

A root filesystem that carries Wayland libraries alone and no X11 ones will fail to run X11 applications, and vice versa. Bundling both gives the safe default.

### Compiler and language runtimes

Mesa's user-mode drivers compile shaders at runtime. The compiler infrastructure they use pulls in a deep chain:

- **libLLVM.so** provides the shader compiler backend for Mesa's Gallium drivers (radeonsi, crocus, iris, nouveau). The versioned SONAME (`libLLVM.so.19.1`) reflects the LLVM release that Mesa builds against.
- **libstdc++.so.6**: LLVM uses C++. Every Mesa driver that links LLVM transitively links libstdc++.
- **libgcc_s.so.1**: the GCC runtime support library. It arrives alongside libstdc++ for exception-handling and stack-unwinding.
- **libc.so.6**: the C library. Every shared object in the stack links it. The glibc version that the Mesa drivers build against determines the oldest `GLIBC_*` symbol versions the root filesystem must provide.

### Compression, ELF, and FFI

LLVM's internals pull in three more libraries that round out the closure:

- **libzstd.so.1** handles Zstandard compression. LLVM uses it for compressing debug information and for its internal object-file format.
- **libelf.so.1**: ELF object-file manipulation. LLVM uses it for reading and writing ELF objects during shader compilation.
- **libffi.so.8**: the Foreign Function Interface library. LLVM's JIT infrastructure uses it to generate calls from JIT-compiled code into C functions.

These libraries stay small but essential. Without `libzstd.so.1`, libLLVM fails to load, Mesa fails to initialise, and every Vulkan and OpenGL application fails at startup.

### The 32-bit mirror

Everything described above (every loader, every driver, every transitive dependency) has a 32-bit twin. Wine, Proton, and most Windows games run as 32-bit executables. Such applications link 32-bit libraries, and those libraries require 32-bit versions of `libvulkan.so.1`, every ICD, every DRI driver, every VA-API backend, libdrm, libwayland-client, libxcb, libLLVM, and libc.

The 32-bit files live alongside the 64-bit ones in a parallel directory. On Debian and Ubuntu that path reads `/usr/lib/i386-linux-gnu/`. On Arch, Fedora, and Alpine it reads `/usr/lib32/`. The layout mirrors the 64-bit one: 32-bit `libvulkan.so.1` at `${triplet32}/libvulkan.so.1`, 32-bit ICDs at `${triplet32}/libvulkan_radeon.so` with manifests at `/usr/share/vulkan/icd.d/radeon_icd.i686.json`, 32-bit DRI drivers at `${triplet32}/dri/`. The 32-bit and 64-bit stacks stay independent at the linker level: nothing in the 64-bit tree can fulfill a 32-bit DT_NEEDED.

A root filesystem that bundles 64-bit Mesa alone cannot run 32-bit Windows games. Wine links 32-bit DXVK, which tries to load 32-bit `libvulkan.so.1`, which looks for 32-bit ICD manifests and finds none. Multilib provides the prerequisite for Wine and Proton workloads.

---

## How each loader finds its driver

The loader/driver split depends on the loader finding the right driver at runtime. Every API on Linux solves this with a combination of well-known directories and environment variable overrides.

| API | Loader | Search mechanism | Override |
|---|---|---|---|
| Vulkan | `libvulkan.so.1` | Scans `/usr/share/vulkan/icd.d/`, `/etc/vulkan/icd.d/`, `~/.config/vulkan/icd.d/` for JSON manifests | `VK_DRIVER_FILES`, `VK_ADD_DRIVER_FILES` |
| OpenGL / EGL | `libGL.so.1` etc. (libglvnd) | Matches PCI ID against `${name}_dri.so` in `/usr/lib/${triplet}/dri/` | `LIBGL_DRIVERS_PATH`, `MESA_LOADER_DRIVER_OVERRIDE`, `__GLX_VENDOR_LIBRARY_NAME` |
| VA-API | `libva.so.2` | Probes `/usr/lib/${triplet}/dri/` for `${name}_drv_video.so`, matching PCI vendor/device | `LIBVA_DRIVER_NAME`, `LIBVA_DRIVERS_PATH` |
| VDPAU | `libvdpau.so.1` | Scans `/usr/lib/vdpau/` for `libvdpau_${name}.so.1` | `VDPAU_DRIVER`, `VDPAU_DRIVER_PATH` |
| NVENC / NVDEC | (linked directly) | No loader sits in the path, and applications link `libnvidia-encode.so.1` and `libnvcuvid.so.1` directly | None |

The `*_DRIVER_FILES` and `*_DRIVERS_PATH` variables have no effect under setuid and setgid.

---

## Why it looks like this

The Linux video stack owes its shape to three forces that acted on it over decades.

The first concerns the **hardware diversity problem**. No "standard GPU" exists. The loader/driver split supplies the answer. It gives one loader per API, one vendor driver per GPU family, and a loader that discovers the right driver at runtime. The Vulkan ICD manifest format, the libglvnd dispatch table, and the VA-API driver directory offer three independent expressions of the same idea.

The second concerns the **kernel boundary**. Linux draws a hard line at the syscall interface. The kernel owns the hardware, and userspace asks it for access. DRM provides the GPU-specific expression of that boundary. Every user-mode driver, whatever the vendor, submits work through the same DRM ioctls on the same `/dev/dri/renderD*` device nodes. The kernel module and the user-mode driver must match because they speak a private protocol through ioctl numbers and struct layouts that stay outside ABI stability across versions.

The third concerns **legacy layering**. OpenGL dates back three decades, and VDPAU appeared when X11 held the sole display-server role. These APIs persist because too much software depends on them, yet they coexist with newer APIs (Vulkan, VA-API, EGL/Wayland) that cover the same ground with cleaner designs. Those layers produce redundancy. Hardware video decode remains reachable through VA-API, VDPAU, and NVDEC. 3D rendering remains reachable through OpenGL and Vulkan. Buffer allocation happens through GBM regardless of which API sits above it. Each layer exists because it solved a problem once, and the stack accumulates those solutions.

Carry away this mental model. The Linux video stack repeats a **loader/driver pattern once per API**, with a **vendor-specific driver matrix** underneath, a **kernel DRM boundary** at the bottom, and a **32-bit mirror** of the whole thing alongside it. Every library name and every on-disk path follows from that model.

<!-- vale off -->
--8<-- "_glossary.md"
<!-- vale on -->
