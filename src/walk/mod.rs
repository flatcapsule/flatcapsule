//! Dependency discovery. The walk finds the full set of host libraries a driver
//! or sound stack pulls in. A program declares its direct dependencies, and
//! each of those declares more, so a stack's real reach forms a closure to
//! discover. Starting from a stack's entry-point libraries, the walk expands
//! across the host's dependency graph until it finds every reachable library.
//!
//! The walk draws no host-vs-bundled conclusions. It reports which libraries it
//! can reach and what host file each resolves to, leaving every keep-or-replace
//! decision to classification downstream. That separates "what the host can
//! reach" from deciding which reachable library wins.
//!
//! The public surface holds the walk for one architecture and the found-library
//! record it emits in dependency order. The per-architecture GPU pipeline runs
//! the walk, and classification consumes its records.

mod entry;
pub mod walker;

pub use entry::Entry;
