//! Resolves a library name to the file it stands for within one filesystem tree.
//!
//! Resolution isn't a property of an architecture alone — it's a question about
//! one architecture within one tree. The same architecture resolves a soname to
//! a different file in the host tree than in the bundled rootfs.
//!
//! This pairs an architecture with a root. The static architecture facts stay on
//! `Arch`; walking a real directory with them lives here. The dependency walk,
//! the capture, and the inspection probe all resolve through a `Tree` rather than
//! threading a root path and an architecture around.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::arch::Arch;

/// One architecture viewed through one filesystem tree — the pairing every
/// soname-to-file lookup is really about. Borrows the architecture's static facts
/// and the root it resolves within, holds no other state, and lives only for one
/// resolution; callers build one where they need it and discard it.
pub struct Tree<'a> {
  arch: &'static Arch,
  root: &'a Path,
}

impl<'a> Tree<'a> {
  /// A view of the host filesystem for one architecture. The tree the dependency
  /// walk searches to follow one library to the next, and the one the graphics
  /// inspection searches when it asks whether this machine carries a card's
  /// libraries.
  pub fn host(arch: &'static Arch, root: &'a Path) -> Self {
    Tree { arch, root }
  }

  /// A view of the bundled rootfs for one architecture. The tree the capture
  /// searches for a library's bundled counterpart, so the counterpart is found
  /// under the same search order and the same wrong-architecture rejection the
  /// host walk uses.
  pub fn rootfs(arch: &'static Arch, root: &'a Path) -> Self {
    Tree { arch, root }
  }

  /// The architecture this tree resolves for — exposed so a result built over the
  /// tree can name its architecture without carrying it separately.
  pub fn arch(&self) -> &'static Arch {
    self.arch
  }

  /// Resolves a bare library name to the real file it stands for beneath this
  /// tree's root. Used by the dependency walk to follow one library to the next,
  /// by the capture to find a library's rootfs counterpart, and by the
  /// diagnostics to report what a host offers. The architecture's search
  /// locations are tried in priority order, and a candidate with the wrong
  /// architecture's marking is passed over even when its name fits, so the file
  /// returned is genuinely this architecture's. Returns the file's canonical,
  /// link-free path. A name that matches nothing returns None rather than an
  /// error, since a missing optional dependency is normal.
  pub fn lib(&self, soname: &str) -> Result<Option<PathBuf>> {
    for dir_search in self.arch.search_dirs {
      let path_candidate = self.root.join(dir_search).join(soname);
      if path_candidate.is_file() && self.arch.matches_elf(&path_candidate) {
        let canonical = path_candidate
          .canonicalize()
          .with_context(|| format!("canonicalize {}", path_candidate.display()))?;
        return Ok(Some(canonical));
      }
    }
    Ok(None)
  }

  /// Finds the concrete file behind a release-shifting name: the first file in
  /// this architecture's search locations whose name begins with the given stable
  /// prefix and looks like a shared object, with the same wrong-architecture
  /// marking check, so a 64-bit library isn't mistaken for the 32-bit one. Returns
  /// the versioned filename found — the concrete thing a report shows a user. An
  /// unreadable search location is skipped like an absent one, since a host
  /// missing a location is normal. Nothing matching means the library is absent.
  pub fn lib_by_prefix(&self, prefix: &str) -> Option<String> {
    for dir_search in self.arch.search_dirs {
      let path_dir = self.root.join(dir_search);
      let Ok(entries) = fs::read_dir(&path_dir) else {
        continue;
      };
      for entry in entries.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if !name_str.starts_with(prefix) {
          continue;
        }
        // Must look like a shared library: contains ".so" somewhere
        // (covers `libfoo.so`, `libfoo.so.1`, `libfoo.so.1.2.3`).
        if !(name_str.ends_with(".so") || name_str.contains(".so.")) {
          continue;
        }
        let path = entry.path();
        if path.is_file() && self.arch.matches_elf(&path) {
          return Some(name_str.into_owned());
        }
      }
    }
    None
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn amd64() -> Option<&'static Arch> {
    Arch::by_tuple("x86_64-linux-gnu")
  }

  #[test]
  fn lib_resolves_a_real_host_library() {
    let Some(arch) = amd64() else { return };
    // libz is present in a standard amd64 search dir on the test host.
    if !Path::new("/usr/lib/x86_64-linux-gnu/libz.so.1").exists() {
      return;
    }
    let found = Tree::host(arch, Path::new("/")).lib("libz.so.1").unwrap();
    assert!(found.is_some(), "expected to resolve libz.so.1 beneath /");
    assert!(found.unwrap().to_string_lossy().contains("libz.so.1"));
  }

  #[test]
  fn lib_absent_name_is_none_not_error() {
    let Some(arch) = amd64() else { return };
    let found = Tree::host(arch, Path::new("/"))
      .lib("libdefinitely_not_a_real_soname.so.999")
      .unwrap();
    assert!(found.is_none());
  }
}
