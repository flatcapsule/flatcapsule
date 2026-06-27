//! The audio post-walk: arranges the captured audio stack so a sandboxed
//! application can make sound.
//!
//! Capturing the audio client libraries decides which libraries go into the
//! sandbox, but an application holding them still can't make sound until they sit
//! where their loaders search. This does that arrangement, after every
//! architecture is captured — the audio counterpart to the Vulkan ICD rewrite.
//!
//! The arranging is exposed for the resolver to run once at the end of a capture.
//! Detecting which sound server owns the host session lives here beside it, since
//! the two are the same subject, and is read by the diagnostics as well.

pub mod pipeline;
mod server;

/// The handle the resolver uses to finish the audio side of a capture: it takes
/// the per-architecture descriptions and the set of taken libraries, arranges
/// what the host's sound server needs, and reports what it placed.
pub use pipeline::Pipeline;

/// Which sound server owns the host session — the answer the diagnostics report
/// and the audio side of a capture turns on.
pub use server::AudioServer;
