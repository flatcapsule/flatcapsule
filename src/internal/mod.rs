//! Generic, domain-agnostic mechanics the domain stages reach down to.
//!
//! Most of this tool is specific to graphics cards and sound servers, but a few
//! small jobs aren't: turning a built result tree into flat grep-friendly text,
//! rendering a report in flat or structured form as the caller asked, and
//! reproducing a host directory as a tree of symlinks so its files stay reachable
//! inside the sandbox without being copied. All are pure mechanics a program
//! knowing nothing about GPUs or audio could use unchanged.
//!
//! Gathering them here keeps them generic: the domain stages call down for a
//! capability, and the meaning of any value tree or mirrored directory stays with
//! the caller. The inspection reports use the flat-text encoder and the dual-form
//! renderer once they've reduced to a generic value tree; the audio stages use the
//! link-mirroring primitive for the host's config and firmware trees.

pub mod report;
pub mod shout;
pub mod tree_mirror;
