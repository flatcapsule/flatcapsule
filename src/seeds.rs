//! The seed libraries each architecture's dependency walk starts from.
//!
//! A walk follows references recorded in a dependency graph, yet the libraries
//! that matter most for GPU and audio reach the process at runtime by name
//! (a Vulkan driver, an ALSA bridge, a PipeWire plugin), and no static
//! dependency record mentions them. This module lists those starting points,
//! grouped by stack, with GPU and audio kept apart so a request for one stack
//! leaves the other alone. The lists stay vendor-neutral where the host's
//! vendor library comes in transitively, and explicit wherever the host loads
//! a library by bare name. A seed may also take the form of a glob over the
//! host's file names, which the walk expands.

/// One starting point for a stack's walk, either an exact soname or a glob
/// over the names a host may carry.
///
/// The variant makes the difference explicit. The walk parses a glob and
/// expands it against this architecture's host search locations, while it
/// queues an exact name as written. No consumer infers a pattern from the
/// text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Seed {
  /// A library with one stable soname.
  Exact(&'static str),
  /// A file-name glob, such as `*libnvidia*`.
  Glob(&'static str),
}

/// The vendor-neutral GPU entry points an application links against by
/// convention, meaning the public OpenGL, EGL, Vulkan-loader,
/// video-acceleration, and DRM library names. Starting the walk here lets the
/// dependency closure pull in whatever concrete vendor library the host
/// carries, so the same list works on a Mesa host and an NVIDIA host.
/// Vendor-specific pieces a generic library can't reach by reference get a
/// separate seed.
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
  // The loader dlopens Vulkan ICDs at runtime and no DT_NEEDED entry names
  // them, so the closure won't reach them. The common Mesa ICDs appear
  // explicitly below.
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

/// Mesa's Vulkan drivers, which never link directly. The Vulkan loader picks
/// one and loads it by bare name when an application creates an instance,
/// guided by an ICD manifest read at runtime. Because that load happens at
/// runtime, none of these appears in a dependency record the walk could
/// follow, so each one needs an explicit name. Without that name the closure
/// would capture the loader and leave the driver that does the real rendering
/// behind.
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

/// The GBM backends, which libgbm dlopens by a constructed path and never
/// through a dependency record, so the walk can't reach them by reference and
/// each one needs an explicit name. `dri_gbm.so` serves every Mesa-driven GPU,
/// and `nvidia-drm_gbm.so` belongs to the proprietary NVIDIA driver.
pub const GBM_BACKENDS: &[&str] = &["dri_gbm.so", "nvidia-drm_gbm.so"];

/// The NVIDIA families a host loads by bare name whose members vary by release.
/// The walk parses each entry as a glob, and the list below holds the names
/// outside the family.
pub const GPU_NVIDIA_GLOBS: &[&str] = &["*libnvidia*"];

/// NVIDIA's application-facing libraries, for a host running the proprietary
/// driver. These cover its own OpenGL and Vulkan, the compute and video stacks
/// (CUDA, OpenCL, encode/decode, optical flow), and the EGL glue for GBM,
/// Wayland, and X. The host loads some by name, and others exist on an NVIDIA
/// system alone, so the generic entry points can't reach them. On a non-NVIDIA
/// host they resolve to nothing and the walk skips them, so the same list stays
/// correct everywhere.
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

/// The audio client libraries an application links against, covering the
/// PulseAudio, ALSA, PipeWire, and JACK APIs, through which it reaches
/// whatever sound server the host session runs. Their host copy must stay
/// present so the client uses the live server and not a bundled stack talking
/// to a socket that may not exist. The plugins and bridges these clients load
/// themselves need a separate seed, since no reference to them survives for
/// the walk.
pub const AUDIO_CLIENT_LIBS: &[&str] = &[
  "libpulse.so.0",
  "libpulse-simple.so.0",
  "libpulse-mainloop-glib.so.0",
  "libasound.so.2",
  "libpipewire-0.3.so.0",
  "libjack.so.0",
];

/// PipeWire's own SPA support plugins, meaning the system, CPU, logging, loop,
/// and D-Bus helpers it loads by name as soon as the client library starts.
/// These form internal scaffolding no application names, so they leave no
/// reference for the walk. Capturing the client library alone would yield a
/// PipeWire that fails to start. Seeding them keeps the captured PipeWire able
/// to come up.
pub const SPA_SUPPORT_PLUGINS: &[&str] = &["libspa-support.so", "libspa-dbus.so", "libspa-journal.so"];

/// The ALSA plugins that forward playback and control calls to PipeWire or
/// PulseAudio, for software that speaks nothing but ALSA on a host where a
/// sound server owns the hardware. ALSA loads these by name from configuration
/// when a stream opens, so a reference-following walk can't see them, and each
/// needs an explicit name. Otherwise the captured ALSA would route nowhere.
pub const ALSA_BRIDGE_PLUGINS: &[&str] = &[
  "libasound_module_pcm_pipewire.so",
  "libasound_module_ctl_pipewire.so",
  "libasound_module_pcm_pulse.so",
  "libasound_module_ctl_pulse.so",
  "libasound_module_conf_pulse.so",
];

/// The full list of library identities a finished audio capsule depends on,
/// which the audio diagnostic reads, never writing, to report each as present
/// or missing on a host. This list serves the diagnostic alone and starts no
/// walk.
/// It includes the client entry points and plugins, along with the internal
/// helpers and transitive libraries the closure pulls in behind them. Each
/// entry names a prefix rather than an exact filename, so a moving version
/// suffix still matches without updating this list.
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

/// One userspace stack that a capture requests, named by purpose and not by
/// the library names it implies. Keeping GPU and audio as distinct kinds lets
/// a run pull the libraries it needs. A combined request means the pair of
/// them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
  /// The GPU stack: rendering, compute, video, and DRM libraries, whether the
  /// host runs Mesa or NVIDIA.
  Gpu,
  /// The audio stack, meaning the sound-server client libraries plus the ALSA
  /// bridges and PipeWire support plugins they load themselves.
  Audio,
}

