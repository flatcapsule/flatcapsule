//! Places the captured GBM backends where libgbm's loader looks, and states
//! the mounts that put them there.
//!
//! libgbm dlopens its backend from a directory compiled in per distribution.
//! The backend name starts with `<drm-name>_gbm.so` for the device's kernel
//! driver and then falls back to `dri_gbm.so`. The captured backends then
//! gather into a `gbm/` subdirectory and appear at every directory a host build
//! might search.

use std::fs;

use anyhow::{Context, Result, anyhow};

use crate::arch::Arch;
use crate::env::Env;
use crate::manifest::{Bind, BindKind};
use crate::outcome::CapturePool;

/// The subdirectory beneath each architecture's captured-library directory that
/// receives the captured backends.
const PATH_DIR_BACKENDS: &str = "gbm";

/// The suffix marking a captured soname as a GBM backend, the shape libgbm
/// itself uses to construct backend names.
const SONAME_SUFFIX: &str = "_gbm.so";

/// Gathers the captured GBM backends into each architecture's `gbm/`
/// subdirectory and states the mounts that make libgbm find them.
pub struct Relocation<'e> {
  /// The run's shared context with no writes, which locates the output tree.
  /// Borrowed because this step neither outlives the run nor changes it.
  env: &'e Env,
}

impl<'e> Relocation<'e> {
  /// Binds the one piece of context the arrangement needs, touching no output
  /// until `run`.
  pub fn new(env: &'e Env) -> Self {
    Self { env }
  }

