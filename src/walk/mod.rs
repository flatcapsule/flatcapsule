//! Dependency discovery: find the full set of host libraries a driver or sound
//! stack pulls in. A program names only its direct dependencies, each of those
//! names more, so a stack's real reach is a closure to discover, not a list to
//! read. Starting from a stack's entry-point libraries, the walk expands across
//! the host's dependency graph until every reachable library is found.
//!
//! It draws no host-vs-bundled conclusions — only which libraries are reachable
//! and what host file each resolves to, leaving every keep-or-replace decision
//! to classification downstream. That keeps "what is reachable" separable from
//! "of the reachable, what wins".
//!
//! Two public names: the walk for one architecture, and the found-library record
//! it emits in dependency order. The per-architecture GPU pipeline runs the
//! walk; classification consumes its records.

mod entry;
pub mod walker;

pub use entry::Entry;
