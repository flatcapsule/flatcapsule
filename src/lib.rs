//! Captures the host's GPU and audio userspace for a sandboxed application.
//!
//! A sandbox bundles one fixed copy of every library it needs by default, but
//! two stacks defy that freezing. The GPU drivers must match the host
//! kernel's graphics hardware. The audio clients must match whichever sound
//! server the host session runs. Bundling stale copies leaves the app
//! unaccelerated or silent because the matching versions live on the host
//! alone.
//!
//! This crate reads the host and the bundled rootfs and compares each library
//! on both sides for compatibility. It then writes a per-architecture tree of
//! symlinks pointing at the host plus a manifest describing what to bind and
//! where. It modifies nothing on the host or rootfs and loads no captured
//! code. The binds themselves belong to a separate consumer that reads the
//! manifest.
//!
//! The modules below form the public surface the CLI drives: the run context,
//! per-architecture facts, the dependency walk, the host-vs-rootfs decision,
//! the capture and its alias preservation, the GPU and audio post-walks, the
//! structured step outputs, the manifest schema, the inspection mode that
//! stops at diagnostics, and the domain-agnostic file helpers.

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
