//! GPU capture for one architecture at a time.
//!
//! The host's GPU driver userspace pairs to the running kernel and the
//! installed card. A bundle cannot hold it and the libraries must come from
//! the host. That holds for the libraries where the host's copy suits the
//! machine and for one architecture at a time. A 64- and a 32-bit program need
//! different files. The work lives in `Pipeline` and this module exposes it so
//! the resolver can build one pipeline per architecture and read back its
//! result. The comparison of two libraries and the binding of the result at
//! launch live elsewhere.

pub use gbm::Relocation;
pub use pipeline::Pipeline;

mod gbm;
mod pipeline;
