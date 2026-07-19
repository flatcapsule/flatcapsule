//! The seed libraries each architecture's dependency walk starts from.
//!
//! A walk can only follow references something already records, but the
//! libraries that matter most for GPU and audio are loaded at runtime by name —
//! a Vulkan driver, an ALSA bridge, a PipeWire plugin — and appear in no static
//! dependency record. This module lists those starting points, grouped by stack
//! (GPU and audio kept apart so asking for one doesn't drag in the other). The
//! lists are vendor-neutral where the host's vendor library is pulled in
//! transitively, and explicit wherever the host loads a library by bare name.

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

/// The GBM backends, which libgbm dlopens by constructed path — never through
/// a dependency record — so the walk can't reach them by reference and each
/// is named outright. `dri_gbm.so` serves every Mesa-driven GPU;
/// `nvidia-drm_gbm.so` is the proprietary NVIDIA driver's.
pub const GBM_BACKENDS: &[&str] = &["dri_gbm.so", "nvidia-drm_gbm.so"];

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

/// The audio client libraries an application links against — the PulseAudio,
/// ALSA, PipeWire, and JACK APIs — through which it reaches whatever sound
/// server the host session runs. Their host copy must be present so the client
/// uses the live server rather than a bundled stack talking to a socket that may
/// not exist. The plugins and bridges these clients load themselves are seeded
/// separately, since no reference to them survives for the walk.
pub const AUDIO_CLIENT_LIBS: &[&str] = &[
  "libpulse.so.0",
  "libpulse-simple.so.0",
  "libpulse-mainloop-glib.so.0",
  "libasound.so.2",
  "libpipewire-0.3.so.0",
  "libjack.so.0",
];

/// PipeWire's own SPA support plugins — the system, CPU, logging, loop, and
/// D-Bus helpers it loads by name as soon as the client library starts. They're
/// internal scaffolding no application names, so they leave no reference for the
/// walk; capturing only the client library would yield a PipeWire that fails to
/// start. Seeding them keeps the captured PipeWire able to come up.
pub const SPA_SUPPORT_PLUGINS: &[&str] = &["libspa-support.so", "libspa-dbus.so", "libspa-journal.so"];

/// The ALSA plugins that forward playback and control calls to PipeWire or
/// PulseAudio, for software that speaks only ALSA on a host where a sound server
/// owns the hardware. ALSA loads these by name from configuration when a stream
/// opens, so they're invisible to a reference-following walk and must be named
/// outright, or the captured ALSA would route nowhere.
pub const ALSA_BRIDGE_PLUGINS: &[&str] = &[
  "libasound_module_pcm_pipewire.so",
  "libasound_module_ctl_pipewire.so",
  "libasound_module_pcm_pulse.so",
  "libasound_module_ctl_pulse.so",
  "libasound_module_conf_pulse.so",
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
  "libcap.so",
];

/// One userspace stack a capture can ask for, named by purpose rather than by
/// the library names it implies. Keeping GPU and audio as distinct kinds lets a
/// run pull only the libraries it needs, while a combined request is just the
/// pair of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
  /// The GPU stack: rendering, compute, video, and DRM libraries, whether the
  /// host runs Mesa or NVIDIA.
  Gpu,
  /// The audio stack: the sound-server client libraries plus the ALSA bridges
  /// and PipeWire support plugins they load themselves.
  Audio,
}

impl Kind {
  /// The seed libraries for this stack — the host library names that start its
  /// walk. GPU gathers the vendor-neutral surface plus the Mesa and NVIDIA
  /// pieces the walk can't reach by reference; audio gathers the client
  /// libraries plus their bridges and support plugins. The single place a stack
  /// is translated into where its walk starts.
  pub fn seeds(self) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    match self {
      Kind::Gpu => {
        out.extend_from_slice(GPU_VENDOR_NEUTRAL);
        out.extend_from_slice(VULKAN_ICDS_MESA);
        out.extend_from_slice(GBM_BACKENDS);
        out.extend_from_slice(GPU_NVIDIA_PUBLIC);
      }
      Kind::Audio => {
        out.extend_from_slice(AUDIO_CLIENT_LIBS);
        out.extend_from_slice(SPA_SUPPORT_PLUGINS);
        out.extend_from_slice(ALSA_BRIDGE_PLUGINS);
      }
    }
    out
  }

  /// Merges several stacks' seed lists into one, each library named at most
  /// once, keeping first-seen order. Lets a multi-stack run cover every closure
  /// with one walk instead of repeating work where the stacks overlap.
  pub fn union(kinds: &[Kind]) -> Vec<&'static str> {
    use std::collections::HashSet;
    let mut seen: HashSet<&'static str> = HashSet::new();
    let mut out: Vec<&'static str> = Vec::new();
    for kind in kinds {
      for soname in kind.seeds() {
        if seen.insert(soname) {
          out.push(soname);
        }
      }
    }
    out
  }

  /// The short name for this stack, accepted on the command line and echoed on
  /// the progress line. Kept here so every place that names a stack spells it
  /// the same way.
  pub fn label(self) -> &'static str {
    match self {
      Kind::Gpu => "gpu",
      Kind::Audio => "audio",
    }
  }
}

/// The stacks one run captures: an ordered, deduplicated, never-empty set. A
/// request arrives as a loose, possibly-repeated list; this is that request
/// reduced to a value the rest of the run can trust — empty means everything, by
/// construction, so nothing downstream has to check whether any stack was
/// selected. The fixed GPU-before-audio order fixes both the merged seed order
/// and the spelling of the combined label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KindSet(Vec<Kind>);