impl Kind {
  /// The seed starting points for this stack, meaning the exact names and
  /// globs its walk begins from. GPU gathers the vendor-neutral surface plus
  /// the Mesa and NVIDIA pieces the walk can't reach by reference. Audio
  /// gathers the client libraries plus their bridges and support plugins. This
  /// method holds the single place that turns a stack into where its walk
  /// starts.
  pub fn seeds(self) -> Vec<Seed> {
    let mut out: Vec<Seed> = Vec::new();
    match self {
      Kind::Gpu => {
        out.extend(GPU_VENDOR_NEUTRAL.iter().copied().map(Seed::Exact));
        out.extend(VULKAN_ICDS_MESA.iter().copied().map(Seed::Exact));
        out.extend(GBM_BACKENDS.iter().copied().map(Seed::Exact));
        out.extend(GPU_NVIDIA_GLOBS.iter().copied().map(Seed::Glob));
        out.extend(GPU_NVIDIA_PUBLIC.iter().copied().map(Seed::Exact));
      }
      Kind::Audio => {
        out.extend(AUDIO_CLIENT_LIBS.iter().copied().map(Seed::Exact));
        out.extend(SPA_SUPPORT_PLUGINS.iter().copied().map(Seed::Exact));
        out.extend(ALSA_BRIDGE_PLUGINS.iter().copied().map(Seed::Exact));
      }
    }
    out
  }

