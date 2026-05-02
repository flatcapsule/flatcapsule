//! The parts list the audio diagnostic checks a host against.
//!
//! Asking whether a host could supply an audio stack means having something
//! definite to ask about: the libraries a finished audio capsule depends on,
//! named once and in one place. Several of those names carry a release suffix
//! that shifts between distributions, so entries are the stable part of a name
//! rather than an exact filename, and a host is checked by prefix.

/// The full list of library identities a finished audio capsule depends on,
/// read only by the read-only audio diagnostic to report each as present or
/// missing on a host. It covers the client entry points and the plugins they
/// load, plus the internal helpers and transitive libraries sitting behind them.
/// Entries are name prefixes, not exact filenames, so a moving version suffix
/// still matches without updating this list.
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
  // ───── Tier 5: transitive deps behind the entry points ─────
  "libsndfile.so",
  "libasyncns.so",
  "libdbus-1.so",
  "libsystemd.so",
];
