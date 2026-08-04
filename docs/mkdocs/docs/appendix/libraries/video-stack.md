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

Every graphical Linux application sits on top of a stack of shared libraries that translate high-level API calls into commands the GPU can execute. The stack is large — a typical Vulkan application loads forty or fifty shared objects before it draws a frame — but it is not chaotic. It follows a small set of recurring patterns. This page develops the mental model behind those patterns so that when you encounter an unfamiliar library name you can place it immediately: what it does, why it is there, and what depends on it.

---

## The layered architecture

Linux exposes the GPU through four layers. From top to bottom:

1.  **The application** links against one or more high-level API libraries — Vulkan for 3D rendering and compute, OpenGL for legacy 3D and CAD, VA-API for hardware video decode.

2.  Each of those API libraries is a **loader**. It does not implement the API itself; it discovers and `dlopen`s a vendor-specific **user-mode driver** and forwards every call to it. For Vulkan the driver is called an ICD (Installable Client Driver); for OpenGL it is a DRI driver; for VA-API it is a backend.

3.  The user-mode driver talks to the **kernel** through DRM (Direct Rendering Manager). The kernel side is one module per GPU vendor: `i915` or `xe` for Intel, `amdgpu` for AMD, `nvidia` or `nouveau` for NVIDIA.

4.  The kernel drives the **hardware** — setting display modes, submitting command buffers, managing GPU memory.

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

Three consequences follow from this model and explain almost every
"graphics does not work" situation:

- **A loader without a driver is useless.** Installing `libvulkan.so.1` does not give an application Vulkan — the loader needs at least one ICD that can talk to actual hardware.
- **A driver without the matching kernel module is useless.** The user-mode driver expects a specific kernel-side counterpart. Mesa's `radeonsi` needs the `amdgpu` kernel module; NVIDIA's user-mode libraries need the `nvidia` kernel module of the exact same release.
- **Drivers are vendor-specific.** "GPU support" is not one package — it is a per-vendor user-mode driver selected at runtime based on what hardware is present. A root filesystem that ships every Mesa driver supports Intel, AMD, and Nouveau on any machine, because the loader picks the right one.

---

## The API surfaces

Every graphics and video API on Linux follows the same loader/driver pattern. The loader is a shared object the application links against; the driver is a separate shared object the loader discovers and `dlopen`s at runtime.

### Vulkan

Vulkan is the modern 3D rendering and compute API. It is the primary target for new games, GPU compute frameworks, and any application that needs explicit control over GPU scheduling and memory.

The **loader** is `libvulkan.so.1`. An application links it directly and calls `vkCreateInstance` as its first Vulkan operation. The loader's job is to discover every ICD installed on the system, ask each one which physical devices it can drive, and present the union to the application.

An **ICD** is a shared object that implements the Vulkan API for one vendor or GPU family. The loader finds ICDs by scanning for JSON manifest files in three directories, in order: `/usr/share/vulkan/icd.d/`, `/etc/vulkan/icd.d/`, and `${XDG_CONFIG_HOME}/vulkan/icd.d/` (defaulting to `~/.config/vulkan/icd.d/`). Every `.json` file in these directories is parsed. The key field is `library_path`, which names the ICD shared object:

```json
{
    "ICD": {
        "api_version": "1.3.230",
        "library_path": "/usr/lib/x86_64-linux-gnu/libvulkan_radeon.so"
    },
    "file_format_version": "1.0.0"
}
```

The loader `dlopen`s each `library_path`, calls into the ICD to enumerate physical devices, and aggregates the results. Multiple ICDs coexisting is the norm — a typical Mesa install ships RADV (AMD), ANV (Intel), NVK (Nouveau), and Lavapipe (software) in the same directory, and the loader lets the application pick.

The search can be steered with environment variables. `VK_DRIVER_FILES` replaces the default search entirely with a colon-separated list of manifest files or directories. `VK_ADD_DRIVER_FILES` prepends to the default search. These are ignored when the process runs under setuid or setgid.

### OpenGL, GLES, and EGL

OpenGL is the legacy 3D API — three decades old, still used by CAD tools, scientific visualisation, and older games. GLES (OpenGL for Embedded Systems) is the mobile-targeted subset. EGL is the platform-agnostic window-system interface that replaced GLX on Wayland and is used for headless rendering.

