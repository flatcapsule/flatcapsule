//! The audio post-walk: arranges the captured audio stack so a sandboxed
//! application can make sound.
//!
//! Capturing the audio client libraries decides which libraries go into the
//! sandbox, but an application holding them still can't make sound until they sit
//! where their loaders search, until ALSA-only clients are steered at whichever
//! sound server the host runs, and until the host's audio data and firmware are
//! reachable inside the sandbox. This does that arrangement, after every
//! architecture is captured — the audio counterpart to the Vulkan ICD rewrite.
//!
//! The arranging — relocating plugins, writing the redirect, mirroring the data
//! trees — is exposed for the resolver to run once at the end of a capture.
//! Detecting which sound server owns the host session is private to this module;
//! callers get that answer only as part of what the arrangement reports.

pub mod pipeline;
mod server;

/// The handle the resolver uses to finish the audio side of a capture: it takes
/// the per-architecture descriptions and the set of taken libraries, arranges
/// what the host's sound server needs, and reports what it placed and which
/// server it found.
pub use pipeline::Pipeline;
