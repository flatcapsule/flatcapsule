//! The structured records the capture's stages hand to each other.
//!
//! Each stage tells the next exactly what it found, as named records rather than
//! loose tuples: what one architecture's classification produced, what its whole
//! GPU pass came to, and what the audio post-pass left behind — so the resolver
//! can fold each into the manifest without re-deriving it. The records carry no
//! behaviour, with one exception: the cross-architecture pool keeps its own
//! bookkeeping, since the pooling rule is the record's invariant, not any
//! stage's.

use std::collections::HashSet;

use crate::manifest::{AudioServer, Bind, EntryManifest};

/// The result of comparing one architecture's libraries against the bundled
/// rootfs: which host libraries were taken in the rootfs's place, and the one
/// fact that governs everything downstream — whether the host's C library was
/// among them.
///
/// The GPU step reads the C-library answer to know whether the host program
/// loader must travel as a matched pair with it, and the resolver folds the taken
/// libraries into the cross-architecture set that steers ICD rewriting. Holding
/// both in one record keeps the decision and its consequence together, so a step
/// can't act on the libraries while overlooking the loader obligation they imply.
pub struct CaptureOutcome {
  /// Every library taken from the host in this architecture's pass, one record
  /// each. Their names are the key the rest of the run uses — the set folded
  /// across architectures to decide which Vulkan loaders and audio plugins still
  /// point at the host.
  pub captured: Vec<LibCaptured>,
  /// Whether the host's C library was the one taken. The pivot the whole glibc
  /// family turns on, and the trigger for overriding the program loader: when
  /// true the bundled loader can't be trusted, since a process it starts against
  /// a host C library would fail before reaching its entry point.
  pub libc_was_captured: bool,
  /// The rootfs alias names preserved into the captured-library directory —
  /// names only the rootfs loader's compiled-in search directories served,
  /// re-homed because the loader override discards those directories. Empty
  /// whenever the C library was not taken, since then the rootfs loader and its
  /// directories stay in place.
  pub aliases_preserved: Vec<String>,
}

/// One library taken from the host, recorded as the name the loader will search
/// for and where, inside the sandbox, that name should resolve. One stands behind
/// every symlink the capture leaves in a per-architecture library directory.
///
/// The name is what the rest of the run uses — the key saying a Vulkan loader
/// manifest must be rewritten, or a captured plugin moved where its host expects
/// it. The destination already carries the host-bind prefix, since it's the value
/// written into the symlink that points back across that boundary to the host's
/// real file.
pub struct LibCaptured {
  /// The library's loader-visible name — the name its symlink was emitted under
  /// and the name every later step matches it by.
  pub soname: String,
  /// Where the emitted symlink points: a destination already carrying the
  /// host-bind prefix, so following it from inside the sandbox lands on the host's
  /// real library file.
  pub target_in_sandbox: String,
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
/// names into the cross-architecture set that decides which Vulkan loader
/// manifests to rewrite once every architecture is walked.
pub struct GpuOutcome {
  /// The completed bind metadata for this architecture, ready to drop into the
  /// manifest's per-architecture section unchanged — the tuple, its
  /// captured-library directory, and the loader-override paths the consumer needs.
  pub entry: EntryManifest,
  /// What this architecture took from the host. The resolver doesn't pass this
  /// on; it folds the names into the cross-architecture set that later steers
  /// Vulkan loader-manifest rewriting.
  pub libs_captured: Vec<LibCaptured>,
  /// How many rootfs alias names the pass preserved beside the captured
  /// libraries (see `alias`). Diagnostic only — the consumer binds the whole
  /// captured-library directory either way — surfaced so the run's narration
  /// accounts for every link the directory holds.
  pub count_aliases_preserved: usize,
}

/// Everything the per-architecture passes produced, pooled across the run: the
/// finished per-architecture manifest entries in capture order, and the flat set
/// of every host library name taken for any architecture. The resolver fills it
/// one architecture at a time; the ICD rewrite asks which drivers were taken, the
/// audio post-walk reads both halves to relocate captured plugins, and the
/// manifest's per-architecture section is its entries verbatim. Pooling the names
/// lets a library captured for one architecture be recognised when it appears for
/// another.
pub struct CapturePool {
  /// One finished description per architecture, in capture order — the manifest's
  /// per-architecture entries, kept whole until the run writes them.
  pub archs: Vec<EntryManifest>,
  /// The loader-visible names of every library taken, flattened across
  /// architectures. Membership marks an ICD manifest worth rewriting and a
  /// captured plugin worth relocating.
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
    self
      .sonames
      .extend(outcome.libs_captured.into_iter().map(|lib| lib.soname));
    self.archs.push(outcome.entry);
  }

  /// Whether any architecture took a library of this name — the question the ICD
  /// rewrite and plugin relocation key on.
  pub fn contains(&self, soname: &str) -> bool {
    self.sonames.contains(soname)
  }
}

/// What the audio post-pass left in the output tree, for the resolver to fold
/// into the manifest: the mounts its artefacts require, and the sound server
/// that drove every choice — recorded so the consumer and the read-only
/// inspection act on the same identity without probing the host again.
pub struct AudioOutcome {
  /// The mounts the pass's artefacts require, in emission order — one entry
  /// per produced artefact.
  pub binds: Vec<Bind>,
  /// The sound server found running in the host's session. The choice that drove
  /// the redirect and plugin moves, kept so the consumer and the inspection
  /// reports share one answer rather than each re-probing the host.
  pub audio_server: AudioServer,
}
