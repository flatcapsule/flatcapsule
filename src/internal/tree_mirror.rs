//! Reproduces a host directory as a tree of symlinks, so its files stay reachable
//! inside the sandbox without a copy.
//!
//! Some of what a sandboxed program reads at runtime lives on the host alone and
//! never goes into the image, including device profiles, server config, and
//! firmware descriptions. Copying such a tree into the output freezes it at
//! capture time and wastes space. Instead the same files should stay reachable
//! inside the sandbox and always reflect the host's current contents. This
//! reproduces a directory's shape under a destination as symlinks pointing back
//! at the originals through wherever the consumer mounts the host root. That way
//! the data stays a live reference to the originals.
//!
//! Pure file mechanics, with no knowledge of audio, GPUs, or the kind of tree it
//! mirrors. This generic primitive serves the audio stages, and the meaning of any
//! tree belongs to the caller.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

use anyhow::{Context, Result};

/// The mirroring primitive, with no state of its own. Every mirror describes
/// itself through the source it reads and the destination it builds, with the
/// prefix its links point back through. This home for that one operation lets the
/// audio stages mirror a host data tree without restating the mechanics.
pub struct TreeMirror;

impl TreeMirror {
  /// Reproduces a host directory's shape under a destination, so its contents stay
  /// reachable inside the sandbox without a copy. Every ordinary file in the
  /// source becomes a link in the destination pointing at the original through the
  /// prefix the consumer mounts the host at. Symlinks stay links too, instead of
  /// resolving into something the host alone can interpret. Nested directories
  /// reproduce the same way, so the whole structure survives while none of the
  /// bytes do.
  ///
  /// The mirror covers the parts that mean something to a program, and skips
  /// sockets, FIFOs, device nodes, and other special files, since they belong to
  /// the host's running session and have no place in a config tree. Re-running
  /// stays safe: an existing link gives way to the new one rather than counting as
  /// a conflict, so an overlapping capture settles to the same result instead of
  /// failing.
  ///
  /// The audio stages use this to make the host's ALSA and PipeWire data reachable,
  /// plus the firmware topology those describe. They pass the host-mount location
  /// joined with the tree's own path as the prefix. What gets built here matches
  /// what the consumer binds and what the manifest points to.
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
      // Skip special files such as sockets and FIFOs, which never belong in a config tree.
    }
    Ok(())
  }
}
