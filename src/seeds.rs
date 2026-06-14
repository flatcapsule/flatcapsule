//! The seed libraries the dependency walk starts from, and the parts list the
//! audio diagnostic checks a host against.
//!
//! A walk can only follow references something already records, but the
//! libraries that matter most for the GPU stack are loaded at runtime by name — a
//! Vulkan driver, a vendor implementation named in a manifest — and appear in no
//! static dependency record. The lists below name those starting points: they are
//! vendor-neutral where the host's vendor library is pulled in transitively, and
//! explicit wherever the host loads a library by bare name.
//!
//! Asking whether a host could supply an audio stack is a different question, and
//! it too needs something definite to ask about, so the parts list a finished
//! audio capsule depends on lives here alongside them. Several of those names
//! carry a release suffix that shifts between distributions, so its entries are
//! the stable part of a name rather than an exact filename, and a host is checked
//! by prefix.

/// The vendor-neutral GPU entry points an application links against by
/// convention: the public OpenGL, EGL, Vulkan-loader, video-acceleration, and
/// DRM library names. Starting the walk here lets the dependency closure pull in
/// whatever concrete vendor implementation the host has, so the same list works
/// on a Mesa host and an NVIDIA host. Vendor-specific pieces a generic library
/// can't reach by reference are seeded separately.
pub const GPU_VENDOR_NEUTRAL: &[&str] = &[
  // GLVND vendor-neutral entry points
  "libEGL.so.1",
  "libGL.so.1",
  "libGLESv1_CM.so.1",
  "libGLESv2.so.2",
  "libGLX.so.0",
  "libGLdispatch.so.0",
  "libOpenGL.so.0",
  "libOpenCL.so.1",
  // Mesa
  "libEGL_mesa.so.0",
  "libGLX_mesa.so.0",
  "libgbm.so.1",
  // Vulkan ICDs are loaded by the loader via dlopen at runtime, not listed
  // in any DT_NEEDED, so the closure won't reach them — the common Mesa ICDs
  // are seeded explicitly below.
  "libvulkan.so.1",
  // VDPAU + VA-API for video accel
  "libvdpau.so.1",
  "libva.so.1",
  "libva.so.2",
  "libva-drm.so.1",
  "libva-drm.so.2",
  "libva-glx.so.1",
  "libva-glx.so.2",
  "libva-x11.so.1",
  "libva-x11.so.2",
  "libva-wayland.so.1",
  "libva-wayland.so.2",
  // DRM
  "libdrm.so.2",
  "libdrm_amdgpu.so.1",
  "libdrm_etnaviv.so.1",
  "libdrm_freedreno.so.1",
  "libdrm_intel.so.1",
  "libdrm_nouveau.so.2",
  "libdrm_radeon.so.1",
  "libdrm_tegra.so.0",
];

/// Mesa's Vulkan drivers, which are never linked directly: the Vulkan loader
/// picks one and loads it by bare name when an application creates an instance,
/// guided by an ICD manifest read at runtime. Because that happens dynamically,
/// none of these appears in a dependency record the walk could follow, so each
/// is named explicitly — otherwise the closure would capture the loader and
/// leave the driver that does the real rendering behind.
pub const VULKAN_ICDS_MESA: &[&str] = &[
  "libvulkan_intel.so",
  "libvulkan_radeon.so",
  "libvulkan_lvp.so",
  "libvulkan_broadcom.so",
  "libvulkan_freedreno.so",
  "libvulkan_panfrost.so",
  "libvulkan_virtio.so",
  "libvulkan_nouveau.so",
];

/// NVIDIA's application-facing libraries, for a host running the proprietary
/// driver: its own OpenGL and Vulkan, the compute and video stacks (CUDA,
/// OpenCL, encode/decode, optical flow), and the EGL glue for GBM, Wayland, and
/// X. Many are loaded by name or exist only on an NVIDIA system, so they can't
/// be reached from the generic entry points. On a non-NVIDIA host they resolve
/// to nothing and are skipped, so the same list stays correct everywhere.
pub const GPU_NVIDIA_PUBLIC: &[&str] = &[
  "libEGL_nvidia.so.0",
  "libGLESv1_CM_nvidia.so.1",
  "libGLESv2_nvidia.so.2",
  "libGLX_nvidia.so.0",
  "libXNVCtrl.so.0",
  "libcuda.so.1",
  "libcudadebugger.so.1",
  "libnvcuvid.so.1",
  "libnvidia-allocator.so.1",
  "libnvidia-api.so.1",
  "libnvidia-cfg.so.1",
  "libnvidia-egl-gbm.so.1",
  "libnvidia-egl-wayland.so.1",
  "libnvidia-egl-xcb.so.1",
  "libnvidia-egl-xlib.so.1",
  "libnvidia-encode.so.1",
  "libnvidia-fbc.so.1",
  "libnvidia-ifr.so.1",
  "libnvidia-ml.so.1",
  "libnvidia-ngx.so.1",
  "libnvidia-opencl.so.1",
  "libnvidia-opticalflow.so.1",
  "libnvidia-ptxjitcompiler.so.1",
  "libnvoptix.so.1",
  "libvdpau_nvidia.so.1",
];

/// The full list of library identities a finished audio capsule depends on,
/// read only by the read-only audio diagnostic to report each as present or
/// missing on a host. Unlike the seed lists above, it is not a walk starting
/// point: it includes the client entry points and plugins plus the internal
/// helpers and transitive libraries the closure pulls in behind them. Entries
/// are name prefixes, not exact filenames, so a moving version suffix still
/// matches without updating this list.
pub const AUDIO_BOM: &[&str] = &[
  // ───── Tier 1: client API surface ─────
  "libpulse.so",
  "libpulse-simple.so",
  "libpulse-mainloop-glib.so",
  "libasound.so",
  "libpipewire-",
  "libjack.so",
  // ───── Tier 2: libpulse internal helper (version per release) ─────
  "libpulsecommon-",
  // ───── Tier 3: ALSA→server bridge plugins ─────
  "libasound_module_pcm_pipewire.so",
  "libasound_module_ctl_pipewire.so",
  "libasound_module_pcm_pulse.so",
  "libasound_module_ctl_pulse.so",
  "libasound_module_conf_pulse.so",
  // ───── Tier 4: PipeWire SPA support plugins ─────
  "libspa-support.so",
  "libspa-dbus.so",
  "libspa-journal.so",
  // ───── Tier 5: transitive deps the closure pulls in ─────
  "libsndfile.so",
  "libasyncns.so",
  "libdbus-1.so",
  "libsystemd.so",
];
