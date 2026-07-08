//! Decides, per library in one architecture's inventory, whether to take the
//! host's copy or keep the rootfs's, and acts on it.
//!
//! The host copy is wanted only where it's genuinely newer or more compatible —
//! chiefly the graphics userspace that must match the running kernel — and never
//! where taking it would leave the program's other libraries unable to resolve
//! the symbols they were linked against. Where the host wins, a symlink is left
//! under the library's own name, pointing at where the host's real file will
//! appear from inside the sandbox. Where the bundled copy wins, nothing is
//! written at all: the sandbox loader finds it on the rootfs's own search path.
//! The C library and its kin are the exception to per-library judgment: built and
//! released as one unit, they're held aside and decided together. Nothing is
//! copied, and nothing outside the output directory is written.
//!
//! What the inventory contains is settled before this step runs: the walk finds
//! everything the stack reaches, and this step only decides what to do with each
//! library it found.

use std::fs;
use std::os::unix::fs::symlink;

use anyhow::{Context, Result};

use crate::alias::AliasPreserver;
use crate::decide::Verdict;
use crate::env::ArchEnv;
use crate::outcome::CaptureOutcome;
use crate::policy::{GlibcFamily, VersionFilter};
use crate::walk::Entry;
use crate::walk::walker::Walker;

/// One architecture's capture: decides and emits for its inventory, holding the
/// running results. Most libraries are acted on as they're classified, but the
/// C-library family can't be settled until the C library's own decision is
/// known — so this holds the libraries already taken, the family members set
/// aside to await that decision, and the decision once reached. Bound to one
/// architecture and its run context, alive only for one architecture's pass: the
/// command layer builds it, hands it the inventory, and reads back the tally.
pub(crate) struct Capture<'e> {
  /// The read-only context for this architecture: the host and rootfs trees names
  /// are resolved through, the sandbox-side prefix link targets are built on, and
  /// where the emitted links go. Everything this step looks up or writes goes
  /// through it.
  env: ArchEnv<'e>,
  /// The name every library taken from the host so far this pass was emitted
  /// under. Its length is the tally the command line reports, and the relatives
  /// step reads it to leave a library it already took alone.
  captured: Vec<String>,
  /// C-library family members seen while classifying, held back rather than
  /// decided alone: the family must move as one unit, so they wait here until the
  /// C library's own decision is known and applied to all at once.
  deferred: Vec<Entry>,
  /// The decision for the C library, once reached — None until the C library is
  /// seen. The whole family turns on it: it decides the held-back members once
  /// classification is done, and whether the family's runtime helpers are
  /// gathered at all.
  libc_verdict: Option<Verdict>,
}

impl<'e> Capture<'e> {
  /// Starts a fresh pass for the architecture the context names, with empty
  /// results and no decision yet. Creates this architecture's captured-library
  /// directory up front so later emission never has to check it exists. Fails
  /// only if that directory can't be created.
  pub(crate) fn new(env: ArchEnv<'e>) -> Result<Self> {
    fs::create_dir_all(env.path_dir_out_lib())
      .with_context(|| format!("creating {}", env.path_dir_out_lib().display()))?;
    Ok(Self {
      env,
      captured: Vec::new(),
      deferred: Vec::new(),
      libc_verdict: None,
    })
  }

  /// Decides the whole inventory and returns what was found. Ordering is the
  /// point: ordinary libraries are decided and acted on directly, but the
  /// C-library family can't be touched until the C library's decision exists, and
  /// the family's runtime helpers can't be gathered until the family is known to
  /// be taken — so classification comes first, then the family-wide steps, in
  /// that order. A taken C library means the consumer will override the program
  /// loader, which discards the rootfs loader's compiled-in search directories —
  /// so the pass then preserves the rootfs alias names only those directories
  /// served (see `alias`), after every capture link exists for them to yield to.
  /// Returns the libraries taken from the host, whether the host's C library was
  /// among them (which the GPU pipeline reads to know it must also override the
  /// program loader), and the alias names preserved. Consumes the pass, since a
  /// pass runs once.
  pub(crate) fn run(mut self, closure: &[Entry]) -> Result<CaptureOutcome> {
    self.classify(closure)?;
    self.deferred_apply()?;
    self.relatives_capture()?;
    let libc_was_captured = self.libc_was_captured();
    let aliases_preserved = if libc_was_captured {
      AliasPreserver::new(self.env).run()?
    } else {
      Vec::new()
    };
    Ok(CaptureOutcome {
      captured: self.captured,
      libc_was_captured,
      aliases_preserved,
    })
  }

  /// Decides every library that can be decided alone, emitting a link at once
  /// where the host's copy is taken. C-library family members are the exception:
  /// each is set aside untouched, since the family stands or falls together. The
  /// C library itself is decided here like any other, but its decision is also
  /// remembered, since the held-back members are settled by it.
  fn classify(&mut self, closure: &[Entry]) -> Result<()> {
    for entry in closure {
      if GlibcFamily::contains(&entry.soname) && entry.soname != "libc.so.6" {
        self.deferred.push(entry.clone());
        continue;
      }
      let verdict = self.decide_for(entry)?;
      if entry.soname == "libc.so.6" {
        self.libc_verdict = Some(verdict);
      }
      if verdict == Verdict::UseHost {
        self.emit_symlink(entry)?;
      }
    }
    Ok(())
  }

