//! The audio post-walk arranges the captured audio stack so a sandboxed
//! application can make sound.
//!
//! Capturing the audio client libraries decides which libraries go into the
//! sandbox, but an application holding them still can't make sound until they sit
//! where their loaders search, until clients that speak ALSA alone get steered at
//! whichever sound server the host runs, and until the host's audio data and
//! firmware stay reachable inside the sandbox. This stage does that arrangement,
//! after every architecture gets captured. It provides the audio counterpart to
//! the Vulkan ICD rewrite.
//!
//! The arranging stays exposed for the resolver to run once at the end of a
//! capture. The resolver relocates the plugins and writes the redirect. It also
//! mirrors the data trees. Detecting which sound server owns the host session
//! stays private to this module. Callers get that answer as part of what the
//! arrangement reports.

pub mod pipeline;
mod server;

/// The handle the resolver uses to finish the audio side of a capture. It takes
/// the per-architecture descriptions and the set of taken libraries and arranges
/// what the host's sound server needs. It reports what it placed and which
/// server it found.
pub use pipeline::Pipeline;
