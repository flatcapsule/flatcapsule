//! Resolves a library name or program loader to a concrete file within one
//! filesystem tree.
//!
//! Resolution depends on a specific architecture within a specific tree, not on
//! the architecture alone. The same architecture resolves a soname to a different
//! file in the host tree than in the bundled rootfs, and the two trees follow
//! symlinks under different rules. Host-tree links lead out into the real
//! filesystem. Rootfs links must stay within the root, since once that root takes
//! its place an absolute link points back at the root's own top and never out to
//! the host.
//!
//! A `Tree` pairs an architecture with a root, and records the one extra fact the
//! two trees disagree on, whether links stay confined. The static architecture
//! facts stay on `Arch`, and walking a real directory with them lives here. The
//! dependency walk, the capture, and the inspection probe all resolve through a
//! `Tree` instead of threading a root path and an architecture around.

use std::collections::{BTreeSet, VecDeque};
use std::ffi::OsString;
use std::fs;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, anyhow};

use crate::arch::Arch;

/// One architecture viewed through one filesystem tree, the pairing every
/// soname-to-file and loader resolution concerns. Borrows the architecture's
/// static facts and the root it resolves within, and remembers the one point
/// where the host and rootfs trees differ, whether a symlink leads out into the
/// real filesystem or stays confined to the root. Holds no other state and lives
/// for one resolution at a time, so callers build one where they need it and
/// discard it.
pub struct Tree<'a> {
  arch: &'static Arch,
  root: &'a Path,
  /// Whether symlinks resolve within the root rather than out into the real
  /// filesystem. The host tree follows links as the running system does, while
  /// the rootfs tree confines them, since an absolute link inside a root destined
  /// for `/` must lead back to the root's own top and never to the surrounding
  /// host.
  confine_links: bool,
}

impl<'a> Tree<'a> {
  /// A view of the host filesystem for one architecture, where symlinks resolve
  /// out into the real filesystem as the running system follows them. The tree
  /// the dependency walk and the inspection probe search, and the one against
  /// which the host loader resolves.
  pub fn host(arch: &'static Arch, root: &'a Path) -> Self {
    Tree {
      arch,
      root,
      confine_links: false,
    }
  }

  /// A view of the bundled rootfs for one architecture, where symlinks stay
  /// confined to the root. The tree the capture searches for a library's bundled
  /// counterpart, and the one that holds the loader-override destination.
  pub fn rootfs(arch: &'static Arch, root: &'a Path) -> Self {
    Tree {
      arch,
      root,
      confine_links: true,
    }
  }

  /// The architecture this tree resolves for, exposed so a result built over the
  /// tree need not hold a separate copy.
  pub fn arch(&self) -> &'static Arch {
    self.arch
  }

  /// Resolves a bare library name to the real file it stands for beneath this
  /// tree's root. The dependency walk uses it to follow one library to the next,
  /// and the capture uses it to find a library's rootfs counterpart. Diagnostics
  /// also use it to report what a host offers. The method tries the
  /// architecture's search locations in priority order and skips a candidate
  /// whose marking names another architecture, even when its name fits, so the
  /// returned file matches this architecture. Returns the file's canonical,
  /// link-free path. A name that matches nothing returns None rather than an
  /// error, since a missing optional dependency needs no special case.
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

  /// Finds the concrete file behind a release-shifting name. The method scans
  /// this architecture's search locations. For each candidate whose name begins
  /// with `prefix` and looks like a shared object, it applies the same
  /// wrong-architecture marking check, so a 64-bit library never passes for the
  /// 32-bit one, and returns the versioned filename found, the concrete thing a
  /// report shows a user. The method skips an unreadable search location the same
  /// way it skips an absent one, since a host that lacks a location needs no
  /// special case. Nothing matching means the library stays absent.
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
  /// `pattern`, sorted. Expands a glob seed into the concrete sonames the walk can
  /// resolve. The method skips a name that fails the architecture check alongside
  /// an unreadable location, treating both like an absent one.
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

  /// Finds this tree's program loader for the architecture. In the host tree, it
  /// returns the concrete file behind the canonical loader name after following
  /// every link on the real filesystem, a plain outer path. The consumer reads
  /// that path while setting up its override. No sandbox view exists at that
  /// point. In the rootfs tree, it returns the place that resolves within the
  /// root's own symlinks, the spot where the host loader belongs in place of the
  /// bundled one. Either way, an unresolvable loader raises an error, since
  /// pairing a captured C library with a missing loader would crash every program
  /// before it starts.
  pub fn ld_linux(&self) -> Result<PathBuf> {
    if self.confine_links {
      self.ld_linux_confined()
    } else {
      self.ld_linux_real()
    }
  }

  /// Resolves the host-tree loader to the concrete file behind the canonical
  /// loader name, canonicalized on the real filesystem.
  fn ld_linux_real(&self) -> Result<PathBuf> {
    let interp_rel = self.arch.pt_interp.strip_prefix('/').unwrap_or(self.arch.pt_interp);
    let path_candidate = self.root.join(interp_rel);
    path_candidate
      .canonicalize()
      .map_err(|e| anyhow!("canonicalize {}: {}", path_candidate.display(), e))
  }

  /// Resolves the rootfs-tree loader destination. The method tries the canonical
  /// loader name and each alias. It resolves each within the root's own symlinks
  /// and returns the first that ends at a real file. A missing real loader file
  /// for this architecture raises an error, since the override would have nothing
  /// to replace.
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
  /// see it. The method treats the root as the top. An absolute link inside the
  /// root leads back to the root's own top and never escapes to the host. This
  /// locates the loader destination within the root's symlinks. A naive
  /// outer-filesystem resolution would chase an absolute link out of the root and
  /// name a file the program never reaches. The alias-preservation pass resolves
  /// rootfs alias links through it under the same rule. Link-following stays
  /// bounded so a cycle cannot trap the trace, which settles for the best place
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

  /// Reduces a path to the queue the in-root trace walks. The queue holds the
  /// normal components and parent-dir steps in order, with root markers and
  /// current-dir dots dropped, since the trace re-anchors at the root's top
  /// itself. The initial target and every link body both pass through this one
  /// routine, so they cannot differ in interpretation.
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

  /// Splices one link body into the trace. An absolute link restarts resolution at
  /// the root's top, the rule that keeps a confined trace from escaping to the
  /// host. The link's own steps join the queue ahead of whatever remains of the
  /// original path, so they walk next as the loader would.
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
    // libz exists in a standard amd64 search dir on the test host.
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
    // The host loader sits at the architecture's canonical interp path. Resolve it
    // through the host tree as the matched-pair logic does.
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