  /// Runs the arrangement and returns one mount per architecture that took at
  /// least one backend, destined for that architecture's alias directories.
  ///
  /// A backend must version-match the libgbm that dlopens it, so the step keeps
  /// an architecture's backends when the capture took its `libgbm.so.1` from
  /// the host. Otherwise it removes the captured backend links. Safe to repeat.
  pub fn run(&self, captured: &CapturePool) -> Result<Vec<Bind>> {
    let mut binds: Vec<Bind> = Vec::new();
    for arch in &captured.archs {
      let path_dir_lib_arch = self.env.path_dir_out.join(&arch.path_dir_lib);
      let libgbm_was_captured = path_dir_lib_arch.join("libgbm.so.1").symlink_metadata().is_ok();
      let mut count_relocated: usize = 0;
      for soname in &captured.sonames {
        if !soname.ends_with(SONAME_SUFFIX) {
          continue;
        }
        let path_link_src = path_dir_lib_arch.join(soname);
        if path_link_src.symlink_metadata().is_err() {
          // The backend started as a seed but didn't resolve on this arch (e.g.
          // a multilib host where 32-bit backends never got installed). Skip it
          // without comment, matching the walker's tolerance for missing seeds.
          continue;
        }
        if !libgbm_was_captured {
          fs::remove_file(&path_link_src)
            .with_context(|| format!("removing backend for uncaptured libgbm: {}", path_link_src.display()))?;
          continue;
        }
        let path_dir_dest = path_dir_lib_arch.join(PATH_DIR_BACKENDS);
        fs::create_dir_all(&path_dir_dest).with_context(|| format!("creating {}", path_dir_dest.display()))?;
        let path_link_dst = path_dir_dest.join(soname);
        // Idempotent: remove any pre-existing destination from a previous run.
        let _ = fs::remove_file(&path_link_dst);
        fs::rename(&path_link_src, &path_link_dst)
          .with_context(|| format!("relocating {} → {}", path_link_src.display(), path_link_dst.display()))?;
        count_relocated += 1;
      }
      if count_relocated == 0 {
        continue;
      }
      let arch_ref = Arch::by_tuple(&arch.tuple)
        .ok_or_else(|| anyhow!("captured entry names unknown architecture tuple '{}'", arch.tuple))?;
      binds.push(Bind {
        kind: BindKind::Gpu,
        path_rel_src: format!("{}/{}", arch.path_dir_lib, PATH_DIR_BACKENDS),
        paths_dst: arch_ref
          .gbm_backend_dirs_aliases
          .iter()
          .map(|s| s.to_string())
          .collect(),
      });
    }
    Ok(binds)
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::manifest::EntryManifest;
  use tempfile::TempDir;

  /// A pool holding one x86_64 entry and the given captured sonames, the shape
  /// the resolver hands the arrangement after capture.
  fn pool_with(sonames: &[&str]) -> CapturePool {
    let mut pool = CapturePool::new();
    pool.archs.push(EntryManifest {
      tuple: "x86_64-linux-gnu".to_string(),
      path_dir_lib: "lib/x86_64-linux-gnu".to_string(),
      path_file_ld_linux_override: None,
      path_file_pt_interp: "/lib64/ld-linux-x86-64.so.2".to_string(),
      paths_file_pt_interp_aliases: Vec::new(),
      path_file_pt_interp_canonical: None,
    });
    pool.sonames.extend(sonames.iter().map(|s| s.to_string()));
    pool
  }

  /// Lay a captured-library dir with the link names from `names`.
  fn lay_links(tmp: &TempDir, names: &[&str]) {
    let dir = tmp.path().join("lib/x86_64-linux-gnu");
    fs::create_dir_all(&dir).unwrap();
    for name in names {
      fs::write(dir.join(name), b"stub").unwrap();
    }
  }

  #[test]
  fn relocates_backends_and_emits_the_arch_bind_when_libgbm_was_taken() {
    let tmp = TempDir::new().expect("tempdir");
    lay_links(&tmp, &["libgbm.so.1", "dri_gbm.so"]);
    let env = Env::from_paths(tmp.path(), tmp.path(), "/run/host", tmp.path()).unwrap();
    let binds = Relocation::new(&env)
      .run(&pool_with(&["libgbm.so.1", "dri_gbm.so"]))
      .expect("relocation");
    assert_eq!(binds.len(), 1, "one arch with backends must emit one bind");
    assert_eq!(binds[0].kind, BindKind::Gpu);
    assert_eq!(binds[0].path_rel_src, "lib/x86_64-linux-gnu/gbm");
    assert_eq!(
      binds[0].paths_dst,
      vec![
        "/usr/lib/x86_64-linux-gnu/gbm".to_string(),
        "/usr/lib/gbm".to_string(),
        "/usr/lib64/gbm".to_string()
      ]
    );
    assert!(
      tmp.path().join("lib/x86_64-linux-gnu/gbm/dri_gbm.so").exists(),
      "backend must have moved into the gbm/ subdirectory"
    );
    assert!(
      !tmp.path().join("lib/x86_64-linux-gnu/dri_gbm.so").exists(),
      "backend must no longer sit in the flat library directory"
    );
  }

  #[test]
  fn removes_backends_and_emits_nothing_when_libgbm_was_not_taken() {
    let tmp = TempDir::new().expect("tempdir");
    lay_links(&tmp, &["dri_gbm.so"]);
    let env = Env::from_paths(tmp.path(), tmp.path(), "/run/host", tmp.path()).unwrap();
    let binds = Relocation::new(&env)
      .run(&pool_with(&["dri_gbm.so"]))
      .expect("relocation");
    assert!(binds.is_empty(), "no libgbm taken → no backend may ship");
    assert!(!tmp.path().join("lib/x86_64-linux-gnu/dri_gbm.so").exists(), "the stray backend link must be removed");
    assert!(!tmp.path().join("lib/x86_64-linux-gnu/gbm").exists(), "no gbm/ subdirectory may be created");
  }

  #[test]
  fn emits_nothing_when_no_backend_was_captured() {
    let tmp = TempDir::new().expect("tempdir");
    lay_links(&tmp, &["libgbm.so.1"]);
    let env = Env::from_paths(tmp.path(), tmp.path(), "/run/host", tmp.path()).unwrap();
    let binds = Relocation::new(&env)
      .run(&pool_with(&["libgbm.so.1"]))
      .expect("relocation");
    assert!(binds.is_empty(), "a host without backend files (Mesa < 24.3) emits nothing");
  }
}