On modern Linux all three go through **libglvnd** (the GL Vendor-Neutral Dispatch library). The application links `libGL.so.1`, `libGLX.so.0`, `libEGL.so.1`, or `libGLESv2.so.2`. These are not the real implementations — they are dispatch stubs. At runtime libglvnd decides which vendor's implementation to forward each call to, on a per-screen basis: Mesa for an AMD screen, NVIDIA's proprietary driver for an NVIDIA screen, both in the same process.

The Mesa implementations live as **DRI drivers** in `/usr/lib/${triplet}/dri/`. Each is a shared object named `${name}_dri.so`:

```
crocus_dri.so         # Intel Gen4-7 (Haswell and earlier)
iris_dri.so           # Intel Gen8+ (Broadwell and later)
radeonsi_dri.so       # AMD GCN and RDNA
nouveau_dri.so        # NVIDIA open-source
swrast_dri.so         # software rasteriser (fallback)
zink_dri.so           # OpenGL-over-Vulkan translation layer
virtio_gpu_dri.so     # virtualised guest
```

The libglvnd loader picks a DRI driver by matching the GPU's PCI vendor and device ID against the drivers present, then `dlopen`s the match. The search directory is overridable with `LIBGL_DRIVERS_PATH`; a specific driver can be forced with `MESA_LOADER_DRIVER_OVERRIDE`.

NVIDIA's proprietary driver does not ship a DRI driver. Instead it provides `libGLX_nvidia.so.0` and `libEGL_nvidia.so.0`, which register themselves with libglvnd as vendor providers. When `__GLX_VENDOR_LIBRARY_NAME=nvidia` is set (or when the screen is owned by an NVIDIA GPU), libglvnd dispatches GLX calls to the NVIDIA provider instead of to a DRI driver.

### VA-API

VA-API (Video Acceleration API) is the modern interface for hardware video decode and encode — H.264, H.265, AV1, VP9. Browsers, media players, and video transcoders use it.

The **loader** is `libva.so.2`, plus backend connectors that let the loader work across display protocols: `libva-drm.so.2` (kernel-direct), `libva-x11.so.2`, `libva-wayland.so.2`. The **drivers** live alongside the DRI drivers in `/usr/lib/${triplet}/dri/` and follow the naming convention `${name}_drv_video.so`:

| Driver file | Hardware |
|---|---|
| `iHD_drv_video.so` | Intel Broadwell and later (the modern Intel VA-API driver) |
| `i965_drv_video.so` | Intel Gen4–7.5 (legacy, for Haswell and earlier) |
| `radeonsi_drv_video.so` | AMD Radeon (provided by Mesa) |
| `nouveau_drv_video.so` | Nouveau (limited support) |
| `nvidia_drv_video.so` | NVIDIA proprietary (decode-only, from the `nvidia-vaapi-driver` project) |

If both `iHD` and `i965` are installed, `iHD` is preferred for any GPU it supports. `LIBVA_DRIVER_NAME` forces a specific driver; `LIBVA_DRIVERS_PATH` overrides the search directory.

### VDPAU

VDPAU (Video Decode and Presentation API for Unix) predates VA-API. It is X11-only, decode-only, and originated at NVIDIA. The loader is `libvdpau.so.1`; drivers live under `/usr/lib/vdpau/` as `libvdpau_${name}.so.1`. Modern applications use VA-API instead; VDPAU remains for legacy software like older mpv and XBMC builds.

### NVENC and NVDEC

NVIDIA exposes hardware encode and decode through two dedicated libraries that bypass the loader/driver pattern entirely. `libnvidia-encode.so.1` provides NVENC (encode); `libnvcuvid.so.1` provides NVDEC (decode, formerly called CUVID). Applications link them directly — there is no loader, no manifest, no discovery mechanism. FFmpeg's `h264_nvenc` and `hevc_nvenc` codecs use NVENC; `h264_cuvid` uses NVDEC. Both are part of the proprietary NVIDIA driver bundle and ship alongside the kernel module.

### EGL and GBM in the presentation path

On modern Linux the path from a rendered frame to a visible window goes through EGL and GBM. `libEGL.so.1` (dispatched through libglvnd, like OpenGL) creates rendering surfaces tied to platform windows. `libgbm.so.1` (Generic Buffer Management) allocates GPU buffers without tying them to a specific display server — it is used by Wayland compositors, direct-to-KMS applications, and anywhere an application needs to exchange GPU buffers with a display server without going through X11.

