//! The one place that reads an ELF library's metadata.
//!
//! Every shared library carries an ELF object whose header records its name,
//! what else it needs to run, and the symbols it exports. Both the discovery
//! walk that traces dependencies and the comparison that weighs a host library
//! against its bundled copy need that data. Reading the format twice for one
//! file would waste effort and invite the two readers to disagree. This
//! opens a library once and lifts what it declares into plain values. Strictly
//! a reader, it never loads or runs the code and touches nothing but the file's
//! bytes. Concentrating ELF knowledge here keeps the rest of the system out of
//! the format.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use goblin::elf::{Elf, sym};

/// ELF machine marking for 32-bit x86. An architecture's reference entry
/// compares this against a candidate file's marking to reject a
/// wrong-architecture library.
pub const EM_386: u16 = 3;
/// ELF machine marking for 32-bit ARM, used to tell it from the other supported
/// architectures when they share a flat library directory.
pub const EM_ARM: u16 = 40;
/// ELF machine marking for 64-bit x86, the marking a native amd64 library must
/// present to belong to that architecture.
pub const EM_X86_64: u16 = 62;
/// ELF machine marking for 64-bit ARM, distinguishing an aarch64 library from
/// any other architecture's copy under the same name.
pub const EM_AARCH64: u16 = 183;

/// Top bit of a symbol's version word, set when the binding names a superseded
/// older version rather than the default for its name. Lets the reader tell a
/// default version from a kept-for-compatibility one.
const VERSYM_HIDDEN: u16 = 0x8000;
/// The remaining bits of the version word hold the index of the version the
/// symbol belongs to. Isolates that index from the default-or-not flag above it.
const VERSYM_VERSION: u16 = 0x7fff;
/// Reserved version index meaning the symbol stays private to the file, outside
/// the exported surface and unnamed, so the reader drops such symbols rather than
/// reporting them.
const VER_NDX_LOCAL: u16 = 0;
/// Reserved version index for a symbol exported globally but carrying no version
/// label, surfaced as an absent version rather than a version name.
const VER_NDX_GLOBAL: u16 = 1;

/// One exported symbol, either a function or a data object a program links
/// against, with the version label distinguishing it from older bindings of the
/// same name. The comparison counts these to judge whether the host's copy offers
/// everything the bundled copy does, which decides which copy goes into the
/// sandbox.
#[derive(Debug, Clone)]
pub struct Symbol {
  /// The exported name a caller uses to reach this symbol, the name the linker
  /// matched when it built the program.
  pub name: String,
  /// The version label on this binding, distinguishing one generation of a name
  /// from another when a library keeps more than one. None when the symbol has no
  /// version, in which case the name alone identifies it.
  pub version: Option<String>,
  /// Whether an unversioned reference to the name resolves to this binding. A
  /// library may export more than one version of a name, and one of them carries
  /// the default mark. Kept for completeness. No consumer reads it today.
  pub is_default_version: bool,
  /// How strongly the symbol binds (global, weak, …), verbatim from the object.
  /// Kept for completeness. No consumer reads it today.
  pub bind: u8,
  /// What the symbol names (function, data object, …), verbatim from the object.
  /// Kept for completeness. No consumer reads it today.
  pub kind: u8,
}

/// Everything a library declares about itself, lifted from the ELF object into
/// plain values and gathered so a caller reads what it needs and never the raw
/// format. The discovery walk reads the dependency list to know where to look
/// next. The comparison reads the exported symbols to weigh one copy against
/// another. Holding it together lets both readers share a single open and decode
/// of the file, so both see the same data.
#[derive(Debug, Clone)]
pub struct SharedObject {
  /// Where on the host this library came from, kept so a value can point back to
  /// its file.
  pub path: PathBuf,
  /// The name the library declares for itself, the name other libraries record
  /// when they depend on it. None when the object declares none, as a plain
  /// program or a library built without one would.
  pub soname: Option<String>,
  /// The other libraries this one needs to run, in the order the object lists
  /// them. The discovery walk follows these from one library to the next to build
  /// a dependency closure.
  pub needed: Vec<String>,
  /// The library's exported functions and data objects, with everything it
  /// imports, keeps private, or leaves outside the exported surface omitted. What
  /// the comparison counts to decide which copy carries more.
  pub symbols: Vec<Symbol>,
  /// The version definitions the library publishes, the versioned ABI it
  /// promises, from the object's version-definition table. The same table
  /// resolves each symbol's version, and surfacing the names here keeps the
  /// version comparison from re-parsing the file. Empty for an object with no
  /// versioned ABI.
  pub version_defs: BTreeSet<String>,
}

// goblin does not re-export the `<elf.h>` constants used here, so
// this module restates the small set it needs.

