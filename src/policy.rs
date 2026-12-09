//! Policy that governs the host-vs-rootfs comparison but stays outside the
//! measuring itself.
//!
//! The C library and its kin need judgment as a group, since they cooperate
//! through private versioned symbols that change every release. And a library's
//! published version namespace includes internal churn that signals no real ABI
//! change. This module holds that governing knowledge. It records the membership
//! of the indivisible C-library family, the extra helpers that must join it when
//! taken, and the per-library policy that decides which version names count.
//!
//! The comparators and the capture both consult it, so it lives apart from both.
//! Policy alone, it performs no comparison and reads no file. It also knows
//! nothing of architectures or how a decision plays out.

/// The libraries one C library release provides as a matched set. The members
/// share versioning and build together, and they talk to each other through
/// private symbols with no stable cross-release meaning, so taking one from the
/// host while leaving a sibling in the rootfs would pair mismatched internals and
/// crash the process. The capture consults this to recognise that no member
/// deserves judgment alone.
const GLIBC_FAMILY: &[&str] = &[
  "libBrokenLocale.so.1",
  "libanl.so.1",
  "libc.so.6",
  "libcidn.so.1",
  "libdl.so.2",
  "libm.so.6",
  "libmemusage.so",
  "libmvec.so.1",
  "libnsl.so.1",
  "libpcprofile.so",
  "libpthread.so.0",
  "libresolv.so.2",
  "librt.so.1",
  "libthread_db.so.1",
  "libutil.so.1",
];

/// Helper libraries the C library loads itself at runtime, such as name-service
/// plugins, rather than declaring them as ordinary dependencies, so the walk
/// never sees them. Each helper pairs to the same C library release. The capture
/// must take these as well whenever it takes the host C library, or a runtime
/// lookup would resolve to a stale rootfs copy. The capture consults this list to
/// gather them too.
const GLIBC_RELATIVES: &[&str] = &[
  "libidn2.so.0",
  "libnss_compat.so.2",
  "libnss_db.so.2",
  "libnss_dns.so.2",
  "libnss_files.so.2",
  "libnss_mdns4_minimal.so.2",
  "libnss_mdns_minimal.so.2",
  "libnss_systemd.so.2",
  "libnss_resolve.so.2",
];

/// Policy for an ordinary library, where every published version name counts as
/// real ABI. The fallback when a library has no version-namespace quirks to
/// suppress.
pub const DEFAULT_FILTER: VersionFilter = VersionFilter { rules: &["*"] };

/// Policy for the C library, whose published version names include a private
/// internal namespace that grows between releases without changing the public
/// ABI. Counting that churn would make almost every host copy look spuriously
/// newer, so the filter excludes it. The public versioned ABI names count.
pub const GLIBC_FILTER: VersionFilter = VersionFilter {
  rules: &["!GLIBC_PRIVATE", "GLIBC_*", "!GCC_*", "!*"],
};

/// Policy for the password-hashing library, which some distributions split out
/// of the C library. It publishes its own modern version namespace while still
/// carrying the legacy C-library names for compatibility. Both public namespaces
/// count, and the filter excludes the C library's private churn, same as for the
/// C library.
pub const LIBCRYPT_FILTER: VersionFilter = VersionFilter {
  rules: &["XCRYPT_*", "!GLIBC_PRIVATE", "GLIBC_*", "!", "!*"],
};

/// Treats the C library as one indivisible unit for the capture. Its members
/// build and release together and bind by private symbols with no stable
/// cross-release meaning, so the capture either takes the whole family from the
/// host or keeps the whole family from the rootfs, never a mix. This type
/// answers two policy questions, which libraries belong to the family and which
/// extra helpers must come with it when the capture takes it from the host.
pub struct GlibcFamily;

impl GlibcFamily {
  /// Whether a library belongs to the C library family. The capture asks this to
  /// hold a member back from independent judgment and instead bind its fate to
  /// the C library's own decision, keeping the family from mixing across host and
  /// rootfs.
  pub fn contains(soname: &str) -> bool {
    GLIBC_FAMILY.iter().any(|s| *s == soname)
  }

  /// The support libraries the C library loads itself at runtime, the ones the
  /// walk never sees because the C library never declares them as dependencies.
  /// The capture consults this once the family comes from the host, so a runtime
  /// lookup loading one finds the matching host copy rather than a stale rootfs
  /// one.
  pub fn relatives() -> &'static [&'static str] {
    GLIBC_RELATIVES
  }

  /// Whether a library belongs to the C library's runtime relatives. Lets the
  /// capture, while walking the relatives' closure, tell a relative (taken from
  /// the host unconditionally) from the ordinary dependencies around it (compared
  /// against the rootfs).
  pub fn is_relative(soname: &str) -> bool {
    GLIBC_RELATIVES.iter().any(|s| *s == soname)
  }
}

