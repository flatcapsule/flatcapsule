//! Reads the little an ELF file says about the architecture it was built for.
//!
//! Every shared library is an ELF object whose header opens with a signature and
//! a machine marking. Resolving a library name needs that marking, because a
//! machine hosting two architectures can keep two files under one name, and the
//! name alone cannot tell them apart. Keeping the byte layout here means no other
//! module has to know it. Strictly a reader: it opens the file, takes the header
//! bytes, and never loads or runs the code.

use std::fs;
use std::io::Read;
use std::path::Path;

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

/// Reads only the machine marking from an ELF header — the architecture it was
/// built for — without decoding the rest. The cheap check per-architecture
/// resolution runs on every candidate file, so it reads just the leading bytes. A
/// file that won't open, is too short for a header, or lacks the ELF signature
/// yields None, since the safe answer to doubt is "belongs to no architecture".
pub fn machine(path_file_so: &Path) -> Option<u16> {
  let mut file = fs::File::open(path_file_so).ok()?;
  let mut header = [0u8; 20];
  file.read_exact(&mut header).ok()?;
  if &header[0..4] != b"\x7fELF" {
    return None;
  }
  Some(u16::from_le_bytes([header[18], header[19]]))
}
