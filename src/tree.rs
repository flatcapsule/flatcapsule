//! Resolves a library name or program loader to a concrete file within one
//! filesystem tree.
//!
//! Resolution isn't a property of an architecture alone — it's a question about
//! one architecture within one tree. The same architecture resolves a soname to
//! a different file in the host tree than in the bundled rootfs, and the two
//! follow symlinks under different rules: host-tree links lead out into the real
//! filesystem, while rootfs links must stay within the root, since once that root
//! is in place an absolute link points back at the root's own top, never out to
//! the host.
//!
//! This pairs an architecture with a root, carrying the one extra fact the two
//! trees disagree on — whether links are confined. The static architecture facts
//! stay on `Arch`; walking a real directory with them lives here. The dependency
//! walk, the capture, and the inspection probe all resolve through a `Tree`
//! rather than threading a root path and an architecture around.

use std::collections::{BTreeSet, VecDeque};
use std::ffi::OsString;
use std::fs;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, anyhow};

use crate::arch::Arch;

/// One architecture viewed through one filesystem tree — the pairing every
/// soname-to-file and loader resolution is really about. Borrows the
/// architecture's static facts and the root it resolves within, and remembers
/// the one thing the host and rootfs trees differ on: whether a symlink is
/// followed out into the real filesystem or confined to the root. Holds no other
/// state and lives only for one resolution; callers build one where they need it
/// and discard it.
pub struct Tree<'a> {
  arch: &'static Arch,
  root: &'a Path,
  /// Whether symlinks resolve within the root rather than out into the real
  /// filesystem. The host tree follows links as the running system does; the
  /// rootfs tree confines them, since an absolute link inside a root about to
  /// become `/` must lead back to the root's own top, not the surrounding host.
  confine_links: bool,
}

impl<'a> Tree<'a> {
  /// A view of the host filesystem for one architecture, where symlinks resolve
  /// out into the real filesystem as the running system follows them. The tree
  /// the dependency walk and the inspection probe search, and the one the host
  /// loader is resolved against.
  pub fn host(arch: &'static Arch, root: &'a Path) -> Self {
    Tree {
      arch,
      root,
      confine_links: false,
    }
  }

  /// A view of the bundled rootfs for one architecture, where symlinks are
  /// confined to the root. The tree the capture searches for a library's bundled
  /// counterpart, and the one the loader-override destination is located within.
  pub fn rootfs(arch: &'static Arch, root: &'a Path) -> Self {
    Tree {
      arch,
      root,
      confine_links: true,
    }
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

  /// Every file name in this architecture's search locations that matches
  /// `pattern`, sorted. Used to expand a glob seed into the concrete sonames the
  /// walk can resolve. A name that fails the architecture check is passed over,
  /// and an unreadable location is skipped like an absent one.
  pub fn lib_names_matching(&self, pattern: &glob::Pattern) -> Vec<String> {
    let mut names: BTreeSet<String> = BTreeSet::new();
    for dir_search in self.arch.search_dirs {
      let path_dir = self.root.join(dir_search);
      let Ok(entries) = fs::read_dir(&path_dir) else {
        continue;
      };
      for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !pattern.matches(name.as_ref()) {
          continue;
        }
        let path = entry.path();
        if path.is_file() && self.arch.matches_elf(&path) {
          names.insert(name.into_owned());
        }
      }
    }
    names.into_iter().collect()
  }

  /// Finds this tree's program loader for the architecture. In the host tree, the
  /// concrete file behind the canonical loader name with every link followed on
  /// the real filesystem — a plain outer path, because the consumer must read it
  /// to set up its override before any sandbox view exists. In the rootfs tree,
  /// the place (resolved within the root's own symlinks) where the host loader
  /// must go to stand in for the bundled one. Either way, an unresolvable loader
  /// is an error, since pairing a captured C library with a missing loader would
  /// crash every program before it starts.
  pub fn ld_linux(&self) -> Result<PathBuf> {
    if self.confine_links {
      self.ld_linux_confined()
    } else {
      self.ld_linux_real()
    }
  }

  /// The host-tree loader: the concrete file behind the canonical
  /// loader name, canonicalized on the real filesystem.
  fn ld_linux_real(&self) -> Result<PathBuf> {
    let interp_rel = self.arch.pt_interp.strip_prefix('/').unwrap_or(self.arch.pt_interp);
    let path_candidate = self.root.join(interp_rel);
    path_candidate
      .canonicalize()
      .map_err(|e| anyhow!("canonicalize {}: {}", path_candidate.display(), e))
  }

