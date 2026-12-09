//! The structured records the capture's stages hand to each other.
//!
//! Each stage tells the next what it found, through a record rather than a loose
//! tuple. An architecture's classification and its GPU pass each yield a record,
//! and the audio post-pass yields one too. The resolver folds each record into the
//! manifest directly, without deriving the facts again. The records hold data,
//! with one exception. The cross-architecture pool tracks its own bookkeeping,
//! since the pooling rule belongs to the record, independent of every stage.

use std::collections::HashSet;

use crate::manifest::{AudioServer, Bind, EntryManifest};

/// Comparing one architecture's libraries against the bundled rootfs yields this
/// record. It names the host libraries the capture took in the rootfs's place, and
/// it records whether the host's C library appeared among them, a fact that
/// governs everything downstream.
///
/// The GPU step reads the C-library answer and, when the capture took the C
/// library, takes the host program loader as a matched pair with it. The resolver
/// folds the taken libraries into the cross-architecture set that steers ICD
/// rewriting. One record keeps the decision and its consequence together, so a
/// step cannot act on the libraries while overlooking the loader obligation they
/// imply.
pub struct CaptureOutcome {
  /// Every library the capture took from the host in this architecture's pass,
  /// one record each. Their names form the key the rest of the run uses, the set
  /// folded across architectures to decide which Vulkan loaders and audio plugins
  /// still point at the host.
  pub captured: Vec<LibCaptured>,
  /// Whether the capture took the host's C library. The pivot the whole glibc
  /// family turns on, and the trigger for overriding the program loader. When
  /// true, the bundled loader cannot earn trust, since a process it starts
  /// against a host C library would fail before reaching its entry point.
  pub libc_was_captured: bool,
  /// The rootfs alias names the capture preserves in the captured-library
  /// directory. These names came from search directories compiled into the rootfs
  /// loader, and the capture re-homes them because the loader override discards
  /// those directories. Empty whenever the capture left the C library alone,
  /// since then the rootfs loader and its directories stay in place.
  pub aliases_preserved: Vec<String>,
}

/// One library the capture took from the host, recorded with the name the loader
/// will search for and the place inside the sandbox where that name should
/// resolve. One record stands behind every symlink the capture leaves in a
/// per-architecture library directory.
///
/// The name guides the rest of the run, as the key that marks a Vulkan loader
/// manifest for rewriting or a captured plugin for moving where its host expects
/// it. The destination already includes the host-bind prefix, since that value
/// goes into the symlink pointing back across the boundary to the host's real
/// file.
pub struct LibCaptured {
  /// The library's loader-visible name. The capture emits its symlink under this
  /// name, and every later step matches the library by it.
  pub soname: String,
  /// The destination the emitted symlink points at. It already carries the
  /// host-bind prefix, so following it from inside the sandbox reaches the host's
  /// real library file.
  pub target_in_sandbox: String,
}

/// The matched loader override for one architecture, holding the host's real
/// program loader and the rootfs path in front of it. The pair appears whenever the
/// capture takes the host C library. In a mismatched pairing, a program crashes
/// before the entry point. The paths stay inseparable by construction, and an
/// absent pair means the bundled loader should stay.
pub struct LdLinuxPair {
  /// The host loader's real file on the outer filesystem, after following every
  /// link. A bare host path, because the consumer must read it while setting up
  /// its binds, before any sandbox view exists.
  pub path_file_host: String,
  /// The loader destination inside the rootfs, which resolves through the root's
  /// own symlinks down to the real file the override must cover.
  pub path_file_rootfs: String,
}

/// The output of one architecture's GPU pass. The record keeps its parts apart,
/// since they head for different destinations. One part holds the finished
/// per-architecture entry that goes straight into the manifest. The other holds the
/// raw list of what the capture took, which the run still reasons about before
/// later steps.
///
/// The resolver puts the entry into the manifest's per-architecture section, one
/// per architecture. It folds the taken-library names into the
/// cross-architecture set. That set decides which Vulkan loader manifests to
/// rewrite once every architecture has gone through its pass. The taken-library
/// list itself it discards.
pub struct GpuOutcome {
  /// The completed bind metadata for this architecture, ready to drop into the
  /// manifest's per-architecture section unchanged, made of the tuple, its
  /// captured-library directory, and the loader-override paths the consumer needs.
  pub entry: EntryManifest,
  /// What this architecture took from the host. The resolver folds the names into
  /// the cross-architecture set that later steers Vulkan loader-manifest
  /// rewriting, and drops the list itself.
  pub libs_captured: Vec<LibCaptured>,
  /// The number of rootfs alias names the pass preserved beside the captured
  /// libraries (see `alias`). The consumer binds the whole captured-library
  /// directory either way, so this count serves diagnostics, surfaced so the run's
  /// narration accounts for every link the directory holds.
  pub count_aliases_preserved: usize,
}

/// Everything the per-architecture passes produced, pooled across the run. The
/// pool holds the finished per-architecture manifest entries in capture order,
/// together with the flat set of every host library name taken for any
/// architecture. The resolver fills it one architecture at a time. The ICD rewrite
/// asks which drivers the capture took. The audio post-walk reads both halves to
/// move captured plugins. The manifest's per-architecture section takes its
/// entries verbatim. Pooling the names lets a library captured for one
/// architecture surface when it appears for another.
pub struct CapturePool {
  /// One finished description per architecture, in capture order. The manifest's
  /// per-architecture entries stay whole until the run writes them.
  pub archs: Vec<EntryManifest>,
  /// The loader-visible names of every library taken, flattened across
  /// architectures. Membership marks an ICD manifest worth rewriting and a captured
  /// plugin worth moving.
  pub sonames: HashSet<String>,
}

/// An empty pool makes up the type's zero, the value a run holds before any
/// architecture goes through a capture pass, so `default()` works alongside the
/// explicit constructor.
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

  /// Folds one architecture's outcome into the pool. Its entry joins the manifest
  /// entries, and its taken libraries' names join the cross-architecture set. The
  /// pooling rule lives in this single place, so no stage restates how an
  /// architecture's results enter the whole-run record.
  pub fn absorb(&mut self, outcome: GpuOutcome) {
    self
      .sonames
      .extend(outcome.libs_captured.into_iter().map(|lib| lib.soname));
    self.archs.push(outcome.entry);
  }

  /// Whether any architecture took a library of this name, the question the ICD
  /// rewrite and plugin move key on.
  pub fn contains(&self, soname: &str) -> bool {
    self.sonames.contains(soname)
  }
}

/// What the audio post-pass left in the output tree, for the resolver to fold
/// into the manifest: the mounts its artefacts require, plus the sound server
/// that drove every choice. The record lets the consumer and the inspection pass
/// act on the same identity without probing the host again.
pub struct AudioOutcome {
  /// The mounts the pass's artefacts require, in emission order, one entry per
  /// produced artefact.
  pub binds: Vec<Bind>,
  /// The sound server found running in the host's session. This choice drove the
  /// redirect and the plugin moves, recorded so the consumer and the inspection
  /// reports share one answer instead of each re-probing the host.
  pub audio_server: AudioServer,
}
