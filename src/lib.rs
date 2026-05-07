//! Inspects the host's graphics and audio sides and reports what it finds.
//!
//! A sandbox normally bundles one fixed copy of every library it needs, but the
//! GPU and audio stacks can't be frozen that way: the drivers must match the host
//! kernel's graphics hardware, the sound client must talk to whatever daemon owns
//! the live session, and the matching versions exist only on the host. Before
//! anything can be done about that, someone has to be able to ask what a host
//! actually presents.
//!
//! This crate reads the host's graphics devices, names the userspace driver
//! world each one belongs to, detects which sound server the session runs, and
//! checks per architecture which of those libraries the host carries. It only
//! reads: it never modifies the host, and never loads the code it inspects.
//!
//! The modules below are the public surface the CLI drives: the command-line
//! grammar and dispatch, the per-architecture facts, the sound server detection,
//! the parts list the audio side is checked against, the read-only inspection
//! itself — card probe, availability check, and the records the reports are shaped
//! into — the filesystem view a library is looked for through, the ELF reader that
//! tells one architecture's libraries from another's, and the domain-agnostic
//! output mechanics.

pub mod arch;
pub mod audio;
pub mod cli;
pub mod inspect;
pub mod internal;
pub mod seeds;
pub mod shared_object;
pub mod tree;
