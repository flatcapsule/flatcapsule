//! The one place that reads an ELF library's metadata.
//!
//! Every shared library is an ELF object whose header records the architecture it
//! was built for, the name it declares for itself, and what else it needs to run.
//! Resolving a name needs the marking, because a machine hosting two
//! architectures can keep two files under one name and the name alone cannot tell
//! them apart; the discovery walk needs the other two, since a library's
//! dependencies are the only thing that says where to look next. So this opens a
//! library once and lifts its self-declared name and dependencies into plain
//! values. Strictly a reader: it never loads or runs the code, and only reads the
//! file's bytes. Concentrating ELF knowledge here keeps the rest of the system out
//! of the format.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use goblin::elf::Elf;

/// ELF machine marking for 32-bit x86. An architecture's reference entry
/// compares this against a candidate file's marking to keep a wrong-architecture
/// library from being mistaken for its own.
pub const EM_386: u16 = 3;
/// ELF machine marking for 32-bit ARM, used to tell it from the other supported
/// architectures when several share a flat library directory.
pub const EM_ARM: u16 = 40;
/// ELF machine marking for 64-bit x86 — what a native amd64 library must present
/// to be taken as belonging to that architecture.
pub const EM_X86_64: u16 = 62;
/// ELF machine marking for 64-bit ARM, distinguishing an aarch64 library from
/// any other architecture's copy under the same name.
pub const EM_AARCH64: u16 = 183;

/// Everything a library declares about itself, lifted from the ELF object into
/// plain values so a caller reads only what it needs and never the raw format.
/// The discovery walk reads the dependency list to know where to look next, and
/// the file is opened and decoded once to produce it.
#[derive(Debug, Clone)]
pub struct SharedObject {
  /// Where on the host this library was read from, kept so a value can be traced
  /// back to its file.
  pub path: PathBuf,
  /// The name the library declares for itself — what other libraries record when
  /// they depend on it. None when the object declares none, as a plain program or
  /// a library built without one would.
  pub soname: Option<String>,
  /// The other libraries this one needs to run, in the order the object lists
  /// them. The discovery walk follows these from one library to the next to build
  /// a dependency closure.
  pub needed: Vec<String>,
}

impl SharedObject {
  /// Opens a library and turns its ELF object into plain values: its
  /// self-declared name and its dependencies. The dependency list is what the
  /// discovery walk follows from one library to the next. An object whose byte
  /// order doesn't match the supported architectures is refused, since a
  /// mismatched reading would yield silently wrong metadata.
  pub fn parse(path_file_so: &Path) -> Result<SharedObject> {
    let bytes_so = fs::read(path_file_so).with_context(|| format!("reading {}", path_file_so.display()))?;
    let elf = Elf::parse(&bytes_so).with_context(|| format!("parsing ELF {}", path_file_so.display()))?;

    if !elf.little_endian {
      bail!("{}: only little-endian ELF is supported", path_file_so.display());
    }

    let soname = elf.soname.map(str::to_string);
    let needed: Vec<String> = elf.libraries.iter().map(|s| s.to_string()).collect();

    Ok(SharedObject {
      path: path_file_so.to_path_buf(),
      soname,
      needed,
    })
  }

  /// Reads only the machine marking from an ELF header — the architecture it was
  /// built for — without decoding the rest. The cheap check per-architecture
  /// resolution runs on every candidate file, so it reads just the leading bytes
  /// rather than the dependency table. A file that won't open, is too short for a
  /// header, or lacks the ELF signature yields None, since the safe answer to
  /// doubt is "belongs to no architecture".
  pub fn machine(path_file_so: &Path) -> Option<u16> {
    let mut file = fs::File::open(path_file_so).ok()?;
    let mut header = [0u8; 20];
    file.read_exact(&mut header).ok()?;
    if &header[0..4] != b"\x7fELF" {
      return None;
    }
    Some(u16::from_le_bytes([header[18], header[19]]))
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  /// A real host library to read, when one is present. The reader is
  /// exercised against the system C library because it carries both a
  /// rich version-definition table and a definite machine marking.
  fn path_libc() -> Option<&'static Path> {
    ["/lib/x86_64-linux-gnu/libc.so.6", "/usr/lib/x86_64-linux-gnu/libc.so.6"]
      .into_iter()
      .map(Path::new)
      .find(|p| p.exists())
  }

  #[test]
  fn machine_reads_amd64_marking() {
    let Some(libc) = path_libc() else { return };
    assert_eq!(SharedObject::machine(libc), Some(EM_X86_64));
  }

  #[test]
  fn machine_rejects_non_elf() {
    let tmp = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(tmp.path(), b"not an elf file at all").unwrap();
    assert_eq!(SharedObject::machine(tmp.path()), None);
    assert_eq!(SharedObject::machine(Path::new("/no/such/file")), None);
  }
}
