//! Preserves the rootfs library names orphaned by the loader override.
//!
//! When the capture takes the host C library, the consumer overrides the
//! rootfs's program loader with the host's, a matched pair. That swap replaces
//! the loader's compiled-in search directories with the host distribution's,
//! which need not match the rootfs's layout. A Debian rootfs keeps its libraries
//! in /usr/lib/x86_64-linux-gnu, while an Arch host's loader searches /usr/lib.
//! Most names survive the swap anyway, since whatever the rootfs's ld.so.cache
//! serves resolves identically under either loader. What the cache does not
//! serve resolved, before the swap, through the rootfs loader's compiled-in
//! directories alone, and after it, through nothing, so the program dies before
//! its entry point on a library that sits in the rootfs the whole time. Such
//! orphans take recognizable shapes, such as an alias symlink whose name
//! ldconfig refuses to index (libsndio.so.7.0 → libsndio.so.7.2 with soname
//! libsndio.so.7), or an alternatives-style link a post-install script creates
//! after the cache build (liblapack.so.3 → lapack/liblapack.so.3).
//!
//! This pass re-homes those names. The rootfs's own cache file provides the
//! ground truth of what the cache serves. Every versioned library name present
//! in a search directory but absent from the cache goes into the
//! captured-library directory, the one directory the consumer already puts on
//! the loader's search path, as a symlink to the name's own rootfs path, so it
//! resolves to the same file the rootfs loader would have delivered. Names an
//! emitted capture link already claims yield to the host's copy while the program
//! loader's own names yield to the override that handles them.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::PathBuf;

use anyhow::{Context, Result};

use crate::env::ArchEnv;
use crate::ldcache::LdCache;

/// Carries out the alias-preservation pass for one architecture, scanning the
/// rootfs library directories against the rootfs's loader cache and emitting into
/// the captured-library directory a link for each name the loader override
/// otherwise drops. Runs after the capture proper, so an existing link under a
/// name means the capture took the host's copy and the name yields to it. Bound
/// to one architecture's run context, alive for one pass.
pub(crate) struct AliasPreserver<'e> {
  /// The per-architecture context the pass draws on, which records the rootfs,
  /// the architecture whose search directories and cache flags apply, and the
  /// captured-library directory that receives the links.
  env: ArchEnv<'e>,
  /// What the rootfs's loader cache serves, the ground truth that judges a
  /// candidate name. Read once when the pass starts. An absent or invalid cache
  /// reads as empty, which errs toward preserving (see `ldcache`).
  cache: LdCache,
}

impl<'e> AliasPreserver<'e> {
  /// Pairs the pass with its architecture context and reads the rootfs's loader
  /// cache. It resolves the cache path within the rootfs's own symlinks, the same
  /// way the sandboxed loader will resolve it. No output goes out until `run`.
  /// The captured-library directory already exists, created when the capture
  /// pass began.
  pub(crate) fn new(env: ArchEnv<'e>) -> Self {
    let resolved = env
      .rootfs_tree()
      .canonicalize_in_root(&PathBuf::from("/etc/ld.so.cache"));
    let path_file_cache = env
      .env
      .path_dir_rootfs
      .join(resolved.strip_prefix("/").unwrap_or(&resolved));
    Self {
      env,
      cache: LdCache::read(&path_file_cache),
    }
  }

  /// Scans every rootfs library search directory in the architecture's priority
  /// order and emits one link per orphaned name. Returns the names preserved, in
  /// emission order. The pass skips directories the rootfs lacks as normal, and
  /// the usr-merge duplicates (lib/… mirroring usr/lib/…) collapse on their own,
  /// since the second occurrence of a name finds the first's link already in
  /// place.
  pub(crate) fn run(&self) -> Result<Vec<String>> {
    let mut preserved = Vec::new();
    for dir_search in self.env.arch.search_dirs {
      self.preserve_dir(dir_search, &mut preserved)?;
    }
    Ok(preserved)
  }

  /// Scans one search directory and emits the orphaned names it holds. Versioned
  /// symlink names supply the candidates. An unversioned `libfoo.so` dev link
  /// carries a build-time name that no ELF section references, and a regular
  /// file's own filename carries no name that any ELF section records, since a
  /// NEEDED entry carries a soname and sonames past and present materialize in a
  /// search directory as symlinks. The pass takes entries in name order so a run
  /// stays deterministic regardless of readdir order.
  fn preserve_dir(&self, dir_search: &str, preserved: &mut Vec<String>) -> Result<()> {
    let path_dir = self.env.env.path_dir_rootfs.join(dir_search);
    let Ok(entries) = fs::read_dir(&path_dir) else {
      // The pass treats a rootfs without this search directory as normal.
      return Ok(());
    };
    let mut names: Vec<String> = entries
      .flatten()
      .filter(|e| e.file_type().map(|t| t.is_symlink()).unwrap_or(false))
      .filter_map(|e| e.file_name().into_string().ok())
      .filter(|n| n.contains(".so."))
      .collect();
    names.sort();
    for name in names {
      if self.preserve_name(dir_search, &name)? {
        preserved.push(name);
      }
    }
    Ok(())
  }

