//! Measures how two copies of a library — host and rootfs — diverge.
//!
//! Only one copy can go into the sandbox, and the choice is delicate: the host
//! copy may be newer and the only one matching the kernel, yet the application's
//! other libraries were linked against the rootfs ABI and must still find every
//! symbol. Picking wrong crashes the program before its own code runs.
//!
//! A comparator looks at a pair from three progressively coarser angles — the
//! versioned ABI a library publishes, the symbols it exports, and the version
//! digits in its filename — each reducing its finding to one signed signal:
//! toward the rootfs, toward the host, or indifferent. The decision step
//! consults them in that order and stops at the first with a preference.
//!
//! It measures divergence and nothing more: it doesn't know which architecture
//! is in scope, why the capture was requested, or what the consumer does with
//! the result. The knowledge that governs the measurement — which libraries form
//! one family, which version names count — is policy and lives in its own
//! module.

use std::collections::BTreeSet;
use std::path::Path;

use anyhow::{Context, Result};

use crate::policy::VersionFilter;
use crate::shared_object::SharedObject;

/// The three angles a pair of library copies is compared from, strongest first.
/// Each measures how the rootfs and host copies diverge, reduced to one signed
/// signal the decision step reads: positive favours keeping the rootfs copy,
/// negative favours the host's, zero means no preference (defer to the next).
/// The version and symbol angles share one "how do two sets of names differ"
/// routine; only the filename angle, which reads nothing from inside the object,
/// stands apart.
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
  /// Compares purely by the version numbers in the filenames. Reads nothing from
  /// inside the library and is least authoritative — filenames can lie — so it's
  /// the last resort, used only after both stronger angles abstain.
  Filename,
}

impl Comparator {
  /// The angles in the order the decision step consults them, strongest first,
  /// so a coarse measure never overrides a finer one that already had a
  /// preference.
  pub const CHAIN: [Comparator; 3] = [Comparator::Versions, Comparator::Symbols, Comparator::Filename];

  /// Compares the rootfs copy against the host copy from this angle, as a signed
  /// signal: positive favours the rootfs copy, negative the host's, zero is
  /// indifference (defer to the next angle). The per-library version policy is
  /// passed because only Versions needs it — it governs which published version
  /// names count — and the others ignore it. A read failure is surfaced rather
  /// than guessed past, since guessing past a missing or malformed object could
  /// send the wrong copy in.
  pub fn compare(&self, path_file_rootfs: &Path, path_file_host: &Path, filter: &VersionFilter) -> Result<i32> {
    match self {
      Comparator::Versions => {
        let names_rootfs = Self::version_set(path_file_rootfs, filter)
          .with_context(|| format!("reading version defs from {}", path_file_rootfs.display()))?;
        let names_host = Self::version_set(path_file_host, filter)
          .with_context(|| format!("reading version defs from {}", path_file_host.display()))?;
        Ok(Self::signed_difference(&names_rootfs, &names_host))
      }
      Comparator::Symbols => {
        let names_rootfs = Self::symbol_set(path_file_rootfs)?;
        let names_host = Self::symbol_set(path_file_host)?;
        Ok(Self::signed_difference(&names_rootfs, &names_host))
      }
      Comparator::Filename => Self::filename_compare(path_file_rootfs, path_file_host),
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

  /// The version namespace a library publishes, keeping only the names the policy
  /// admits. The names come from the ELF reader, which lifts the
  /// version-definition table once; this strips the internal churn the policy
  /// excludes, so host and rootfs namespaces are compared on equal terms.
  fn version_set(path_file: &Path, filter: &VersionFilter) -> Result<BTreeSet<String>> {
    let parsed = SharedObject::parse(path_file)?;
    Ok(
      parsed
        .version_defs
        .into_iter()
        .filter(|name| filter.accepts(name))
        .collect(),
    )
  }

  /// The exported entry points of a library, each keyed by name plus its bound
  /// version so two versions of the same symbol aren't conflated. The C library's
  /// private internal namespace (GLIBC_PRIVATE) is suppressed for the same reason
  /// it's excluded from the version comparison: it's private bookkeeping, not a
  /// promise to callers. This is what the Symbols angle compares against the other
  /// copy.
  fn symbol_set(path_file: &Path) -> Result<BTreeSet<String>> {
    let parsed = SharedObject::parse(path_file)?;
    let mut out: BTreeSet<String> = BTreeSet::new();
    for sym in &parsed.symbols {
      if let Some(v) = &sym.version {
        if v == "GLIBC_PRIVATE" {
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

  /// Compares the rootfs and host copies by the version numbers in their
  /// filenames, component by component, treating a copy with more components (all
  /// else equal) as later. If either filename has no usable version, reports
  /// indifference and lets the decision step apply its host-by-default rule.
  fn filename_compare(path_file_rootfs: &Path, path_file_host: &Path) -> Result<i32> {
    let v_rootfs = Self::filename_version(path_file_rootfs);
    let v_host = Self::filename_version(path_file_host);
    match (v_rootfs, v_host) {
      (Some(a), Some(b)) => {
        for (xa, xb) in a.iter().zip(b.iter()) {
          if xa != xb {
            return Ok(if xa > xb { 1 } else { -1 });
          }
        }
        Ok(a.len().cmp(&b.len()) as i32)
      }
      _ => Ok(0),
    }
  }

  /// The version a filename advertises: the run of digits after the `.so.`
  /// suffix, split into ordered numeric components for place-by-place comparison.
  /// A filename with no usable version digits yields None, the signal for no
  /// evidence either way.
  fn filename_version(path_file: &Path) -> Option<Vec<u32>> {
    let name = path_file.file_name()?.to_str()?;
    let after_so = name
      .rfind(".so.")
      .map(|i| &name[i + 4..])
      .or_else(|| name.strip_suffix(".so"))?;
    let parts: Vec<u32> = after_so.split('.').filter_map(|s| s.parse().ok()).collect();
    if parts.is_empty() { None } else { Some(parts) }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn filename_version_parse() {
    assert_eq!(Comparator::filename_version(Path::new("libfoo.so.0.22.0")), Some(vec![0, 22, 0]));
    assert_eq!(Comparator::filename_version(Path::new("libwayland-client.so.0.22.0")), Some(vec![0, 22, 0]));
    assert_eq!(Comparator::filename_version(Path::new("libfoo.so")), None);
  }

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