  /// Merges two or more stacks' seed lists into one, each seed named at most
  /// once, keeping first-seen order. Lets a multi-stack run cover every closure
  /// with one walk and skip repeated work where the stacks overlap.
  pub fn union(kinds: &[Kind]) -> Vec<Seed> {
    use std::collections::HashSet;
    let mut seen: HashSet<Seed> = HashSet::new();
    let mut out: Vec<Seed> = Vec::new();
    for kind in kinds {
      for seed in kind.seeds() {
        if seen.insert(seed) {
          out.push(seed);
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

/// The stacks a run captures, as an ordered, deduplicated, never-empty set.
/// Requests arrive as a loose, possibly-repeated list, and this value holds
/// each one reduced to a form the rest of the run can trust. When a request
/// names no stack, the value means every stack by construction, so nothing
/// downstream has to check whether any stack appeared. The fixed
/// GPU-before-audio order fixes both the merged seed order and the spelling of
/// the combined label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KindSet(Vec<Kind>);

impl KindSet {
  /// Every stack, which an unspecified request or an explicit `all` means.
  pub fn all() -> KindSet {
    KindSet(vec![Kind::Gpu, Kind::Audio])
  }

  /// Reduces a loose list to the definite set, with each stack at most once and
  /// in the fixed order. An empty list means every stack, so an empty set stays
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

  /// Whether the request asked for this stack, checked before running a
  /// stack's own finishing step.
  pub fn wants(&self, kind: Kind) -> bool {
    self.0.contains(&kind)
  }

  /// The merged seed list for everything this set covers: the exact names and
  /// globs every per-architecture walk starts from, each named at most once even
  /// where the stacks overlap.
  pub fn seeds(&self) -> Vec<Seed> {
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
    assert!(seeds.contains(&Seed::Exact("libpulse.so.0")), "audio_all missing libpulse.so.0");
    assert!(seeds.contains(&Seed::Exact("libasound.so.2")), "audio_all missing libasound.so.2");
    assert!(seeds.contains(&Seed::Exact("libpipewire-0.3.so.0")), "audio_all missing libpipewire-0.3.so.0");
  }

  #[test]
  fn audio_all_contains_alsa_bridge_plugins() {
    let seeds = Kind::Audio.seeds();
    assert!(
      seeds.contains(&Seed::Exact("libasound_module_pcm_pipewire.so")),
      "audio_all missing the PipeWire ALSA bridge plugin"
    );
    assert!(
      seeds.contains(&Seed::Exact("libasound_module_pcm_pulse.so")),
      "audio_all missing the PulseAudio ALSA bridge plugin"
    );
  }

  #[test]
  fn audio_all_contains_spa_support_plugins() {
    let seeds = Kind::Audio.seeds();
    assert!(
      seeds.contains(&Seed::Exact("libspa-support.so")),
      "audio_all missing libspa-support.so — libpipewire fails pw_init without it"
    );
  }

  #[test]
  fn gpu_seeds_contain_gbm_backends() {
    let seeds = Kind::Gpu.seeds();
    assert!(seeds.contains(&Seed::Exact("dri_gbm.so")), "gpu seeds missing dri_gbm.so — EGL-on-GBM fails without it");
    assert!(seeds.contains(&Seed::Exact("nvidia-drm_gbm.so")), "gpu seeds missing the NVIDIA GBM backend");
  }

  #[test]
  fn gpu_seeds_include_the_nvidia_family_glob() {
    let seeds = Kind::Gpu.seeds();
    assert!(seeds.contains(&Seed::Glob("*libnvidia*")), "gpu seeds missing the libnvidia family glob");
  }

  #[test]
  fn every_glob_seed_parses() {
    for seed in KindSet::all().seeds() {
      if let Seed::Glob(pattern) = seed {
        assert!(glob::Pattern::new(pattern).is_ok(), "glob seed `{pattern}` does not parse");
      }
    }
  }

  #[test]
  fn kinds_union_is_dedup_preserving() {
    let union = Kind::union(&[Kind::Gpu, Kind::Audio]);
    let mut seen: std::collections::HashSet<Seed> = std::collections::HashSet::new();
    for seed in &union {
      assert!(seen.insert(*seed), "kinds_union returned duplicate seed: {:?}", seed);
    }
  }

  #[test]
  fn kinds_union_covers_both_kinds() {
    let union = Kind::union(&[Kind::Gpu, Kind::Audio]);
    assert!(union.contains(&Seed::Exact("libGL.so.1")), "kinds_union missing GPU seed");
    assert!(union.contains(&Seed::Exact("libpulse.so.0")), "kinds_union missing audio seed");
  }

  #[test]
  fn kindset_empty_means_everything() {
    // Emptiness stays unrepresentable, since naming nothing means every stack.
    assert_eq!(KindSet::of(&[]), KindSet::all());
    assert!(KindSet::of(&[]).wants(Kind::Gpu));
    assert!(KindSet::of(&[]).wants(Kind::Audio));
  }

  #[test]
  fn kindset_order_and_dedup_are_fixed() {
    // The GPU-before-audio order holds no matter how a request spells it,
    // and a repeated choice collapses. Both the seed list and the label
    // depend on it.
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
