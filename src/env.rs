//! Shared, immutable context for one capture run. It holds the host root the
//! capture reads from and the bundled rootfs it compares against. It also holds
//! the sandbox-side prefix where the host will mount, plus the output directory.
//! The code validates these four once at the start, and they never change, so
//! every step reads them from here instead of passing the same paths around.
//!
//! The module holds two forms. Cross-architecture steps (the Vulkan ICD rewrite,
//! the audio post-walk) use the context unchanged. Per-architecture steps (discovery,
//! capture, loader resolution) use `ArchEnv`, the same context narrowed to one
//! architecture, so an `ArchEnv` held by a step proves an architecture sits in
//! scope.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::arch::Arch;
use crate::tree::Tree;

/// The validated, immutable facts of one capture run. They name the host root
/// location and the bundled rootfs location. They also name the output directory
/// and the sandbox-side prefix where the host will mount. Nothing here changes
/// during a run, so every step can share it. The context names no architecture,
/// and per-architecture steps reach it through `ArchEnv`.
pub struct Env {
  /// The bundled rootfs. The capture compares each host library against its
  /// counterpart here, checking the version, symbols, and loader the sandboxed
  /// program linked for. One step reads it to discover the rootfs architectures
  /// and compare libraries. Another reads it to locate the bundled loader.
  pub path_dir_rootfs: PathBuf,
  /// The host root, source of the captured driver and audio userspace. Steps read
  /// it to resolve each soname to a file and to compare against the bundled
  /// libraries. Other steps use it to scan for the Vulkan ICD manifests and to
  /// mirror the audio data trees. Most runs use the real system root, though this
  /// path can point elsewhere to test against a stand-in tree. The run never
  /// writes here.
  pub path_dir_host: PathBuf,
  /// The path inside the sandbox where the host filesystem will mount.
  /// flatcapsule writes the symlinks now, though they resolve later inside the
  /// sandbox, where the host appears under this prefix instead of at its real
  /// root. Every captured-library and mirrored-data link target takes the host
  /// path with this prefix prepended. The value stays absolute with no trailing
  /// slash so composed link targets stay well-formed.
  pub host_prefix: String,
  /// Where the run writes everything. The directory holds the per-architecture
  /// captured-library link trees, the rewritten Vulkan ICD manifests, the moved
  /// audio plugins and mirrored data, and the manifest tying them together. Every
  /// flatcapsule write goes into this directory, and the context creates it during
  /// construction.
  pub path_dir_out: PathBuf,
}

impl Env {
  /// Validates the raw command-line paths into an `Env`. The host and rootfs must
  /// exist, since every later step reads them. This spot catches a missing one
  /// better than a walk midway through. The sandbox-side prefix needs an absolute
  /// form. The constructor trims a trailing slash and rejects an empty result,
  /// because that prefix forms the base of every link target. A malformed prefix
  /// would produce links that resolve nowhere. The constructor creates the output
  /// directory.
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

  /// Returns a view of this context paired with one architecture. The discovery,
  /// capture, and loader steps need an architecture, so instead of threading it
  /// through every call, they hold an `ArchEnv`. The view borrows the context, so
  /// per-architecture work never bleeds across architectures, and handing one out
  /// costs nothing.
  pub fn narrow(&self, arch: &'static Arch) -> ArchEnv<'_> {
    ArchEnv { env: self, arch }
  }

  /// The sandbox-side view of a host path, re-rooted under `host_prefix`.
  /// Emitted link targets and mirrored-tree prefixes derive from this value. The
  /// value honours the no-trailing-slash guarantee. Both host-absolute and
  /// host-relative forms give the same result.
  pub fn target_in_sandbox(&self, path_host: &Path) -> String {
    let rel = path_host.to_string_lossy();
    format!("{}/{}", self.host_prefix, rel.trim_start_matches('/'))
  }
}

/// The run context as one architecture's steps see it, the shared, immutable
/// context paired with the architecture in scope. The dependency walk, the
/// capture, and the matched-pair loader resolution all hold one of these instead
/// of the bare context, so a step that has it always has an architecture. A cheap
/// borrow of the context plus a pointer to fixed reference data, copied freely,
/// alive for one architecture's pass.
#[derive(Clone, Copy)]
pub struct ArchEnv<'e> {
  /// The shared run context this view narrows, through which every coordinate a
  /// per-architecture step needs becomes reachable.
  pub env: &'e Env,
  /// The architecture in scope, whose libraries the pass discovers and compares
  /// before the capture takes them.
  pub arch: &'static Arch,
}

impl<'e> ArchEnv<'e> {
  /// Where this architecture's captured libraries go within the output. Each
  /// architecture keeps its own dir, named by tuple, so a multiarch result keeps
  /// the 32-bit and 64-bit copies of a library apart, each where the matching
  /// loader looks. The capture step creates the link tree here.
  pub fn path_dir_out_lib(&self) -> PathBuf {
    self.env.path_dir_out.join(format!("lib/{}", self.arch.tuple))
  }

  /// A view of the host filesystem scoped to this architecture, for resolving
  /// sonames and the host loader. Lets the discovery walk and the loader
  /// resolution reach the host without restating the host location or the
  /// architecture in scope.
  pub fn host_tree(&self) -> Tree<'e> {
    Tree::host(self.arch, &self.env.path_dir_host)
  }

  /// A view of the bundled rootfs scoped to this architecture, for finding a
  /// library's bundled counterpart and the loader-override destination. The
  /// rootfs counterpart to [`host_tree`](Self::host_tree), it confines symlink
  /// resolution to the root, the same way a program running inside it would.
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
    // A host-relative path joins with a single separator.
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