Both ship alongside Mesa. On NVIDIA systems the proprietary driver provides its own `libEGL_nvidia.so.0` (registered with libglvnd) and its own GBM implementation (`libnvidia-egl-gbm.so.1`).

---

## The vendor driver matrix

Which user-mode drivers exist for which combination of vendor and API is a fixed matrix. Understanding it is the difference between a root filesystem where graphics work on every machine and one where they work only on the developer's.

### Intel

Intel's GPU drivers are entirely open-source and live in Mesa. Coverage is split across hardware generations because Intel's GPU architecture changed substantially between generations.

| API | Driver | Hardware |
|---|---|---|
| OpenGL | `iris_dri.so` | Broadwell (Gen8) and later |
| OpenGL | `crocus_dri.so` | Haswell and earlier (Gen4–7.5) |
| Vulkan | `libvulkan_intel.so` (ANV) | Skylake (Gen9) and later |
| Vulkan | `libvulkan_intel_hasvk.so` (HasVK) | Broadwell / Haswell (Gen8) |
| VA-API | `iHD_drv_video.so` | Broadwell and later |
| VA-API | `i965_drv_video.so` | Gen4–7.5 |

The kernel module is `i915` for hardware up to Tiger Lake; `xe` for Lunar Lake and later. Shipping every Intel Mesa driver covers every Intel GPU made since 2006.

### AMD

AMD's open-source stack also lives in Mesa. The modern driver set targets GCN (Graphics Core Next, 2012) and later hardware through the `amdgpu` kernel module.

| API | Driver | Notes |
|---|---|---|
| OpenGL | `radeonsi_dri.so` | GCN 1 and later (Radeon HD 7000 series, 2012+) |
| OpenGL (legacy) | `r600_dri.so` | Pre-GCN hardware (HD 2000–6000) |
| Vulkan | `libvulkan_radeon.so` (RADV) | The Mesa RADV driver — the default and recommended AMD Vulkan driver |
| VA-API | `radeonsi_drv_video.so` | Provided by Mesa Gallium |
| VDPAU | `libvdpau_radeonsi.so.1` | Provided by Mesa Gallium |

AMD also published **AMDVLK**, their own open-source Vulkan driver, but AMD discontinued it in 2025. RADV is now the canonical AMD Vulkan driver on Linux.

### NVIDIA proprietary

NVIDIA's proprietary driver is a monolithic bundle — one release ships every userspace library, and that release must match the loaded `nvidia` kernel module exactly.

| API | Library | Notes |
|---|---|---|
| OpenGL / GLX | `libGLX_nvidia.so.0` | Registers with libglvnd; dispatched to when `__GLX_VENDOR_LIBRARY_NAME=nvidia` or when the screen is NVIDIA-owned |
| OpenGL core | `libnvidia-glcore.so.${ver}` | Internal; pulled in by libGLX_nvidia |
| EGL | `libEGL_nvidia.so.0` | Registers with libglvnd as the EGL vendor |
| Vulkan | `libGLX_nvidia.so.0` | The same shared object serves as both the GLX provider and the Vulkan ICD — the ICD manifest at `/usr/share/vulkan/icd.d/nvidia_icd.json` points `library_path` at this file |
| EGL/Wayland | `libnvidia-egl-wayland.so.1` | Required for Wayland compositors talking to NVIDIA hardware |
| GBM | `libnvidia-egl-gbm.so.1` | NVIDIA's GBM implementation |
| NVENC | `libnvidia-encode.so.1` | Hardware video encode |
| NVDEC | `libnvcuvid.so.1` | Hardware video decode |
| CUDA | `libcuda.so.1` | GPU compute; also required internally by NVENC and NVDEC |

Because the kernel module and userspace libraries must match by exact release, NVIDIA libraries are typically not bundled in container images. Instead the container runtime binds the host's NVIDIA libraries into the container at startup. The container image provides the API loaders (`libvulkan.so.1`, libglvnd, `libva.so.2`) and the software-fallback ICDs; NVIDIA's implementations arrive from the host.

### Nouveau and NVK

The open-source NVIDIA stack lives in Mesa. The OpenGL driver is `nouveau_dri.so`; the Vulkan driver is **NVK**, shipped as `libvulkan_nouveau.so` with its manifest at `/usr/share/vulkan/icd.d/nouveau_icd.${arch}.json`. NVK requires the open-source `nouveau` kernel module (or the newer `nvidia-open` modules on Turing and later GPUs) and has a functional limitation: it cannot reclock the GPU without signed firmware, so performance on consumer hardware is lower than the proprietary driver. It is viable for desktop compositing and light 3D on Turing-and-newer GPUs where the `nvidia-open` kernel modules are available.