  /// Judges one candidate name and emits its link when the name needs re-homing.
  /// The tests run in order. A name the rootfs's cache serves for this
  /// architecture resolves under either loader. The program loader's own names
  /// belong to the matched-pair override rather than the library tree. A name
  /// that resolves to nothing names nothing this architecture's loader would
  /// load, and neither does a name that resolves to a file of another
  /// architecture. A name already present in the
  /// captured-library directory belongs to the host copy emitted for it. What
  /// survives names a library that nothing but the rootfs loader's compiled-in
  /// directories could resolve, since the link emitted points at the name's own
  /// rootfs path and the sandbox then resolves it to the same file the rootfs
  /// loader would have found. Returns whether it emitted a link.
  fn preserve_name(&self, dir_search: &str, name: &str) -> Result<bool> {
    if self.cache.serves(name, self.env.arch.ld_cache_flags) {
      return Ok(false);
    }
    if self.env.arch.is_runtime_linker(name) {
      return Ok(false);
    }
    let path_name_in_root = PathBuf::from(format!("/{dir_search}/{name}"));
    let resolved = self.env.rootfs_tree().canonicalize_in_root(&path_name_in_root);
    let path_file_real = self
      .env
      .env
      .path_dir_rootfs
      .join(resolved.strip_prefix("/").unwrap_or(&resolved));
    if !path_file_real.is_file() || !self.env.arch.matches_elf(&path_file_real) {
      return Ok(false);
    }
    let path_link = self.env.path_dir_out_lib().join(name);
    if fs::symlink_metadata(&path_link).is_ok() {
      return Ok(false);
    }
    symlink(&path_name_in_root, &path_link).with_context(|| format!("symlinking {}", path_link.display()))?;
    Ok(true)
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::path::Path;

  use crate::env::Env;
  use crate::ldcache::tests::cache_bytes;

  /// A real host library to stand in for rootfs files, present on any reasonable
  /// test host, ELF-marked for x86_64.
  fn path_host_libz() -> Option<&'static Path> {
    [
      "/lib/x86_64-linux-gnu/libz.so.1",
      "/usr/lib/x86_64-linux-gnu/libz.so.1",
      "/usr/lib/libz.so.1",
    ]
    .into_iter()
    .map(Path::new)
    .find(|p| p.exists())
  }

  /// Builds a rootfs holding real examples of both orphan shapes beside the
  /// names the cache serves. It includes a real library file with its soname link
  /// (cached), an alias link the cache refuses (the libsndio.so.7.0 shape), an
  /// alternatives-style link within a non-searched subdirectory whose name the
  /// cache missed (the liblapack.so.3 shape), a dev link, and a dangling link.
  /// The written cache file serves the soname alone.
  fn fixture() -> Option<(tempfile::TempDir, tempfile::TempDir, &'static crate::arch::Arch)> {
    let libz = path_host_libz()?;
    let arch = crate::arch::Arch::by_tuple("x86_64-linux-gnu")?;
    let rootfs = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let dir_lib = rootfs.path().join("usr/lib/x86_64-linux-gnu");
    fs::create_dir_all(&dir_lib).unwrap();
    // The real file under a versioned name, and the cached soname link.
    fs::copy(libz, dir_lib.join("libz.so.1.2.99")).unwrap();
    symlink("libz.so.1.2.99", dir_lib.join("libz.so.1")).unwrap();
    // Alias link: a name ldconfig refuses to index.
    symlink("libz.so.1.2.99", dir_lib.join("libz.so.1.0")).unwrap();
    // Alternatives-style link whose real file sits in a non-searched
    // subdirectory and whose link appears after the cache build, so the cache
    // lacks the name.
    let dir_alt = dir_lib.join("lapack");
    fs::create_dir_all(&dir_alt).unwrap();
    fs::copy(libz, dir_alt.join("libalt.so.3")).unwrap();
    symlink("lapack/libalt.so.3", dir_lib.join("libalt.so.3")).unwrap();
    // Dev link: unversioned name, never referenced by an ELF section.
    symlink("libz.so.1.2.99", dir_lib.join("libz.so")).unwrap();
    // Dangling link: resolves to nothing, names nothing loadable.
    symlink("libgone.so.9.9", dir_lib.join("libgone.so.9")).unwrap();
    // The rootfs cache serves the soname link's name and nothing else.
    fs::create_dir_all(rootfs.path().join("etc")).unwrap();
    fs::write(rootfs.path().join("etc/ld.so.cache"), cache_bytes(&[(arch.ld_cache_flags, "libz.so.1")])).unwrap();
    Some((rootfs, out, arch))
  }

