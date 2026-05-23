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
/// serialisable shape.
#[derive(Debug, Serialize)]
pub struct Manifest {
  /// The wiring for every architecture the run captured, in capture order.
  /// A rootfs that runs one architecture yields one entry; a multilib rootfs (for
  /// instance one set up for Wine, running both 64- and 32-bit binaries) yields
  /// one per architecture, and the consumer binds each so a process of any width
  /// finds its matching loader and libraries.
  pub archs: Vec<EntryManifest>,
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
/// A machine may run binaries of more than one width, each with its own library
/// directory; this names one of them and where its captured libraries went.
/// Produced by capturing one architecture and collected into the whole-run
/// manifest. Purely declarative — it states what to bind and where, and leaves the
/// binding to the consumer.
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
}