### Software fallback

Every Mesa install ships two software implementations that run on the CPU:

- `swrast_dri.so` — the legacy software rasteriser used by libGL when no hardware DRI driver matches. Slow but correct; ensures OpenGL applications at least start.
- `libvulkan_lvp.so` (Lavapipe) — a software Vulkan implementation with its manifest at `/usr/share/vulkan/icd.d/lvp_icd.${arch}.json`. Surprisingly capable; commonly used in CI, in containers without GPU passthrough, and for headless rendering.

Shipping the software fallbacks costs a few megabytes and guarantees that every application can at least initialise, which turns "no GPU detected" from a crash into a diagnosable condition.

---

## The transitive dependency surface

The GPU stack pulls in libraries that are not themselves GPU libraries. They are pulled in because the user-mode drivers link them, and understanding why each one is there makes the full dependency graph legible.

### libdrm — the kernel interface

`libdrm.so.2` is the userspace side of the DRM subsystem. Every user-mode driver links it because submitting a command buffer to the GPU, allocating a framebuffer, or querying a display connector all go through DRM ioctls on `/dev/dri/cardN` and `/dev/dri/renderDN`, and libdrm wraps those ioctls in C functions. Vendor-specific sub-libraries (`libdrm_amdgpu.so.1`, `libdrm_intel.so.1`, `libdrm_nouveau.so.2`, `libdrm_radeon.so.1`) provide higher-level wrappers for each vendor's ioctl surface.

### Display protocols

The GPU driver renders frames, but a frame is useless without a window to put it in. The display-protocol libraries bridge the two:

- **X11**: `libX11.so.6`, `libxcb.so.1`, and a family of extension libraries (`libxcb-dri3.so.0`, `libxcb-present.so.0`, `libxcb-randr.so.0`, `libxcb-sync.so.1`, `libxcb-xfixes.so.0`, `libX11-xcb.so.1`, `libXext.so.6`, `libXfixes.so.3`). These are pulled in when the application or the driver uses X11 for presentation. The Vulkan WSI layer links `libxcb.so.1` directly for `VK_KHR_xcb_surface`.
- **Wayland**: `libwayland-client.so.0`. The Vulkan WSI layer links this for `VK_KHR_wayland_surface`; EGL links it for `EGL_EXT_platform_wayland`.

A root filesystem that only ships Wayland libraries and not X11 ones will fail to run X11 applications and vice versa. Shipping both is the safe default.

### Compiler and language runtimes

Mesa's user-mode drivers compile shaders at runtime. The compiler infrastructure they use pulls in a substantial chain:

- **libLLVM.so** — Mesa's Gallium drivers (radeonsi, crocus, iris, nouveau) use LLVM as their shader compiler backend. The versioned SONAME (`libLLVM.so.19.1`) reflects the LLVM release Mesa was built against.
- **libstdc++.so.6** — LLVM is written in C++. Every Mesa driver that links LLVM transitively links libstdc++.
- **libgcc_s.so.1** — the GCC runtime support library. Pulled in alongside libstdc++ for exception-handling and stack-unwinding.
- **libc.so.6** — the C library. Every shared object in the stack links it. The glibc version the Mesa drivers were compiled against determines the minimum `GLIBC_*` symbol versions the root filesystem must provide.

### Compression, ELF, and FFI

LLVM's internals pull in three more libraries that round out the closure:

- **libzstd.so.1** — Zstandard compression. LLVM uses it for compressing debug information and for its internal object-file format.
- **libelf.so.1** — ELF object-file manipulation. LLVM uses it for reading and writing ELF objects during shader compilation.
- **libffi.so.8** — the Foreign Function Interface library. LLVM's JIT infrastructure uses it to generate calls from JIT-compiled code into C functions.

These are small but load-bearing. If `libzstd.so.1` is absent, libLLVM fails to load, Mesa fails to initialise, and every Vulkan and OpenGL application fails at startup.

### The 32-bit mirror

Everything described above — every loader, every driver, every transitive dependency — has a 32-bit twin. Wine, Proton, and most Windows games are 32-bit executables. They link 32-bit libraries, and those libraries need 32-bit versions of `libvulkan.so.1`, every ICD, every DRI driver, every VA-API backend, libdrm, libwayland-client, libxcb, libLLVM, and libc.