impl KindSet {
  /// Every stack — what an unspecified request, or an explicit `all`, means.
  pub fn all() -> KindSet {
    KindSet(vec![Kind::Gpu, Kind::Audio])
  }

  /// Reduces a loose list to the definite set: each stack at most once, in the
  /// fixed order, with an empty list meaning every stack — so an empty set is
  /// unrepresentable rather than merely forbidden.
  pub fn of(kinds: &[Kind]) -> KindSet {
    if kinds.is_empty() {
      return KindSet::all();
    }
    let mut out: Vec<Kind> = Vec::new();
    for kind in [Kind::Gpu, Kind::Audio] {
      if kinds.contains(&kind) {
        out.push(kind);
      }
    }
    KindSet(out)
  }

  /// Whether this stack was asked for — checked before running a stack's own
  /// finishing step.
  pub fn wants(&self, kind: Kind) -> bool {
    self.0.contains(&kind)
  }

  /// The merged seed list for everything this set covers: the libraries every
  /// per-architecture walk starts from, each named at most once even where the
  /// stacks overlap.
  pub fn seeds(&self) -> Vec<&'static str> {
    Kind::union(&self.0)
  }

  /// The one-line spelling of the set: each stack's short name joined in the
  /// fixed order.
  pub fn label(&self) -> String {
    self.0.iter().map(|kind| kind.label()).collect::<Vec<_>>().join("+")
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn audio_all_contains_pulse_and_alsa_clients() {
    let seeds = Kind::Audio.seeds();
    assert!(seeds.contains(&"libpulse.so.0"), "audio_all missing libpulse.so.0");
    assert!(seeds.contains(&"libasound.so.2"), "audio_all missing libasound.so.2");
    assert!(seeds.contains(&"libpipewire-0.3.so.0"), "audio_all missing libpipewire-0.3.so.0");
  }

  #[test]
  fn audio_all_contains_alsa_bridge_plugins() {
    let seeds = Kind::Audio.seeds();
    assert!(seeds.contains(&"libasound_module_pcm_pipewire.so"), "audio_all missing the PipeWire ALSA bridge plugin");
    assert!(seeds.contains(&"libasound_module_pcm_pulse.so"), "audio_all missing the PulseAudio ALSA bridge plugin");
  }

  #[test]
  fn audio_all_contains_spa_support_plugins() {
    let seeds = Kind::Audio.seeds();
    assert!(
      seeds.contains(&"libspa-support.so"),
      "audio_all missing libspa-support.so — libpipewire fails pw_init without it"
    );
  }

  #[test]
  fn gpu_seeds_contain_gbm_backends() {
    let seeds = Kind::Gpu.seeds();
    assert!(seeds.contains(&"dri_gbm.so"), "gpu seeds missing dri_gbm.so — EGL-on-GBM fails without it");
    assert!(seeds.contains(&"nvidia-drm_gbm.so"), "gpu seeds missing the NVIDIA GBM backend");
  }

  #[test]
  fn kinds_union_is_dedup_preserving() {
    let union = Kind::union(&[Kind::Gpu, Kind::Audio]);
    let mut seen: std::collections::HashSet<&'static str> = std::collections::HashSet::new();
    for soname in &union {
      assert!(seen.insert(*soname), "kinds_union returned duplicate soname: {}", soname);
    }
  }

  #[test]
  fn kinds_union_covers_both_kinds() {
    let union = Kind::union(&[Kind::Gpu, Kind::Audio]);
    assert!(union.contains(&"libGL.so.1"), "kinds_union missing GPU seed");
    assert!(union.contains(&"libpulse.so.0"), "kinds_union missing audio seed");
  }

  #[test]
  fn kindset_empty_means_everything() {
    // Emptiness is unrepresentable: naming nothing is every stack.
    assert_eq!(KindSet::of(&[]), KindSet::all());
    assert!(KindSet::of(&[]).wants(Kind::Gpu));
    assert!(KindSet::of(&[]).wants(Kind::Audio));
  }

  #[test]
  fn kindset_order_and_dedup_are_fixed() {
    // The GPU-before-audio order holds no matter how the request was
    // spelled, and a repeated choice collapses — both the seed list
    // and the label depend on it.
    assert_eq!(KindSet::of(&[Kind::Audio, Kind::Gpu]), KindSet::all());
    assert_eq!(KindSet::of(&[Kind::Gpu, Kind::Gpu]), KindSet::of(&[Kind::Gpu]));
    assert_eq!(KindSet::of(&[Kind::Audio, Kind::Gpu]).seeds(), Kind::union(&[Kind::Gpu, Kind::Audio]));
  }

  #[test]
  fn kindset_labels_spell_the_progress_line() {
    assert_eq!(KindSet::of(&[Kind::Gpu]).label(), "gpu");
    assert_eq!(KindSet::of(&[Kind::Audio]).label(), "audio");
    assert_eq!(KindSet::all().label(), "gpu+audio");
  }

  #[test]
  fn kindset_wants_narrow_sets() {
    let gpu_only = KindSet::of(&[Kind::Gpu]);
    assert!(gpu_only.wants(Kind::Gpu));
    assert!(!gpu_only.wants(Kind::Audio));
  }
}
