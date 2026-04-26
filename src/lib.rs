//! Inspects the host's graphics side and reports what it finds.
//!
//! A sandbox normally bundles one fixed copy of every library it needs, but the
//! GPU stack can't be frozen that way: the drivers must match the host kernel's
//! graphics hardware, and the matching versions exist only on the host. Before
//! anything can be done about that, someone has to be able to ask what a host
//! actually presents.
//!
//! This crate reads the host's graphics devices, names the userspace driver
//! world each one belongs to, and checks per architecture which of that world's
//! libraries the host carries. It only reads: it never modifies the host, and
//! never loads the code it inspects.
//!
//! The modules below are the public surface the CLI drives: the command-line
//! grammar and dispatch, the per-architecture facts, the card probe, the
//! availability check and the record the report is shaped into, the filesystem
//! view a library is looked for through, the ELF reader that tells one
//! architecture's libraries from another's, and the domain-agnostic output
//! mechanics.

pub mod arch;
pub mod avail;
pub mod cli;
pub mod dri;
pub mod internal;
pub mod shared_object;
pub mod tree;