  /// The rootfs-tree loader destination: tries the canonical loader name and each
  /// alias, resolving each within the root's own symlinks, and returns the first
  /// that ends at a real file. No real loader file for this architecture is an
  /// error, since there would be nothing for the override to replace.
  fn ld_linux_confined(&self) -> Result<PathBuf> {
    let candidates = std::iter::once(self.arch.pt_interp).chain(self.arch.ld_linux_aliases.iter().copied());
    for candidate in candidates {
      let resolved = self.canonicalize_in_root(Path::new(candidate));
      let outer = self.root.join(resolved.strip_prefix("/").unwrap_or(&resolved));
      if outer.is_file() {
        return Ok(resolved);
      }
    }
    Err(anyhow!(
      "no ld-linux file in rootfs {} for {}: tried {} and {} alias(es)",
      self.root.display(),
      self.arch.tuple,
      self.arch.pt_interp,
      self.arch.ld_linux_aliases.len(),
    ))
  }

  /// Resolves a path to its true destination as the program inside the root would
  /// see it: the root is treated as the top, so an absolute link inside the root
  /// leads back to the root's own top and never escapes to the host. This locates
  /// the loader destination honestly inside the root's symlinks — a naive
  /// outer-filesystem resolution would chase an absolute link out of the root and
  /// name a file the program never reaches — and the alias-preservation pass
  /// resolves rootfs alias links through it under the same rule. Link-following
  /// is bounded so a cycle can't trap the trace; it settles for the best place
  /// reached.
  pub(crate) fn canonicalize_in_root(&self, target: &Path) -> PathBuf {
    let mut remaining: VecDeque<OsString> = Self::path_components(target).into();
    let mut resolved = PathBuf::from("/");
    for _ in 0..256 {
      let Some(part) = remaining.pop_front() else {
        return resolved;
      };
      if part == OsString::from("..") {
        resolved.pop();
        continue;
      }
      let next = resolved.join(&part);
      let outer_next = self.root.join(next.strip_prefix("/").unwrap_or(&next));
      let link = fs::symlink_metadata(&outer_next)
        .ok()
        .filter(|meta| meta.file_type().is_symlink())
        .and_then(|_| fs::read_link(&outer_next).ok());
      let Some(link) = link else {
        // Not a link (or an unreadable one): the step stands as walked.
        resolved = next;
        continue;
      };
      Self::link_splice(&mut remaining, &mut resolved, &link);
    }
    resolved
  }

  /// A path reduced to the queue the in-root trace walks: its normal components
  /// and parent-dir steps in order, with root markers and current-dir dots
  /// dropped, since the trace re-anchors at the root's top itself. Both the
  /// initial target and every link body are folded through this one routine, so
  /// they can't be read differently.
  fn path_components(path: &Path) -> Vec<OsString> {
    let mut components: Vec<OsString> = Vec::new();
    for c in path.components() {
      match c {
        Component::Normal(s) => components.push(s.to_owned()),
        Component::ParentDir => components.push(OsString::from("..")),
        _ => {}
      }
    }
    components
  }

  /// Splices one link body into the trace. An absolute link restarts resolution
  /// at the root's top — the rule that keeps a confined trace from escaping to the
  /// host — and the link's own steps are queued ahead of whatever remained of the
  /// original path, so they're walked next as the loader would.
  fn link_splice(remaining: &mut VecDeque<OsString>, resolved: &mut PathBuf, link: &Path) {
    if link.is_absolute() {
      *resolved = PathBuf::from("/");
    }
    for part in Self::path_components(link).into_iter().rev() {
      remaining.push_front(part);
    }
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

  #[test]
  fn host_ld_linux_resolves_when_present() {
    let Some(arch) = amd64() else { return };
    // The host loader is at the architecture's canonical interp path; resolve it
    // through the host tree exactly as the matched-pair logic does.
    let interp_rel = arch.pt_interp.strip_prefix('/').unwrap_or(arch.pt_interp);
    if !Path::new("/").join(interp_rel).exists() {
      return;
    }
    assert!(Tree::host(arch, Path::new("/")).ld_linux().is_ok());
  }

  #[test]
  fn lib_names_matching_expands_a_glob_with_the_arch_check() {
    let Some(arch) = amd64() else { return };
    if !Path::new("/bin/true").exists() {
      return;
    }
    let Ok(dir) = tempfile::tempdir() else { return };
    let path_dir = dir.path().join(arch.search_dirs[0]);
    std::fs::create_dir_all(&path_dir).unwrap();
    for name in ["libnvidia-glvkspirv.so.0", "libnvidia-ml.so.1", "libGLX_nvidia.so.0"] {
      std::fs::copy("/bin/true", path_dir.join(name)).unwrap();
    }

    let pattern = glob::Pattern::new("*libnvidia*").unwrap();
    let names = Tree::host(arch, dir.path()).lib_names_matching(&pattern);

    assert_eq!(names, vec!["libnvidia-glvkspirv.so.0", "libnvidia-ml.so.1"]);
  }
}
