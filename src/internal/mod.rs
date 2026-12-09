//! Generic, domain-agnostic mechanics the domain stages reach down to.
//!
//! Most of this tool deals with graphics cards and sound servers, but a handful
//! of small jobs sit outside those domains. One job turns a built result tree
//! into flat grep-friendly text. Another renders a report in flat or structured
//! form as the caller asked. A third reproduces a host directory as a tree of
//! symlinks so its files stay reachable inside the sandbox without a copy. They
//! all remain pure mechanics that a program knowing nothing about GPUs or audio
//! could use unchanged.
//!
//! Gathering them here keeps them generic: the domain stages call down for a
//! capability, and the meaning of any value tree or mirrored directory stays with
//! the caller. The inspection reports use the flat-text encoder and the dual-form
//! renderer once they have reduced to a generic value tree. The audio stages use
//! the link-mirroring primitive for the host's config and firmware trees.

pub mod report;
pub mod shout;
pub mod tree_mirror;