  /// Applies the C library's decision to all the held-back family members at
  /// once. This enforces the all-or-nothing rule: because the members talk
  /// through private symbols with no stable cross-release meaning, a host member
  /// beside a bundled one would break before the program runs, so the family is
  /// taken from the host only if its C library was, else left to the rootfs. If
  /// the C library never appeared, keep the bundled family, since taking nothing
  /// can't mismatch.
  fn deferred_apply(&mut self) -> Result<()> {
    let libc_v = self.libc_verdict.unwrap_or(Verdict::KeepRootfs);
    let entries: Vec<Entry> = self.deferred.drain(..).collect();
    for entry in entries {
      if libc_v == Verdict::UseHost {
        self.emit_symlink(&entry)?;
      }
    }
    Ok(())
  }

  /// Captures the glibc relatives, but only when the host C library
  /// was taken — a relative beside a mismatched rootfs C library
  /// would break. Just the precondition gate; the work is
  /// [`capture_relative_closure`], split out so it can be tested
  /// without a C-library verdict to stand on.
  fn relatives_capture(&mut self) -> Result<()> {
    if self.libc_verdict != Some(Verdict::UseHost) {
      return Ok(());
    }
    self.capture_relative_closure()
  }

  /// Captures each glibc relative together with the libraries it links against,
  /// so a relative taken from the host never reaches at runtime for a dependency
  /// the rootfs can't supply. Walks the relatives as seeds to their full closure
  /// — reusing the GPU walk — and classifies every library found. The walk drops
  /// any relative the host lacks, so none needs a presence check first.
  fn capture_relative_closure(&mut self) -> Result<()> {
    let closure = Walker::new(self.env, GlibcFamily::relatives()).run()?;
    for entry in &closure {
      self.classify_relative_entry(entry)?;
    }
    Ok(())
  }

  /// Classifies one library from the relatives' closure. An already-captured one
  /// is skipped. The relatives and any C-library family members among their
  /// dependencies are taken from the host unconditionally, to stay matched to the
  /// host C library this path runs under. Every other dependency is compared
  /// against the rootfs like a seed-closure library — taken from the host only
  /// where it wins or the rootfs has nothing at that soname.
  fn classify_relative_entry(&mut self, entry: &Entry) -> Result<()> {
    if self.captured.contains(&entry.soname) {
      return Ok(());
    }
    if GlibcFamily::contains(&entry.soname) || GlibcFamily::is_relative(&entry.soname) {
      return self.emit_symlink(entry);
    }
    if self.decide_for(entry)? == Verdict::UseHost {
      self.emit_symlink(entry)?;
    }
    Ok(())
  }

  /// Whether the host's own C library was the one taken — the fact the rest of
  /// the run depends on, most of all the program loader, which must be overridden
  /// to the host's in lockstep with a host C library or the process won't reach
  /// its entry point. A family never settled, or settled toward the rootfs, reads
  /// as no.
  fn libc_was_captured(&self) -> bool {
    self.libc_verdict == Some(Verdict::UseHost)
  }

  /// Decides one host library against the rootfs's bundled copy. The bundled copy
  /// is the yardstick: a host library compatible enough to stand in for it is
  /// taken, one that isn't is left alone. When the rootfs has no counterpart
  /// there's nothing to preserve, so the host copy is taken. Some libraries
  /// publish internal version namespaces that churn between releases without a
  /// real interface change, so the comparison is told which names to disregard for
  /// this library first, lest that churn make a host copy look spuriously newer.
  fn decide_for(&self, entry: &Entry) -> Result<Verdict> {
    let Some(path_in_rootfs) = self.env.rootfs_tree().lib(&entry.soname)? else {
      return Ok(Verdict::UseHost);
    };
    let filter = VersionFilter::for_soname(&entry.soname);
    Verdict::decide(&path_in_rootfs, &entry.path_host, filter)
  }

  /// Links one host library into the architecture's captured-library directory.
  /// The link uses the library's loader-visible name and points at the host's
  /// real file — not where it sits on the host now, but where it will appear from
  /// inside the sandbox, beneath the host-bind prefix, since the loader follows
  /// the link far later and on the far side of that boundary. Any stale link from
  /// an earlier run under the same name is removed first, so a second run into
  /// the same output converges instead of failing, and the name is recorded as
  /// one the pass has already taken.
  fn emit_symlink(&mut self, entry: &Entry) -> Result<()> {
    let target_in_sandbox = self.env.env.target_in_sandbox(&entry.path_host);
    let path_link = self.env.path_dir_out_lib().join(&entry.soname);
    let _ = fs::remove_file(&path_link);
    symlink(&target_in_sandbox, &path_link).with_context(|| format!("symlinking {}", path_link.display()))?;
    self.captured.push(entry.soname.clone());
    Ok(())
  }
}
