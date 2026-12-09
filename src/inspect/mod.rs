//! Host diagnostics that read the host without writes. They report what a
//! capture would find, without taking anything.
//!
//! Before committing to a real capture, a user wants to know what flatcapsule
//! would find on this host.
//!
//! Which graphics cards exist, which kernel driver claims each, and whether the
//! matching userspace libraries exist for the architectures in play all matter.
//! For sound, the same questions apply to the server that runs and its client
//! libraries. This inspection looks at the host the same way a capture would,
//! yet takes nothing. It creates no symlinks and writes no config. It loads or
//! runs no captured code. It reports the result and discards it.
//!
//! Probe and report stay apart. The device module reads the cards the host
//! presents and the userspace each belongs to, while the graphics and audio
//! report modules handle display shaping alone. Graphics and audio stay apart
//! as well. The per-architecture availability check, the one probe both reports
//! need, lives away from both. Rendering belongs to none of them: a report
//! reduces to a generic value tree, and the internal tier's dual-form renderer
//! presents it.
//!
//! Reachable through the `analyze gpu` and `analyze audio` subcommands alone,
//! with nothing in the capture pipeline depending on it.

pub mod audio;
pub mod availability;
pub mod dri;
pub mod gpu;

pub use audio::AnalyzeAudio;
pub use dri::DriCard;
pub use gpu::AnalyzeCard;
