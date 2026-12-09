//! The one place that reads the loader cache format (`ld.so.cache`).
//!
//! The loader resolves a library name through its search sources. It searches
//! the `LD_LIBRARY_PATH` directories and the cache file `/etc/ld.so.cache`. It
//! also searches the directory list compiled into the loader itself. The
//! alias-preservation pass must know which names the cache serves. Inferring that
//! set from packaging conventions gets it wrong: a name can equal its file's
//! soname and still go missing from the cache, as with symlinks created by
//! post-install scripts after ldconfig ran. The pass reads the cache file itself
//! and takes its key set as the ground truth.
//!
//! This parser understands the modern `glibc-ld.so.cache1.1` layout alone. That
//! layout holds the magic and version, an entry count, and fixed-size entries of
//! flag word plus key/value string offsets. Anything else yields the empty cache,
//! including a missing file, an old or foreign format, or a truncated table. The
//! loader does the same with any cache it cannot trust, proceeding without one.
//! For the consumer this errs toward preserving more names, which keeps
//! resolution correct either way.

use std::collections::HashSet;
use std::fs;
use std::path::Path;

// glibc keeps the cache entry flags in a private header
// (sysdeps/generic/dl-cache.h) that no public API or crate exports, so this
// file restates the small set the architecture table needs, with glibc's names.

/// Entry flag: a modern libc6-era ELF library, the low bits every entry of a
/// supported architecture carries.
pub const FLAG_ELF_LIBC6: u32 = 0x0003;
/// Entry flag: the 64-bit x86 architecture marking, combined with the libc
/// kind above.
pub const FLAG_X8664_LIB64: u32 = 0x0300;
/// Entry flag: the 64-bit ARM architecture marking.
pub const FLAG_AARCH64_LIB64: u32 = 0x0a00;
/// Entry flag: the hard-float 32-bit ARM architecture marking.
pub const FLAG_ARM_LIBHF: u32 = 0x0900;

/// Byte length of the magic-plus-version prelude (`glibc-ld.so.cache` + `1.1`).
const LEN_PRELUDE: usize = 20;
/// The prelude every modern cache file starts with.
const PRELUDE: &[u8; LEN_PRELUDE] = b"glibc-ld.so.cache1.1";
/// Byte offset of the entry table from the start of the file. The table follows
/// the prelude, the entry count, the string-table length, a flags byte with
/// padding, the extension offset, and three unused words.
const OFFSET_ENTRIES: usize = 48;
/// Byte length of one entry. That entry holds a flag word, key and value string
/// offsets, an unused OS-version word, and the hwcap mask.
const LEN_ENTRY: usize = 24;

/// The names one loader cache serves, each with the flag word telling which
/// architecture's loader it serves them to. The cache builds once per pass from
/// the rootfs's cache file and serves queries by candidate name.
pub(crate) struct LdCache {
  /// Every (flag word, name) pair the cache holds. The lookup unit stays the pair
  /// because one multiarch cache lists the same name once per architecture, and a
  /// name served to another architecture's loader by itself brings no help to
  /// this one.
  entries: HashSet<(u32, String)>,
}

impl LdCache {
  /// Reads a cache file into the set of names it serves. A missing or unreadable
  /// file, or one that fails any structural check, yields the empty cache, which
  /// matches the loader's own behaviour for a cache it cannot trust. The caller
  /// never distinguishes "no cache" from "bad cache", because both mean the
  /// cache serves no name.
  pub(crate) fn read(path_file_cache: &Path) -> LdCache {
    let empty = LdCache {
      entries: HashSet::new(),
    };
    let Ok(bytes) = fs::read(path_file_cache) else {
      return empty;
    };
    let Some(entries) = Self::parse(&bytes) else {
      return empty;
    };
    LdCache { entries }
  }

  /// Whether the cache serves `name` to a loader whose entries carry
  /// `flags_arch`, and whether the second lookup source resolves this name for
  /// this architecture, making preservation unnecessary.
  pub(crate) fn serves(&self, name: &str, flags_arch: u32) -> bool {
    self.entries.contains(&(flags_arch, name.to_string()))
  }

