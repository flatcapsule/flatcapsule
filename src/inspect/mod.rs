//! Read-only host diagnostics: what a capture would find, without taking
//! anything.
//!
//! Before committing to a real capture, a user wants to know what flatcapsule
//! would find on this host: which graphics cards are present, which kernel driver
//! claims each, and whether the matching userspace libraries exist for the
//! architectures in play — and for sound, which server runs and whether its
//! client libraries exist. This looks at the host exactly as a capture would but
//! takes nothing: no symlinks, no config, no captured code loaded or run. The
//! result is reported and discarded.
//!
//! Probe and report are kept apart: the device module reads the cards the host
//! presents and the userspace each belongs to, while the graphics and audio
//! report modules only shape findings for display. Graphics and audio are kept
//! apart in turn, and the per-architecture availability check — the one probe both
//! reports need — lives apart from both. Rendering belongs to none of them: a
//! report reduces to a generic value tree and is presented by the internal tier's
//! dual-form renderer.
//!
//! Reachable only through the `analyze gpu` and `analyze audio` subcommands;
//! nothing in the capture pipeline depends on it.

pub mod audio;
pub mod availability;
pub mod dri;
pub mod gpu;

pub use audio::AnalyzeAudio;
pub use dri::DriCard;
pub use gpu::AnalyzeCard;
