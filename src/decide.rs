//! Reduces the comparators' measurements to one decision per library pair: keep
//! the bundled copy, or take the host's.
//!
//! A library present on both host and rootfs forces a single copy into the
//! sandbox, and that choice matters. An older or differently-built host copy leaves
//! the application's other libraries (linked against the bundled ABI) unable to
//! find their symbols. A bundled GPU or audio library that no longer matches the
//! host's kernel-paired userspace leaves the feature broken. Each comparator
//! measures how the two copies diverge. This turns those measurements into one
//! answer. It knows nothing of the glibc family or the range of architectures. It
//! never learns how the capture acts on a decision. It compares one pair and names
//! a winner.

use std::path::Path;

use anyhow::Result;

use crate::compare::Comparator;
use crate::policy::VersionFilter;

/// For each library, the capture takes the host's copy into the sandbox or keeps
/// the rootfs's. This stays binary because every shade of comparator evidence
/// collapses to that one choice and the capture handles a library in one of two
/// ways. The capture reads this decision per library: it gates the creation of a
/// host-pointing symlink, and the answer for the C library drives the whole glibc
/// family and the loader override.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
  /// Keep the bundled copy. The capture takes nothing here. It creates no symlink,
  /// and in the sandbox the loader finds the library on the rootfs's own search
  /// path, as the application expects. This stays the safe default when the host
  /// shows no advantage worth the ABI risk.
  KeepRootfs,

  /// Take the host's copy, because the evidence found it at least as capable as
  /// the bundled one, with a newer version, a superset of symbols, or otherwise
  /// more compatible behaviour. The capture creates a symlink pointing at the
  /// host's real file. An exact tie resolves here too: a run reaches this point
  /// because the caller asked for the host, so a tie resolves in the host's
  /// favour.
  UseHost,
}

impl Verdict {
  /// Decides one bundled-vs-host pair by consulting the comparators strongest
  /// first. Published version namespaces come first, then exported symbols when
  /// those prove inconclusive, then the filename's version suffix as a last
  /// resort. The first comparator with a preference wins and the weaker ones go
  /// unconsulted, so a coarse measure never overrides a finer one. Each reports a
  /// signed leaning (toward bundled or toward host), and complete indifference all
  /// the way down resolves to the host, since the sole reason to compare comes
  /// from a host request. The per-library version policy arrives as an argument so
  /// internal churn the two disagree on never counts as a difference. A
  /// read failure surfaces as an error rather than a tie, since guessing past a
  /// missing or malformed object could send the wrong copy in. The capture remains
  /// the sole caller, once per library found on both sides.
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
