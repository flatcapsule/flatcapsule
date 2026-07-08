//! Captures the host's GPU and audio userspace for a sandboxed application, and
//! reports what a host has to offer.
//!
//! A sandbox normally bundles one fixed copy of every library it needs, but the
//! GPU and audio stacks can't be frozen that way: the drivers must match the host
//! kernel's graphics hardware, the sound client must talk to whatever daemon owns
//! the live session, and the matching versions exist only on the host.
//!
//! This crate reads the host's graphics devices, names the userspace driver
//! world each one belongs to, detects which sound server the session runs, and
//! checks per architecture which of those libraries the host carries. It also
//! captures: from a set of entry-point libraries it discovers everything the
//! host's graphics stack reaches, compares each library on both sides for
//! compatibility — except the C library and its kin, which are taken or kept as
//! one unit — and writes a per-architecture tree of symlinks pointing back at
//! the host's real files wherever the host's copy is the one to use. Once every
//! architecture is through it reissues the host's Vulkan driver manifests for the
//! drivers it took, so the sandbox's own library search resolves them to the
//! captured copies, moves the captured audio plugins into the subdirectories
//! their loaders search, and writes a manifest describing what to bind and where.
//! It never modifies the host or the
//! bundled rootfs, never loads the code it reads, writes nowhere but the output
//! directory it was given, and never performs the binds — that last step is a
//! separate consumer that reads the manifest.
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