/// The per-library policy deciding which published version names count toward the
/// comparison. A library declares the versioned ABI it offers as version
/// definitions, and the Versions comparator weighs two copies by which names each
/// carries. Not every name marks a real ABI promise, since some namespaces stay
/// purely internal and shift each release. This separates the names worth
/// counting from that churn, so a copy does not look newer merely because its
/// private bookkeeping moved on. The comparator and the capture each pick the
/// policy for the library at hand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionFilter {
  /// The ordered rules that decide whether a version name counts. Order matters,
  /// since the first rule that recognises a name decides it, so a narrow
  /// exclusion can sit ahead of a broad inclusion to carve one namespace out of
  /// an accepted family. Both literal names and simple wildcards work. Each
  /// admits or rejects what it matches, and a closing catch-all decides anything
  /// nothing earlier claimed. The policy always covers every name.
  pub rules: &'static [&'static str],
}

impl VersionFilter {
  /// Whether a name matches a pattern under the minimal wildcard grammar the
  /// rules use. The grammar honours one wildcard, any run of characters, empty
  /// included, which covers all a version-namespace policy needs and keeps
  /// matching predictable. It works on raw bytes throughout. The wildcard uses
  /// ASCII, and a version name from a host object contains arbitrary data, so
  /// byte-wise matching covers whatever a library declares.
  fn glob_match(pat: &[u8], s: &[u8]) -> bool {
    let mut p = pat;
    let mut t = s;
    loop {
      match (p.first(), t.first()) {
        (None, None) => return true,
        (None, Some(_)) => return false,
        (Some(b'*'), _) => {
          let rest = &p[1..];
          if rest.is_empty() {
            return true;
          }
          while !t.is_empty() {
            if Self::glob_match(rest, t) {
              return true;
            }
            t = &t[1..];
          }
          return false;
        }
        (Some(a), Some(b)) if a == b => {
          p = &p[1..];
          t = &t[1..];
        }
        _ => return false,
      }
    }
  }

  /// Whether a version name counts toward the comparison or falls aside as
  /// internal churn. The earliest rule that recognises the name wins, and an
  /// unclaimed name falls aside, so the answer stays definite. The Versions
  /// comparator asks this for each name it reads from a library's version table.
  pub fn accepts(&self, name: &str) -> bool {
    for rule in self.rules {
      // "!" alone: last-resort allow.
      if *rule == "!" {
        return true;
      }
      // "!*": last-resort deny.
      if *rule == "!*" {
        return false;
      }
      // "!<pattern>": explicit deny.
      if let Some(pat) = rule.strip_prefix('!') {
        if Self::glob_match(pat.as_bytes(), name.as_bytes()) {
          return false;
        }
        continue;
      }
      // Plain pattern: explicit allow.
      if Self::glob_match(rule.as_bytes(), name.as_bytes()) {
        return true;
      }
    }
    // No rule matched. Default deny.
    false
  }

  /// The version-name policy for a library. A handful of libraries, the C library
  /// and the password-hashing library most of all, publish internal namespaces
  /// that would distort the comparison if counted, and each needs its own policy.
  /// Every other library takes the accept-everything default. The capture and the
  /// Versions comparator ask this before comparing a pair.
  pub fn for_soname(soname: &str) -> &'static VersionFilter {
    match soname {
      "libc.so.6" => &GLIBC_FILTER,
      "libcrypt.so.1" => &LIBCRYPT_FILTER,
      _ => &DEFAULT_FILTER,
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn glob_basics() {
    assert!(VersionFilter::glob_match(b"*", b"anything"));
    assert!(VersionFilter::glob_match(b"GLIBC_*", b"GLIBC_2.34"));
    assert!(!VersionFilter::glob_match(b"GLIBC_*", b"GLIBCX_2.34"));
    assert!(VersionFilter::glob_match(b"foo", b"foo"));
    assert!(!VersionFilter::glob_match(b"foo", b"bar"));
  }

  #[test]
  fn glob_is_total_over_multibyte_names() {
    // A version name carries arbitrary bytes from a host object, and
    // matching must neither panic nor mis-read a multi-byte name. The
    // wildcard walk slices the candidate one byte at a time, so this
    // exercises the mid-character positions that a string-based reading
    // chokes on.
    assert!(VersionFilter::glob_match("Gé_*".as_bytes(), "Gé_2.34".as_bytes()));
    assert!(!VersionFilter::glob_match(b"GLIBC_*", "Gé_2.34".as_bytes()));
    assert!(VersionFilter::glob_match(b"*2.34", "Gé_2.34".as_bytes()));
    assert!(DEFAULT_FILTER.accepts("Gé_2.34"));
  }

  #[test]
  fn glibc_filter_rules() {
    let f = &GLIBC_FILTER;
    assert!(f.accepts("GLIBC_2.34"));
    assert!(!f.accepts("GLIBC_PRIVATE"));
    assert!(!f.accepts("GCC_3.0"));
    assert!(!f.accepts("XCRYPT_2.0"));
  }

  #[test]
  fn libcrypt_filter_rules() {
    let f = &LIBCRYPT_FILTER;
    assert!(f.accepts("XCRYPT_2.0"));
    assert!(f.accepts("GLIBC_2.34"));
    assert!(!f.accepts("GLIBC_PRIVATE"));
  }

  #[test]
  fn filter_for_libc() {
    assert_eq!(VersionFilter::for_soname("libc.so.6"), &GLIBC_FILTER);
    assert_eq!(VersionFilter::for_soname("libcrypt.so.1"), &LIBCRYPT_FILTER);
    assert_eq!(VersionFilter::for_soname("libGL.so.1"), &DEFAULT_FILTER);
  }
}
