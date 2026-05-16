//! Measures how two copies of a library — host and rootfs — diverge.
//!
//! Only one copy can go into the sandbox, and the choice is delicate: the host
//! copy may be newer and the only one matching the kernel, yet the application's
//! other libraries were linked against the rootfs ABI and must still find every
//! symbol. Picking wrong crashes the program before its own code runs.
//!
//! A comparator looks at a pair from two progressively coarser angles — the
//! versioned ABI a library publishes and the symbols it exports — each reducing
//! its finding to one signed signal: toward the rootfs, toward the host, or
//! indifferent. The decision step consults them in that order and stops at the
//! first with a preference.
//!
//! It measures divergence and nothing more: it doesn't know which architecture
//! is in scope, why the capture was requested, or what the consumer does with
//! the result. The one piece of governing knowledge it carries is which
//! published version names count: a namespace a library marks private is
//! internal bookkeeping rather than a promise to callers, and is left out of
//! both readings.

use std::collections::BTreeSet;
use std::path::Path;

use anyhow::{Context, Result};

use crate::shared_object::SharedObject;

/// The two angles a pair of library copies is compared from, strongest first.
/// Each measures how the rootfs and host copies diverge, reduced to one signed
/// signal the decision step reads: positive favours keeping the rootfs copy,
/// negative favours the host's, zero means no preference (defer to the next).
/// Both share one "how do two sets of names differ" routine; they part only over
/// which names they read out of the object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Comparator {
  /// Compares by the versioned ABI each copy publishes — the version names a
  /// library declares are exactly the promises its callers were linked against,
  /// so the copy offering every promise the other does and more is safer. The
  /// most faithful measure, consulted first; when each side has names the other
  /// lacks, the evidence is contradictory and it abstains.
  Versions,
  /// Compares by the symbols each copy exports: a copy exporting a strict
  /// superset of the other's entry points can satisfy every caller the other
  /// could and some it couldn't. Coarser than the versioned ABI — it counts
  /// symbols without regard to grouping — so it speaks only after Versions
  /// abstains.
  Symbols,
}

impl Comparator {
  /// The angles in the order the decision step consults them, strongest first,
  /// so a coarse measure never overrides a finer one that already had a
  /// preference.
  pub const CHAIN: [Comparator; 2] = [Comparator::Versions, Comparator::Symbols];

  /// Compares the rootfs copy against the host copy from this angle, as a signed
  /// signal: positive favours the rootfs copy, negative the host's, zero is
  /// indifference (defer to the next angle). A read failure is surfaced rather
  /// than guessed past, since guessing past a missing or malformed object could
  /// send the wrong copy in.
  pub fn compare(&self, path_file_rootfs: &Path, path_file_host: &Path) -> Result<i32> {
    match self {
      Comparator::Versions => {
        let names_rootfs = Self::version_set(path_file_rootfs)
          .with_context(|| format!("reading version defs from {}", path_file_rootfs.display()))?;
        let names_host = Self::version_set(path_file_host)
          .with_context(|| format!("reading version defs from {}", path_file_host.display()))?;
        Ok(Self::signed_difference(&names_rootfs, &names_host))
      }
      Comparator::Symbols => {
        let names_rootfs = Self::symbol_set(path_file_rootfs)?;
        let names_host = Self::symbol_set(path_file_host)?;
        Ok(Self::signed_difference(&names_rootfs, &names_host))
      }
    }
  }

  /// The signed reading shared by the Versions and Symbols angles: a name set
  /// that is a strict superset of the other favours its owner; anything else
  /// (equal, or each holding names the other lacks) is indifference. Kept here so
  /// the two set-based angles stay one routine rather than two that could drift.
  fn signed_difference(rootfs: &BTreeSet<String>, host: &BTreeSet<String>) -> i32 {
    let only_in_rootfs = rootfs.difference(host).count();
    let only_in_host = host.difference(rootfs).count();
    if only_in_rootfs > 0 && only_in_host == 0 {
      1
    } else if only_in_host > 0 && only_in_rootfs == 0 {
      -1
    } else {
      0
    }
  }

  /// Whether a published version name is a library's private internal namespace
  /// rather than a promise to callers. Such a namespace — `GLIBC_PRIVATE` is the
  /// one every C library carries — grows between releases with no change to the
  /// public interface, so counting it would make almost any host copy look
  /// spuriously newer. The name's `_PRIVATE` ending is the whole test, applied
  /// the same way for every library.
  fn is_private_version(name: &str) -> bool {
    name.ends_with("_PRIVATE")
  }

  /// The version namespace a library publishes, less the private one. The names
  /// come from the ELF reader, which lifts the version-definition table once;
  /// dropping the internal churn leaves host and rootfs namespaces compared on
  /// equal terms.
  fn version_set(path_file: &Path) -> Result<BTreeSet<String>> {
    let parsed = SharedObject::parse(path_file)?;
    Ok(
      parsed
        .version_defs
        .into_iter()
        .filter(|name| !Self::is_private_version(name))
        .collect(),
    )
  }

  /// The exported entry points of a library, each keyed by name plus its bound
  /// version so two versions of the same symbol aren't conflated. Symbols bound
  /// to a private version namespace are suppressed for the same reason those
  /// names are excluded from the version comparison: they're private bookkeeping,
  /// not a promise to callers. This is what the Symbols angle compares against
  /// the other copy.
  fn symbol_set(path_file: &Path) -> Result<BTreeSet<String>> {
    let parsed = SharedObject::parse(path_file)?;
    let mut out: BTreeSet<String> = BTreeSet::new();
    for sym in &parsed.symbols {
      if let Some(v) = &sym.version {
        if Self::is_private_version(v) {
          continue;
        }
      }
      let key = match &sym.version {
        Some(v) => format!("{}@{}", sym.name, v),
        None => sym.name.clone(),
      };
      out.insert(key);
    }
    Ok(out)
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn signed_difference_favours_strict_superset() {
    let superset: BTreeSet<String> = ["a", "b", "c"].iter().map(|s| s.to_string()).collect();
    let subset: BTreeSet<String> = ["a", "b"].iter().map(|s| s.to_string()).collect();
    assert_eq!(Comparator::signed_difference(&superset, &subset), 1); // rootfs richer → keep rootfs
    assert_eq!(Comparator::signed_difference(&subset, &superset), -1); // host richer → use host
    assert_eq!(Comparator::signed_difference(&superset, &superset), 0); // equal → abstain
    let disjoint_a: BTreeSet<String> = ["a", "x"].iter().map(|s| s.to_string()).collect();
    let disjoint_b: BTreeSet<String> = ["a", "y"].iter().map(|s| s.to_string()).collect();
    assert_eq!(Comparator::signed_difference(&disjoint_a, &disjoint_b), 0); // each has exclusives → abstain
  }
}
