//! Shared, read-only context for one capture run: the host root being captured
//! from, the bundled rootfs being compared against, the sandbox-side prefix the
//! host will be mounted at, and the output directory. These four are validated
//! once at the start and never change, so every step reads them from here
//! instead of passing the same paths around.
//!
//! Two forms live here. Cross-architecture steps (the Vulkan ICD rewrite, the
//! audio post-walk) use the context as-is. Per-architecture steps (discovery,
//! capture, loader resolution) use `ArchEnv`, the same context narrowed to one
//! architecture, so holding an `ArchEnv` is itself proof an architecture is in
//! scope.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::arch::Arch;
use crate::tree::Tree;

/// The validated, read-only facts of one capture run: where the host root is,
/// where the bundled rootfs is, where output is written, and the sandbox-side
/// prefix the host will be mounted at. Nothing here changes during a run, so
/// every step can share it. It names no architecture; per-architecture steps
/// reach it through `ArchEnv`.
pub struct Env {
  /// The bundled rootfs. Each host library is compared against its counterpart
  /// here — the version, symbols, and loader the sandboxed program was linked
  /// for. Read only: to find which architectures the rootfs runs, to compare
  /// libraries, and to locate the bundled loader.
  pub path_dir_rootfs: PathBuf,
  /// The host root: the source of the captured driver and audio userspace. Read
  /// to resolve each soname to a file, compare against the bundled libraries,
  /// scan for the Vulkan ICD manifests, and mirror the audio data trees.
  /// Usually the real system root, but can point elsewhere to test against a
  /// stand-in tree. Read only.
  pub path_dir_host: PathBuf,
  /// The path inside the sandbox where the host filesystem will be mounted.
  /// flatcapsule writes the symlinks now, but they are followed later inside the
  /// sandbox, where the host appears under this prefix rather than at its real
  /// root — so every captured-library and mirrored-data link target is the host
  /// path with this prepended. Held absolute with no trailing slash so composed
  /// link targets are well-formed.
  pub host_prefix: String,
  /// Where the run writes everything: the per-architecture captured-library
  /// link trees, the rewritten Vulkan ICD manifests, the relocated audio
  /// plugins and mirrored data, and the manifest tying them together. The only
  /// place flatcapsule writes; created when the context is built.
  pub path_dir_out: PathBuf,
}

impl Env {
  /// Validates the raw command-line paths into an `Env`. The host and rootfs
  /// must exist, since every later step reads them and a missing one is better
  /// caught here than midway through a walk. The sandbox-side prefix must be
  /// absolute and is trimmed of a trailing slash, then rejected if empty,
  /// because it is the base of every link target and a malformed one would
  /// produce links that resolve nowhere. The output directory is created.
  pub fn from_paths(
    path_dir_rootfs: &Path,
    path_dir_host: &Path,
    host_prefix: &str,
    path_dir_out: &Path,
  ) -> Result<Self> {
    if !path_dir_rootfs.exists() {
      bail!("rootfs not found: {}", path_dir_rootfs.display());
    }
    if !path_dir_host.exists() {
      bail!("host root not found: {}", path_dir_host.display());
    }
    if !Path::new(host_prefix).is_absolute() {
      bail!("--host-prefix must be absolute: '{}'", host_prefix);
    }
    let host_prefix = host_prefix.trim_end_matches('/');
    if host_prefix.is_empty() {
      bail!("--host-prefix must be non-empty after stripping trailing slashes");
    }
    fs::create_dir_all(path_dir_out).with_context(|| format!("creating {}", path_dir_out.display()))?;
    Ok(Self {
      path_dir_rootfs: path_dir_rootfs.to_path_buf(),
      path_dir_host: path_dir_host.to_path_buf(),
      host_prefix: host_prefix.to_string(),
      path_dir_out: path_dir_out.to_path_buf(),
    })
  }

