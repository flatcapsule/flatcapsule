//! GPU capture for one architecture at a time.
//!
//! The host's GPU driver userspace is paired to the running kernel and the
//! installed card, so it can't be bundled and must come from the host — but only
//! for the libraries where the host's copy is the right one, and one
//! architecture at a time, since a 64- and a 32-bit program need different
//! files. The work lives in `Pipeline`; this module only exposes it so the
//! resolver can build one pipeline per architecture and read back its result.
//! How two libraries are compared, and how the result is bound at launch, live
//! elsewhere.

pub use gbm::Relocation;
pub use pipeline::Pipeline;

mod gbm;
mod pipeline;
