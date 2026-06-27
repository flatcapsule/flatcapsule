//! The structured records the capture's stages hand to each other.
//!
//! Each stage tells the next exactly what it found, as named records rather than
//! loose tuples: what one architecture's classification produced, the loader
//! override its pass settled on, what its whole GPU pass came to, and what the
//! audio post-pass left behind — so the
//! resolver can fold each into the manifest without re-deriving it. The records
//! carry no behaviour, with one exception: the cross-architecture pool keeps its
//! own bookkeeping, since the pooling rule is the record's invariant, not any
//! stage's.

use std::collections::HashSet;

use crate::manifest::EntryManifest;

/// The result of comparing one architecture's libraries against the bundled
/// rootfs: which host libraries were taken in the rootfs's place, and the one
/// fact that governs everything downstream — whether the host's C library was
/// among them.
///
/// The GPU step reads the C-library answer to know whether the host program
/// loader must travel as a matched pair with it, and the resolver folds the taken
/// libraries into the cross-architecture set that steers the Vulkan driver
/// manifest reissue. Holding both in one record keeps the decision and its
/// consequence together, so a step can't act on the libraries while overlooking
/// the loader obligation they imply.
pub struct CaptureOutcome {
  /// Every library taken from the host in this architecture's pass, under the
  /// loader-visible name its symlink was emitted with. Those names are the key
  /// the rest of the run uses — the set folded across architectures to decide
  /// which Vulkan driver manifests still point at the host.
  pub captured: Vec<String>,
  /// Whether the host's C library was the one taken. The pivot the whole glibc
  /// family turns on, and the trigger for overriding the program loader: when
  /// true the bundled loader can't be trusted, since a process it starts against
  /// a host C library would fail before reaching its entry point.
  pub libc_was_captured: bool,
}

/// The matched loader override one architecture's pass settled on: the host's
/// real program loader and the rootfs path it must stand in front of. The pair
/// exists exactly when the host C library was taken — a host C library started by
/// the bundled loader, or the reverse, crashes before the entry point — so the
/// two paths are inseparable by construction, and an absent pair means the bundled
/// loader is the right one to keep.
pub struct LdLinuxPair {
  /// The host loader's real file on the outer filesystem, with every link
  /// followed — a bare host path, because the consumer must read it while setting
  /// up its binds, before any sandbox view exists.
  pub path_file_host: String,
  /// The loader destination inside the rootfs, resolved within the root's own
  /// symlinks down to the real file the override must cover.
  pub path_file_rootfs: String,
}

/// What one architecture's GPU pass produces. Two things with different
/// destinations, kept apart: the finished per-architecture entry that goes
/// straight into the manifest, and the raw list of what was taken, which the run
/// still reasons about before later steps.
///
/// The resolver puts the entry into the manifest's per-architecture section, one
/// per architecture. The taken-library list it doesn't pass on; it folds the
/// names into the cross-architecture set that decides which Vulkan driver
/// manifests to reissue once every architecture is walked.
pub struct GpuOutcome {
  /// The completed bind metadata for this architecture, ready to drop into the
  /// manifest's per-architecture section unchanged — the tuple, its
  /// captured-library directory, and the loader-override paths the consumer needs.
  pub entry: EntryManifest,
  /// What this architecture took from the host, under the loader-visible names
  /// its symlinks were emitted with. The resolver doesn't pass this on; it folds
  /// the names into the cross-architecture set that later steers the Vulkan
  /// driver manifest reissue.
  pub libs_captured: Vec<String>,
}

/// Everything the per-architecture passes produced, pooled across the run: the
/// finished per-architecture manifest entries in capture order, and the flat set
/// of every host library name taken for any architecture. The resolver fills it
/// one architecture at a time; the Vulkan driver manifest reissue asks which
/// drivers were taken, and the manifest's per-architecture section is its entries
/// verbatim. Pooling the names lets a library captured for one architecture be
/// recognised when it appears for another.
pub struct CapturePool {
  /// One finished description per architecture, in capture order — the manifest's
  /// per-architecture entries, kept whole until the run writes them.
  pub archs: Vec<EntryManifest>,
  /// The loader-visible names of every library taken, flattened across
  /// architectures. Membership marks a Vulkan driver manifest worth reissuing.
  pub sonames: HashSet<String>,
}

/// An empty pool is the type's zero — what a run holds before any architecture is
/// captured — so `default()` works alongside the explicit constructor.
impl Default for CapturePool {
  fn default() -> CapturePool {
    CapturePool::new()
  }
}

impl CapturePool {
  /// An empty pool, ready to absorb the first architecture's
  /// outcome.
  pub fn new() -> CapturePool {
    CapturePool {
      archs: Vec::new(),
      sonames: HashSet::new(),
    }
  }

  /// Folds one architecture's outcome into the pool: its entry joins the manifest
  /// entries, its taken libraries' names join the cross-architecture set. The
  /// single place the pooling rule lives, so no stage restates how an
  /// architecture's results enter the whole-run record.
  pub fn absorb(&mut self, outcome: GpuOutcome) {
    self.sonames.extend(outcome.libs_captured);
    self.archs.push(outcome.entry);
  }

  /// Whether any architecture took a library of this name — the question the
  /// Vulkan driver manifest reissue keys on.
  pub fn contains(&self, soname: &str) -> bool {
    self.sonames.contains(soname)
  }
}

/// What the audio post-pass left in the output tree, for the resolver to fold
/// into the manifest. Each location is stated once for the whole run rather than
/// per architecture: a family's subdirectory is the same name beneath every
/// architecture's captured-library directory, and the sandbox destinations that
/// name must appear at are per-architecture facts already carried on each
/// architecture's own manifest entry.
pub struct AudioOutcome {
  /// The subdirectory the captured ALSA bridge plugins were gathered into,
  /// relative to each architecture's captured-library directory. Absent when no
  /// such plugin was taken for any architecture, so there is nothing to bind.
  pub path_dir_alsa_plugin: Option<String>,
  /// The subdirectory the captured PipeWire SPA support plugins were gathered
  /// into, relative to each architecture's captured-library directory. Absent for
  /// the same reason as the ALSA one.
  pub path_dir_spa_plugin: Option<String>,
}