  #[test]
  fn preserves_exactly_the_names_the_cache_does_not_serve() {
    let Some((rootfs, out, arch)) = fixture() else { return };
    let env = Env::from_paths(rootfs.path(), rootfs.path(), "/run/host", out.path()).unwrap();
    let env_arch = env.narrow(arch);
    fs::create_dir_all(env_arch.path_dir_out_lib()).unwrap();

    let preserved = AliasPreserver::new(env_arch).run().unwrap();

    // The pass preserves both orphan shapes and leaves the cached soname link
    // and the dev link alone.
    assert_eq!(preserved, vec!["libalt.so.3".to_string(), "libz.so.1.0".to_string()]);
    let target = fs::read_link(env_arch.path_dir_out_lib().join("libz.so.1.0")).unwrap();
    assert_eq!(target, PathBuf::from("/usr/lib/x86_64-linux-gnu/libz.so.1.0"));
    let target = fs::read_link(env_arch.path_dir_out_lib().join("libalt.so.3")).unwrap();
    assert_eq!(target, PathBuf::from("/usr/lib/x86_64-linux-gnu/libalt.so.3"));
    assert!(fs::symlink_metadata(env_arch.path_dir_out_lib().join("libz.so.1")).is_err());
    assert!(fs::symlink_metadata(env_arch.path_dir_out_lib().join("libz.so")).is_err());
    assert!(fs::symlink_metadata(env_arch.path_dir_out_lib().join("libgone.so.9")).is_err());
  }

  #[test]
  fn captured_name_is_left_to_the_host_copy() {
    let Some((rootfs, out, arch)) = fixture() else { return };
    let env = Env::from_paths(rootfs.path(), rootfs.path(), "/run/host", out.path()).unwrap();
    let env_arch = env.narrow(arch);
    fs::create_dir_all(env_arch.path_dir_out_lib()).unwrap();
    // A capture link already holds one orphaned name: the pass must yield to it.
    symlink("/run/host/usr/lib/libz.so.1.0", env_arch.path_dir_out_lib().join("libz.so.1.0")).unwrap();

    let preserved = AliasPreserver::new(env_arch).run().unwrap();

    assert_eq!(preserved, vec!["libalt.so.3".to_string()]);
    let target = fs::read_link(env_arch.path_dir_out_lib().join("libz.so.1.0")).unwrap();
    assert_eq!(target, PathBuf::from("/run/host/usr/lib/libz.so.1.0"));
  }

  #[test]
  fn rootfs_without_cache_preserves_disk_names() {
    // With no cache at all, nothing gets served, so the pass preserves every
    // resolvable versioned name on disk, and the loader itself would have no
    // cache either.
    let Some((rootfs, out, arch)) = fixture() else { return };
    fs::remove_file(rootfs.path().join("etc/ld.so.cache")).unwrap();
    let env = Env::from_paths(rootfs.path(), rootfs.path(), "/run/host", out.path()).unwrap();
    let env_arch = env.narrow(arch);
    fs::create_dir_all(env_arch.path_dir_out_lib()).unwrap();

    let preserved = AliasPreserver::new(env_arch).run().unwrap();

    assert_eq!(
      preserved,
      vec![
        "libalt.so.3".to_string(),
        "libz.so.1".to_string(),
        "libz.so.1.0".to_string()
      ]
    );
  }

  #[test]
  fn rootfs_without_search_dirs_preserves_nothing() {
    let Some(arch) = crate::arch::Arch::by_tuple("x86_64-linux-gnu") else {
      return;
    };
    let rootfs = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let env = Env::from_paths(rootfs.path(), rootfs.path(), "/run/host", out.path()).unwrap();
    let env_arch = env.narrow(arch);
    fs::create_dir_all(env_arch.path_dir_out_lib()).unwrap();

    let preserved = AliasPreserver::new(env_arch).run().unwrap();

    assert!(preserved.is_empty());
  }
}