  /// Decodes the entry table, or None on any structural violation. Each entry's
  /// key gives an offset, relative to the start of the file, of the name string
  /// that ends at a NUL byte. An offset out of bounds or a string without a
  /// terminator fails the whole parse, since a cache that lies about one offset
  /// cannot earn trust about the rest.
  fn parse(bytes: &[u8]) -> Option<HashSet<(u32, String)>> {
    if bytes.len() < OFFSET_ENTRIES || &bytes[..LEN_PRELUDE] != PRELUDE {
      return None;
    }
    let nlibs = u32::from_le_bytes(bytes[LEN_PRELUDE..LEN_PRELUDE + 4].try_into().ok()?) as usize;
    let end_entries = OFFSET_ENTRIES.checked_add(nlibs.checked_mul(LEN_ENTRY)?)?;
    if bytes.len() < end_entries {
      return None;
    }
    let mut entries = HashSet::with_capacity(nlibs);
    for i in 0..nlibs {
      let at = OFFSET_ENTRIES + i * LEN_ENTRY;
      let flags = u32::from_le_bytes(bytes[at..at + 4].try_into().ok()?);
      let offset_key = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().ok()?) as usize;
      let name = Self::string_at(bytes, offset_key)?;
      entries.insert((flags, name));
    }
    Some(entries)
  }

  /// The string that starts at a file offset and ends at a NUL byte, or None
  /// when the offset or the closing byte falls outside the file.
  fn string_at(bytes: &[u8], offset: usize) -> Option<String> {
    let tail = bytes.get(offset..)?;
    let len = tail.iter().position(|b| *b == 0)?;
    Some(String::from_utf8_lossy(&tail[..len]).into_owned())
  }
}

#[cfg(test)]
pub(crate) mod tests {
  use super::*;

  /// Encodes a minimal valid cache file: the prelude and header, then one
  /// entry per (flags, name) pair with the names packed behind the table.
  /// The writer the tests pair with the parser, kept here so fixtures state
  /// their served names directly.
  pub(crate) fn cache_bytes(entries: &[(u32, &str)]) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(PRELUDE);
    bytes.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    let len_strings: usize = entries.iter().map(|(_, n)| n.len() + 1).sum();
    bytes.extend_from_slice(&(len_strings as u32).to_le_bytes());
    bytes.extend_from_slice(&[0u8; 4]); // flags byte + padding
    bytes.extend_from_slice(&[0u8; 4]); // extension offset
    bytes.extend_from_slice(&[0u8; 12]); // unused words
    let mut offset_string = OFFSET_ENTRIES + entries.len() * LEN_ENTRY;
    let mut strings = Vec::new();
    for (flags, name) in entries {
      bytes.extend_from_slice(&flags.to_le_bytes());
      bytes.extend_from_slice(&(offset_string as u32).to_le_bytes()); // key
      bytes.extend_from_slice(&(offset_string as u32).to_le_bytes()); // value
      bytes.extend_from_slice(&[0u8; 4]); // os version
      bytes.extend_from_slice(&[0u8; 8]); // hwcap
      strings.extend_from_slice(name.as_bytes());
      strings.push(0);
      offset_string += name.len() + 1;
    }
    bytes.extend_from_slice(&strings);
    bytes
  }

  /// The amd64 entry flag word, as ldconfig stamps it.
  const FLAGS_AMD64: u32 = FLAG_ELF_LIBC6 | FLAG_X8664_LIB64;

  #[test]
  fn serves_exactly_the_encoded_names_per_flags() {
    let tmp = tempfile::NamedTempFile::new().unwrap();
    fs::write(tmp.path(), cache_bytes(&[(FLAGS_AMD64, "libz.so.1"), (FLAG_ELF_LIBC6, "libonly32.so.1")])).unwrap();
    let cache = LdCache::read(tmp.path());
    assert!(cache.serves("libz.so.1", FLAGS_AMD64));
    // A name served to another architecture's loader never reaches this one.
    assert!(!cache.serves("libonly32.so.1", FLAGS_AMD64));
    assert!(cache.serves("libonly32.so.1", FLAG_ELF_LIBC6));
    assert!(!cache.serves("libabsent.so.1", FLAGS_AMD64));
  }

  #[test]
  fn missing_or_malformed_cache_serves_nothing() {
    let cache = LdCache::read(Path::new("/no/such/ld.so.cache"));
    assert!(!cache.serves("libc.so.6", FLAGS_AMD64));
    let tmp = tempfile::NamedTempFile::new().unwrap();
    fs::write(tmp.path(), b"not a cache at all").unwrap();
    assert!(!LdCache::read(tmp.path()).serves("libc.so.6", FLAGS_AMD64));
  }

  #[test]
  fn truncated_entry_table_is_rejected_whole() {
    let mut bytes = cache_bytes(&[(FLAGS_AMD64, "libz.so.1")]);
    bytes.truncate(OFFSET_ENTRIES + 4); // header claims one entry; table cut short
    let tmp = tempfile::NamedTempFile::new().unwrap();
    fs::write(tmp.path(), &bytes).unwrap();
    assert!(!LdCache::read(tmp.path()).serves("libz.so.1", FLAGS_AMD64));
  }

  #[test]
  fn host_cache_serves_libc_when_present() {
    // The real thing, when the test host has one: the system cache must
    // serve the C library to the native loader.
    let path = Path::new("/etc/ld.so.cache");
    if !path.exists() {
      return;
    }
    let cache = LdCache::read(path);
    let arch = crate::arch::Arch::by_tuple("x86_64-linux-gnu").unwrap();
    if !cfg!(target_arch = "x86_64") {
      return;
    }
    assert!(cache.serves("libc.so.6", arch.ld_cache_flags));
  }
}
