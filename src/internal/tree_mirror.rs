//! Reproduces a host directory as a tree of symlinks, so its files stay reachable
//! inside the sandbox without being copied.
//!
//! Some of what a sandboxed program reads at runtime lives only on the host and
//! can't be bundled: device profiles, server config, firmware descriptions.
//! Copying such a tree into the output would freeze it at capture time and waste
//! space; instead the same files should stay reachable inside the sandbox, always
//! reflecting the host's current contents. This reproduces a directory's shape
//! under a destination as symlinks pointing back at the originals through wherever
//! the consumer mounts the host root — so the data is referenced, not duplicated.
//!
//! Pure file mechanics, knowing nothing of audio, GPUs, or what kind of tree is
//! being mirrored. The generic primitive the audio stages use; the meaning of any
//! tree belongs to the caller.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

use anyhow::{Context, Result};

/// The mirroring primitive, with no state of its own — every mirror is fully
/// described by the source it reads, the destination it builds, and the prefix the
/// links point back through. A named home for that one operation so the audio
/// stages can mirror a host data tree without restating the mechanics.
pub struct TreeMirror;

impl TreeMirror {
  /// Reproduces a host directory's shape under a destination, so its contents stay
  /// reachable inside the sandbox without being copied. Every ordinary file in the
  /// source — and every symlink, left as a link rather than followed into
  /// something only the host can interpret — becomes a link in the destination
  /// pointing at the original through the prefix the consumer mounts the host at;
  /// nested directories are reproduced the same way, so the whole structure is
  /// preserved while none of the bytes are.
  ///
  /// Only the parts that mean something to a program are mirrored: sockets, named
  /// pipes, and device nodes are skipped, since they belong to the host's running
  /// session and have no place in a config tree. Re-running is safe — an existing
  /// link is replaced, not treated as a conflict — so an overlapping capture
  /// settles to the same result instead of failing.
  ///
  /// The audio stages use this to make the host's ALSA and PipeWire data and its
  /// firmware topology reachable, passing the host-mount location joined with the
  /// tree's own path as the prefix; what's built here is exactly what the consumer
  /// binds and what the manifest points to.
  pub fn mirror(src: &Path, dst: &Path, target_prefix: &str) -> Result<()> {
    fs::create_dir_all(dst).with_context(|| format!("creating {}", dst.display()))?;
    for entry in fs::read_dir(src).with_context(|| format!("reading {}", src.display()))? {
      let entry = entry.with_context(|| format!("reading entry under {}", src.display()))?;
      let path_entry_src = entry.path();
      let str_name = entry.file_name();
      let path_entry_dst = dst.join(&str_name);
      // Use file_type rather than is_file/is_dir so we don't follow symlinks on
      // the host into something we can't reason about.
      let file_type = entry
        .file_type()
        .with_context(|| format!("file_type {}", path_entry_src.display()))?;
      if file_type.is_dir() {
        let target_sub = format!("{}/{}", target_prefix.trim_end_matches('/'), str_name.to_string_lossy());
        Self::mirror(&path_entry_src, &path_entry_dst, &target_sub)?;
      } else if file_type.is_file() || file_type.is_symlink() {
        let target_link = format!("{}/{}", target_prefix.trim_end_matches('/'), str_name.to_string_lossy());
        let _ = fs::remove_file(&path_entry_dst); // idempotent
        symlink(&target_link, &path_entry_dst).with_context(|| format!("symlinking {}", path_entry_dst.display()))?;
      }
      // Skip sockets, FIFOs, devices — not part of a config tree.
    }
    Ok(())
  }
}