impl SharedObject {
  /// Opens a library and turns its ELF object into plain values, reading the
  /// name it declares, the libraries it depends on, and the symbols it exports.
  /// The dependency list drives the discovery walk. The comparison weighs the
  /// symbol list, host against bundled. The reader reports the exported surface and
  /// leaves out imported, private, or non-exported symbols, dropping the symbols
  /// the format reserves for internal bookkeeping. The reader refuses an object
  /// whose byte order doesn't match the supported architectures, since a
  /// mismatched reading would yield wrong metadata without any warning.
  pub fn parse(path_file_so: &Path) -> Result<SharedObject> {
    let bytes_so = fs::read(path_file_so).with_context(|| format!("reading {}", path_file_so.display()))?;
    let elf = Elf::parse(&bytes_so).with_context(|| format!("parsing ELF {}", path_file_so.display()))?;

    if !elf.little_endian {
      bail!("{}: only little-endian ELF is supported", path_file_so.display());
    }

    let soname = elf.soname.map(str::to_string);
    let needed: Vec<String> = elf.libraries.iter().map(|s| s.to_string()).collect();

    let mut verdef_by_ndx: HashMap<u16, String> = HashMap::new();
    if let Some(verdefs) = elf.verdef.as_ref() {
      for verdef in verdefs.iter() {
        let aux = verdef
          .iter()
          .next()
          .ok_or_else(|| anyhow!("verdef ndx {} has no aux entries", verdef.vd_ndx))?;
        let name = elf
          .dynstrtab
          .get_at(aux.vda_name as usize)
          .ok_or_else(|| anyhow!("verdef vda_name {} out of dynstrtab bounds", aux.vda_name))?
          .to_string();
        verdef_by_ndx.insert(verdef.vd_ndx, name);
      }
    }

    let versym_entries: Option<Vec<u16>> = elf.versym.as_ref().map(|vs| vs.iter().map(|e| e.vs_val).collect());

    let mut symbols: Vec<Symbol> = Vec::new();
    for (i, sym) in elf.dynsyms.iter().enumerate() {
      if sym.is_import() {
        continue;
      }
      let kind = sym.st_type();
      if kind != sym::STT_FUNC && kind != sym::STT_OBJECT {
        continue;
      }
      let bind = sym.st_bind();
      if bind == sym::STB_LOCAL {
        continue;
      }

      let name = elf
        .dynstrtab
        .get_at(sym.st_name)
        .ok_or_else(|| anyhow!("dynsym {} name {} out of dynstrtab bounds", i, sym.st_name))?
        .to_string();
      if name.is_empty() {
        continue;
      }

      let (version, is_default_version) = match versym_entries.as_ref().and_then(|vs| vs.get(i).copied()) {
        None => (None, true),
        Some(raw) => {
          let vidx = raw & VERSYM_VERSION;
          let is_default = (raw & VERSYM_HIDDEN) == 0;
          match vidx {
            VER_NDX_LOCAL => continue,
            VER_NDX_GLOBAL => (None, is_default),
            _ => {
              let name_ver = verdef_by_ndx
                .get(&vidx)
                .ok_or_else(|| anyhow!("symbol '{}' references missing verdef ndx {}", name, vidx))?
                .clone();
              (Some(name_ver), is_default)
            }
          }
        }
      };

      symbols.push(Symbol {
        name,
        version,
        is_default_version,
        bind,
        kind,
      });
    }

    let version_defs: BTreeSet<String> = verdef_by_ndx.values().cloned().collect();

    Ok(SharedObject {
      path: path_file_so.to_path_buf(),
      soname,
      needed,
      symbols,
      version_defs,
    })
  }

  /// Reads the machine marking from an ELF header, the architecture that header
  /// targets, without decoding the rest. The per-architecture resolution runs this
  /// cheap check on every candidate file, so it reads the leading bytes rather
  /// than the dependency and symbol tables. A file that won't open or contains
  /// less data than a header needs yields None, and so does one without the ELF
  /// signature, since the safe answer to doubt reads as "belongs to no
  /// architecture".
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

  /// A real host library to read, when one exists. The test exercises the
  /// reader against the system C library because that library carries a rich
  /// version-definition table and a definite machine marking.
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

  #[test]
  fn version_defs_carries_published_abi() {
    let Some(libc) = path_libc() else { return };
    let so = SharedObject::parse(libc).unwrap();
    // The reader surfaces the published version namespace from the same
    // table that resolves the symbol versions. It must include the
    // GLIBC_* definitions the library promises and its private one.
    assert!(so.version_defs.contains("GLIBC_2.34"));
    assert!(so.version_defs.contains("GLIBC_PRIVATE"));
    assert!(so.version_defs.iter().all(|v| !v.is_empty()));
  }
}
