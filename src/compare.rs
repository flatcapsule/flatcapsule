//! Measures how two copies of a library, host and rootfs, diverge.
//!
//! One copy goes into the sandbox, and the choice stays delicate. The host
//! copy may run newer and hold the sole match for the kernel, yet the
//! application's other libraries link against the rootfs ABI and need every
//! symbol present. A wrong pick crashes the program before its own code runs.
//!
//! A comparator reads a pair from three progressively coarser angles. It reads
//! the versioned ABI a library publishes and the symbols it exports, then the
//! version digits in its filename. Each reduces its finding to one signed
//! signal. A positive value favours the rootfs copy. Negative values favour the
//! host copy. Zero means no preference, so the next angle decides. The decision
//! step consults them in that order and stops at the first with a preference.
//!
//! It measures divergence and nothing more. It knows nothing of the
//! architecture in scope. It stays blind to why the caller requested the
//! capture, and to what the consumer does with the result. The knowledge that
//! governs the measurement (which libraries form one family, which version
//! names count) belongs to policy and lives in its own module.

use std::collections::BTreeSet;
use std::path::Path;

use anyhow::{Context, Result};

use crate::policy::VersionFilter;
use crate::shared_object::SharedObject;

/// The angles for comparing a pair of library copies, strongest first.
/// Each measures how the rootfs and host copies diverge and reduces the
/// finding to one signed signal the decision step reads. A positive value
/// favours keeping the rootfs copy. Negative values favour the host's copy.
/// Zero means no preference, so the next angle decides. The version and
/// symbol angles share one routine for asking how two sets of names differ.
/// The filename angle reads nothing from inside the object, so it stands
/// apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Comparator {
  /// Compares by the versioned ABI each copy publishes. The version names a
  /// library declares carry the promises its callers link against, so a copy
  /// offering every promise the other does and more stays safer. This angle
  /// gives the most faithful measure, so the chain reads it first. When each
  /// side has names the other lacks, the evidence turns contradictory and it
  /// abstains.
  Versions,
  /// Compares by the symbols each copy exports. A copy that exports a strict
  /// superset of the other's entry points covers every caller the other covers
  /// and some it misses. This angle stays coarser than the versioned ABI, since
  /// it counts symbols without regard to grouping. It speaks after Versions
  /// abstains.
  Symbols,
  /// Compares purely by the version numbers in the filenames. It reads nothing
  /// from inside the library and carries the least authority, since filenames can
  /// lie. The chain consults this angle last, after both stronger angles
  /// abstain.
  Filename,
}

impl Comparator {
  /// The angles in the order the decision step consults them, strongest first,
  /// so a coarse measure never overrides a finer one that already had a
  /// preference.
  pub const CHAIN: [Comparator; 3] = [Comparator::Versions, Comparator::Symbols, Comparator::Filename];

  /// Compares the rootfs copy against the host copy from this angle and returns
  /// a signed signal. A positive value favours the rootfs copy. Negative values
  /// favour the host's copy. Zero means indifference, so the next angle
  /// decides. The call passes the per-library version policy because Versions
  /// alone reads it, since it governs which published version names count, and
  /// the other angles ignore it. A read failure surfaces rather than hides,
  /// since guessing past a missing or malformed object could send the wrong
  /// copy in.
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

  /// The signed reading the Versions and Symbols angles share. A name set that
  /// holds a strict superset of the other favours its owner. Anything else
  /// (equal sets, or each holding names the other lacks) means indifference.
  /// This helper keeps the two set-based angles on one routine rather than two
  /// that could drift.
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

  /// The version namespace a library publishes, keeping the names the policy
  /// admits. The names come from the ELF reader, which lifts the
  /// version-definition table once. This function strips the internal churn the
  /// policy excludes, so host and rootfs namespaces meet on equal terms.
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
  /// version, so two versions of the same symbol stay distinct. This function
  /// suppresses the C library's private internal namespace (GLIBC_PRIVATE).
  /// The version comparison excludes that namespace for the same reason. It
  /// holds private bookkeeping and promises nothing to callers. The Symbols
  /// angle compares this set against the other copy.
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

  /// Extracts the version a filename advertises, meaning the run of digits
  /// after the `.so.` suffix, split into ordered numeric components for
  /// place-by-place comparison. A filename with no usable version digits
  /// yields None, which signals no evidence either way.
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
