//! Captures the host's GPU and audio userspace for a sandboxed application.
//!
//! A sandbox normally bundles one fixed copy of every library it needs, but
//! two stacks can't be frozen that way: the GPU drivers must match the host
//! kernel's graphics hardware, and the audio clients must match whichever
//! sound server the host session runs. Bundling stale copies leaves the app
//! unaccelerated or silent; the matching versions exist only on the host.
//!
//! This crate reads the host and the bundled rootfs, compares each library on
//! both sides for compatibility, and writes a per-architecture tree of
//! symlinks pointing at the host plus a manifest describing what to bind and
//! where. It never modifies the host or rootfs, loads captured code, or
//! performs the binds — that last step is a separate consumer that reads the
//! manifest.
//!
//! The modules below are the public surface the CLI drives: the run context,
//! per-architecture facts, the dependency walk, the host-vs-rootfs decision,
//! the capture and its alias preservation, the GPU and audio post-walks, the
//! structured step outputs, the manifest schema, the diagnostics-only
//! inspection mode, and the domain-agnostic file helpers.

pub mod alias;
pub mod arch;
pub mod audio;
pub mod capture;
pub mod cli;
pub mod compare;
pub mod decide;
pub mod env;
pub mod gpu;
pub mod icd;
pub mod inspect;
pub mod internal;
pub mod ldcache;
pub mod manifest;
pub mod outcome;
pub mod policy;
pub mod resolver;
pub mod seeds;
pub mod shared_object;
pub mod tree;
pub mod walk;
