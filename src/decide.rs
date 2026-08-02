//! Reduces the comparators' measurements to one decision per library pair: keep
//! the bundled copy, or take the host's.
//!
//! When a library exists on both host and rootfs, only one copy can go into the
//! sandbox, and the choice matters: an older or differently-built host copy can
//! leave the application's other libraries (linked against the bundled ABI)
//! unable to find their symbols, while a bundled GPU or audio library that no
//! longer matches the host's kernel-paired userspace leaves the feature broken.
//! Several comparators each measure how the two copies diverge; this turns those
//! measurements into one answer. It knows nothing of the glibc family, multiple
//! architectures, or how a decision is acted on — it compares one pair and names
//! a winner.

use std::path::Path;

use anyhow::Result;

use crate::compare::Comparator;
use crate::policy::VersionFilter;

/// The decision for one library: take the host's copy into the sandbox, or keep
/// the rootfs's. Binary by design — every shade of comparator evidence collapses
/// to this one choice, because the capture can only do one of two things with a
/// library. The capture reads this per library: it gates whether a host-pointing
/// symlink is created, and the answer for the C library in particular is the
/// hinge the whole glibc family and the loader override turn on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
  /// Keep the bundled copy. Nothing is captured: no symlink is created, and in
  /// the sandbox the loader finds the library on the rootfs's own search path,
  /// as the application expects. The safe default when the host shows no
  /// advantage worth the ABI risk.
  KeepRootfs,

  /// Take the host's copy, because the evidence found it at least as capable as
  /// the bundled one — newer, a superset of symbols, or otherwise more
  /// compatible. The capture creates a symlink pointing at the host's real file.
  /// An exact tie also lands here: a run only reaches this point because the host
  /// was asked for, so a tie resolves in the host's favour.
  UseHost,
}

impl Verdict {
  /// Decides one bundled-vs-host pair by consulting the comparators strongest
  /// first: published version namespaces, then exported symbols when those are
  /// inconclusive, then the filename's version suffix as a last resort. The first
  /// comparator with a preference wins and the weaker ones aren't consulted, so a
  /// coarse measure never overrides a finer one. Each reports a signed leaning
  /// (toward bundled or toward host); complete indifference all the way down
  /// resolves to the host, since the only reason to compare is that the host was
  /// asked for. The per-library version policy is passed in so internal churn the
  /// two disagree on isn't mistaken for a real difference. A read failure is
  /// surfaced rather than treated as a tie, since guessing past a missing or
  /// malformed object could send the wrong copy in. The capture is the only
  /// caller, once per library found on both sides.
  pub fn decide(path_file_rootfs: &Path, path_file_host: &Path, filter: &VersionFilter) -> Result<Verdict> {
    for comparator in Comparator::CHAIN {
      let v = comparator.compare(path_file_rootfs, path_file_host, filter)?;
      if v > 0 {
        return Ok(Verdict::KeepRootfs);
      } else if v < 0 {
        return Ok(Verdict::UseHost);
      }
    }
    Ok(Verdict::UseHost)
  }
}
