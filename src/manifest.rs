//! The manifest: the record a capture writes for its consumer to read.
//!
//! Everything a run discovers — which host libraries were taken, where they were
//! placed — must outlive the run, because the program that binds the host drivers
//! into the sandbox is a separate consumer that runs at every sandbox launch, long
//! after flatcapsule exits. This file defines that record and writes it to disk. It
//! is the producer side of the contract: a plain declarative statement of what the
//! consumer must mount and where. It knows nothing of how a bind is performed or
//! whether it succeeds — it serialises what the earlier stages decided and leaves
//! the rest to the reader.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, anyhow};
use serde::Serialize;

/// The whole-run summary of a capture: the one document the consumer reads to
/// learn what host driver userspace to bind into the sandbox and where.
/// Assembled at the end of a run by folding every step's results into one
/// serialisable shape. The audio record is absent unless audio capture ran, so
/// the document stays honest about which stacks a run touched: absence means
/// "this stack wasn't captured", never "captured but empty".
#[derive(Debug, Serialize)]
pub struct Manifest {
  /// The wiring for every architecture the run captured, in capture order.
  /// A rootfs that runs one architecture yields one entry; a multilib rootfs (for
  /// instance one set up for Wine, running both 64- and 32-bit binaries) yields
  /// one per architecture, and the consumer binds each so a process of any width
  /// finds its matching loader and libraries.
  pub archs: Vec<EntryManifest>,
  /// Where, relative to the output root, the reissued Vulkan driver manifests
  /// were written, for the consumer to mount over the sandbox's own. Empty when
  /// nothing was reissued — no host driver manifest named a captured library — in
  /// which case the bundled rootfs's own manifests are the right ones and stand
  /// as they are.
  pub path_dir_vulkan_icd: String,
  /// The subdirectory, relative to each architecture's captured-library
  /// directory, the ALSA bridge plugins were gathered into so the ALSA loader
  /// finds them. Present only when audio capture ran and at least one such plugin
  /// was taken from the host.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub path_dir_alsa_plugin: Option<String>,
  /// The subdirectory, relative to each architecture's captured-library
  /// directory, the captured PipeWire SPA support plugins were gathered into so
  /// the SPA loader finds them. Present only when audio capture ran and at least
  /// one such plugin was taken from the host.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub path_dir_spa_plugin: Option<String>,
}

impl Manifest {
  /// Writes the assembled record to `manifest.json` under the output root, where
  /// the consumer reads it. Until this succeeds the run has produced symlinks but
  /// nothing telling the consumer how to use them. A serialise or write failure is
  /// reported with the path, since a truncated or missing manifest would leave the
  /// consumer with no instructions.
  pub fn write(&self, path_dir_out: &Path) -> Result<()> {
    let path_file = path_dir_out.join("manifest.json");
    let json = serde_json::to_string_pretty(self).map_err(|e| anyhow!("serializing manifest: {}", e))?;
    fs::write(&path_file, json).with_context(|| format!("writing {}", path_file.display()))?;
    Ok(())
  }
}

/// Everything the consumer needs to wire up one architecture inside the sandbox.
/// A machine may run binaries of more than one width, each with its own loader
/// and library directory; this gathers all of that for one of them. Produced by
/// capturing one architecture and collected into the whole-run manifest. Purely
/// declarative — it states what to bind and where, and leaves the binding to the
/// consumer.
#[derive(Debug, Clone, Serialize)]
pub struct EntryManifest {
  /// The multiarch name of this architecture, doubling as its identity throughout
  /// the record and the directory name its captured libraries live under. One name
  /// for both keeps the on-disk layout legible and removes ambiguity about which
  /// entry owns which directory.
  pub tuple: String,
  /// Where, relative to the output root, this architecture's captured libraries
  /// were placed. The consumer mounts this in the sandbox and has the loader
  /// search it ahead of the rootfs's own libraries, so the host's driver userspace
  /// wins wherever it was taken.
  pub path_dir_lib: String,
  /// The host's program loader on the outer filesystem, recorded only when the
  /// host C library was taken over the bundled one. Capturing the C library
  /// without overriding the loader would crash the process before its entry point,
  /// so the two travel as a matched pair: present exactly when the loader must be
  /// overridden, absent when the bundled loader is the right one to keep. Given as
  /// a plain host path, not sandbox-relative, since the consumer resolves it while
  /// setting up the binds — before the sandbox exists.
  pub path_file_ld_linux_override: Option<String>,
  /// The loader path the kernel reads out of this architecture's executables. When
  /// an override is in force, this is the destination it stands in front of —
  /// where a running program looks for its loader, so where the host loader must
  /// appear.
  pub path_file_pt_interp: String,
  /// Other paths that name the same loader across distributions. Any that exist in
  /// the rootfs must also get the override, so a program expecting the loader under
  /// any of these names still finds the host one.
  pub paths_file_pt_interp_aliases: Vec<String>,
  /// The loader destination after every rootfs symlink is followed to a single
  /// real file, present alongside the override for the same reason it exists. The
  /// consumer prefers this over the nominal loader path and its aliases because a
  /// bind can't be planted on a path whose parent is itself a symlink — only the
  /// resolved real-file location is a valid mount point.
  pub path_file_pt_interp_canonical: Option<String>,
  /// The sandbox locations to bind the captured SPA plugin tree at, most-preferred
  /// first. Per architecture, bound at every alias rather than steered by an
  /// environment variable, since a single-valued variable can't serve binaries of
  /// two widths at once.
  pub paths_dir_spa_plugin_aliases: Vec<String>,
  /// The sandbox locations to bind the captured ALSA bridge plugin tree at,
  /// most-preferred first. Bound at every alias for the same multiarch reason as
  /// the SPA aliases.
  pub paths_dir_alsa_plugin_aliases: Vec<String>,
}
