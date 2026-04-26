//! Generic, domain-agnostic mechanics the domain stages reach down to.
//!
//! Most of this tool is specific to graphics cards, but a couple of small jobs
//! aren't: turning a built result tree into flat grep-friendly text, and
//! rendering a report in flat or structured form as the caller asked. Both are
//! pure mechanics a program knowing nothing about GPUs could use unchanged.
//!
//! Gathering them here keeps them generic: the domain stages call down for a
//! capability, and the meaning of any value tree stays with the caller. The
//! inspection report uses the flat-text encoder and the dual-form renderer once
//! it has reduced to a generic value tree.

pub mod report;
pub mod shout;
