//! Resolves a library name to the file it stands for within one filesystem tree.
//!
//! Resolution is not a question about an architecture on its own: the same
//! architecture answers one name with a different file beneath the running system
//! than beneath a tree named on the command line. So an architecture is paired
//! with the root it is looked up under, and callers resolve through that pairing
//! instead of carrying a root and an architecture side by side. The static facts
//! stay with the architecture; touching a real directory with them happens here.

use std::path::{Path, PathBuf};

use crate::arch::Arch;

/// One architecture viewed through one filesystem tree — the pairing every
/// name-to-file lookup is really about. Borrows the architecture's static facts
/// and the root to look under, holds nothing else, and lives only as long as the
/// lookup it was built for.
pub struct Tree<'a> {
  arch: &'static Arch,
  root: &'a Path,
}

impl<'a> Tree<'a> {
  /// A view of the host filesystem for one architecture. The tree the graphics
  /// inspection searches when it asks whether this machine carries a card's
  /// libraries.
  pub fn host(arch: &'static Arch, root: &'a Path) -> Self {
    Tree { arch, root }
  }

  /// The architecture this tree resolves for — exposed so a result built over the
  /// tree can name its architecture without being handed it a second time.
  pub fn arch(&self) -> &'static Arch {
    self.arch
  }

  /// Resolves a bare library name to the file it stands for beneath this tree's
  /// root. The architecture's search locations are tried in their own order, most
  /// specific first, and a candidate carrying another architecture's marking is
  /// passed over even when the name fits, so what comes back genuinely belongs to
  /// this architecture. A name matching nothing is None rather than an error,
  /// since a library the host simply lacks is the ordinary case.
  pub fn lib(&self, soname: &str) -> Option<PathBuf> {
    for dir_search in self.arch.search_dirs {
      let path_candidate = self.root.join(dir_search).join(soname);
      if path_candidate.is_file() && self.arch.matches_elf(&path_candidate) {
        return Some(path_candidate);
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
    // libz sits in a standard amd64 search dir on the test host; a host that
    // cannot supply one has nothing to prove here.
    if !Path::new("/usr/lib/x86_64-linux-gnu/libz.so.1").exists() {
      return;
    }
    let found = Tree::host(arch, Path::new("/")).lib("libz.so.1");
    assert!(found.is_some(), "expected to resolve libz.so.1 beneath /");
    assert!(found.unwrap().to_string_lossy().contains("libz.so.1"));
  }

  #[test]
  fn lib_absent_name_is_none_not_error() {
    let Some(arch) = amd64() else { return };
    let found = Tree::host(arch, Path::new("/")).lib("libdefinitely_not_a_real_soname.so.999");
    assert!(found.is_none());
  }
}