The 32-bit files live alongside the 64-bit ones in a parallel directory. On Debian and Ubuntu that is `/usr/lib/i386-linux-gnu/`; on Arch, Fedora, and Alpine it is `/usr/lib32/`. The layout is a mirror image: 32-bit `libvulkan.so.1` at `${triplet32}/libvulkan.so.1`, 32-bit ICDs at `${triplet32}/libvulkan_radeon.so` with manifests at `/usr/share/vulkan/icd.d/radeon_icd.i686.json`, 32-bit DRI drivers at `${triplet32}/dri/`. The 32-bit and 64-bit stacks are independent at the linker level — nothing in the 64-bit tree can satisfy a 32-bit DT_NEEDED.

A root filesystem that ships only 64-bit Mesa will fail to run 32-bit Windows games because Wine will link 32-bit DXVK, which will try to load 32-bit `libvulkan.so.1`, which will look for 32-bit ICD manifests — and find none. Multilib is a prerequisite for Wine and Proton workloads.

---

## How each loader finds its driver

The loader/driver split depends on the loader being able to find the right driver at runtime. Every API on Linux solves this with a combination of well-known directories and environment variable overrides.

| API | Loader | Search mechanism | Override |
|---|---|---|---|
| Vulkan | `libvulkan.so.1` | Scans `/usr/share/vulkan/icd.d/`, `/etc/vulkan/icd.d/`, `~/.config/vulkan/icd.d/` for JSON manifests | `VK_DRIVER_FILES`, `VK_ADD_DRIVER_FILES` |
| OpenGL / EGL | `libGL.so.1` etc. (libglvnd) | Matches PCI ID against `${name}_dri.so` in `/usr/lib/${triplet}/dri/` | `LIBGL_DRIVERS_PATH`, `MESA_LOADER_DRIVER_OVERRIDE`, `__GLX_VENDOR_LIBRARY_NAME` |
| VA-API | `libva.so.2` | Probes `/usr/lib/${triplet}/dri/` for `${name}_drv_video.so`, matching PCI vendor/device | `LIBVA_DRIVER_NAME`, `LIBVA_DRIVERS_PATH` |
| VDPAU | `libvdpau.so.1` | Scans `/usr/lib/vdpau/` for `libvdpau_${name}.so.1` | `VDPAU_DRIVER`, `VDPAU_DRIVER_PATH` |
| NVENC / NVDEC | (linked directly) | No loader — applications link `libnvidia-encode.so.1` and `libnvcuvid.so.1` directly | None |

All `*_DRIVER_FILES` and `*_DRIVERS_PATH` variables are ignored under setuid and setgid.

---

## Why it looks like this

The Linux video stack is the shape it is because of three forces that have acted on it over decades.

The first is the **hardware diversity problem**. There is no "standard GPU." The loader/driver split is the answer: ship one loader per API, let vendors ship one driver per GPU family, and let the loader discover which driver to use at runtime. The Vulkan ICD manifest format, the libglvnd dispatch table, and the VA-API driver directory are three independent expressions of the same idea.

The second is the **kernel boundary**. Linux draws a hard line at the syscall interface: the kernel owns the hardware, userspace asks the kernel for things. DRM is the GPU-specific expression of that boundary. Every user-mode driver, regardless of vendor, submits work through the same DRM ioctls on the same `/dev/dri/renderD*` device nodes. The kernel module and the user-mode driver must match because they speak a private protocol through ioctl numbers and struct layouts that are not ABI-stable across versions.

The third is **legacy layering**. OpenGL is three decades old; VDPAU was designed when X11 was the only display server. These APIs persist — too much software depends on them — but they coexist with newer APIs (Vulkan, VA-API, EGL/Wayland) that cover the same ground with cleaner designs. The result is apparent redundancy: hardware video decode is reachable through VA-API, VDPAU, and NVDEC; 3D rendering through OpenGL and Vulkan; buffer allocation through GBM regardless of which API sits above it. Each layer exists because it solved a problem at a particular point in time, and the stack is the accumulation of those solutions.

The mental model to carry away is this: the Linux video stack is a **loader/driver pattern repeated once per API**, with a **vendor-specific driver matrix** underneath, a **kernel DRM boundary** at the bottom, and a **32-bit mirror** of the whole thing alongside it. Every library name and every on-disk path is a consequence of that model.

--8<-- "_glossary.md"