  /// Returns a view of this context paired with one architecture. Only the
  /// discovery, capture, and loader steps are architecture-specific; rather than
  /// thread the architecture through every call, they hold an `ArchEnv`. The
  /// view borrows the context, so per-architecture work never bleeds across
  /// architectures, and handing one out costs nothing.
  pub fn narrow(&self, arch: &'static Arch) -> ArchEnv<'_> {
    ArchEnv { env: self, arch }
  }

  /// Where a host file will appear from inside the sandbox: its host path
  /// re-rooted under `host_prefix`. Every emitted link target and mirrored-tree
  /// prefix is built from this, so it lives next to the no-trailing-slash
  /// guarantee it relies on. Accepts host-absolute or host-relative paths
  /// alike; either way the result is the same.
  pub fn target_in_sandbox(&self, path_host: &Path) -> String {
    let rel = path_host.to_string_lossy();
    format!("{}/{}", self.host_prefix, rel.trim_start_matches('/'))
  }
}

/// The run context as one architecture's steps see it: the shared, read-only
/// context paired with the architecture in scope. The per-architecture work —
/// the dependency walk, the capture, the matched-pair loader resolution — holds
/// one of these instead of the bare context, so a step that has it always has
/// an architecture. A cheap borrow of the context plus a pointer to fixed
/// reference data, copied freely, alive for one architecture's pass.
#[derive(Clone, Copy)]
pub struct ArchEnv<'e> {
  /// The shared run context this view narrows; every coordinate a
  /// per-architecture step needs is reached through it.
  pub env: &'e Env,
  /// The architecture in scope: whose libraries are discovered, compared, and
  /// captured.
  pub arch: &'static Arch,
}

impl<'e> ArchEnv<'e> {
  /// Where this architecture's captured libraries go within the output. Each
  /// architecture keeps its own dir (named by tuple) so a multiarch result keeps
  /// the 32-bit and 64-bit copies of a library apart, each where the matching
  /// loader looks. The capture step creates the link tree here.
  pub fn path_dir_out_lib(&self) -> PathBuf {
    self.env.path_dir_out.join(format!("lib/{}", self.arch.tuple))
  }

  /// A view of the host filesystem scoped to this architecture, for resolving
  /// sonames and the host loader. Lets the discovery walk and the loader
  /// resolution reach the host without restating where it lives or which
  /// architecture is in scope.
  pub fn host_tree(&self) -> Tree<'e> {
    Tree::host(self.arch, &self.env.path_dir_host)
  }

  /// A view of the bundled rootfs scoped to this architecture, for finding a
  /// library's bundled counterpart and the loader-override destination. The
  /// rootfs counterpart to [`host_tree`](Self::host_tree); confines symlink
  /// resolution to the root, as a program running inside it would.
  pub fn rootfs_tree(&self) -> Tree<'e> {
    Tree::rootfs(self.arch, &self.env.path_dir_rootfs)
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn host_prefix_trailing_slash_stripped() {
    let tmp = tempfile::tempdir().unwrap();
    let env = Env::from_paths(tmp.path(), tmp.path(), "/run/host/", tmp.path()).unwrap();
    assert_eq!(env.host_prefix, "/run/host");
  }

  #[test]
  fn host_prefix_empty_after_strip_is_error() {
    let tmp = tempfile::tempdir().unwrap();
    assert!(Env::from_paths(tmp.path(), tmp.path(), "/", tmp.path()).is_err());
  }

  #[test]
  fn host_prefix_not_absolute_is_error() {
    let tmp = tempfile::tempdir().unwrap();
    assert!(Env::from_paths(tmp.path(), tmp.path(), "run/host", tmp.path()).is_err());
  }

  #[test]
  fn target_in_sandbox_rebases_absolute_and_relative_alike() {
    let tmp = tempfile::tempdir().unwrap();
    let env = Env::from_paths(tmp.path(), tmp.path(), "/run/host", tmp.path()).unwrap();
    // An absolute host path concatenates under the prefix unchanged.
    assert_eq!(
      env.target_in_sandbox(Path::new("/usr/lib/x86_64-linux-gnu/libGL.so.1")),
      "/run/host/usr/lib/x86_64-linux-gnu/libGL.so.1"
    );
    // A host-relative path joins with exactly one separator.
    assert_eq!(env.target_in_sandbox(Path::new("usr/share/alsa")), "/run/host/usr/share/alsa");
  }

  #[test]
  fn narrow_produces_valid_path_dir_out_lib() {
    let tmp = tempfile::tempdir().unwrap();
    let env = Env::from_paths(tmp.path(), tmp.path(), "/run/host", tmp.path()).unwrap();
    let arch = crate::arch::Arch::by_tuple("x86_64-linux-gnu").unwrap();
    let env_arch = env.narrow(arch);
    assert!(env_arch.path_dir_out_lib().ends_with("lib/x86_64-linux-gnu"));
  }
}
