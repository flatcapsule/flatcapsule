//! The command-line surface, split into two siblings: `parser` defines the
//! shape of an invocation and does only the checking the words alone allow, and
//! `executor` takes the parsed intent and runs the matching pipeline. Both live
//! in the library so the binary and any embedder share one grammar and one
//! dispatch.

pub mod executor;
pub mod parser;
