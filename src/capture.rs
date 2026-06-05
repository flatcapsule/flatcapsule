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

use crate::decide::Verdict;
use crate::env::ArchEnv;
use crate::policy::{GlibcFamily, VersionFilter};
use crate::walk::Entry;

/// One architecture's capture: decides and emits for its inventory, holding the
/// running results. Most libraries are acted on as they're classified, but the
/// C-library family can't be settled until the C library's own decision is
/// known — so this holds the family members set aside to await that decision,
/// the decision once reached, and how many links have been written. Bound to one
/// architecture and its run context, alive only for one architecture's pass: the
/// command layer builds it, hands it the inventory, and reads back the tally.
pub(crate) struct Capture<'e> {
  /// The read-only context for this architecture: the host and rootfs trees names
  /// are resolved through, the sandbox-side prefix link targets are built on, and
  /// where the emitted links go. Everything this step looks up or writes goes
  /// through it.
  env: ArchEnv<'e>,
  /// C-library family members seen while classifying, held back rather than
  /// decided alone: the family must move as one unit, so they wait here until the
  /// C library's own decision is known and applied to all at once.
  deferred: Vec<Entry>,
  /// The decision for the C library, once reached — None until the C library is
  /// seen. The whole family turns on it: it decides the held-back members once
  /// classification is done.
  libc_verdict: Option<Verdict>,
  /// How many links this pass has written — what the command line reports.
  count_captured: usize,
}

impl<'e> Capture<'e> {
  /// Starts a fresh pass for the architecture the context names, with an empty
  /// tally and no decision yet. Creates this architecture's captured-library
  /// directory up front so later emission never has to check it exists. Fails
  /// only if that directory can't be created.
  pub(crate) fn new(env: ArchEnv<'e>) -> Result<Self> {
    fs::create_dir_all(env.path_dir_out_lib())
      .with_context(|| format!("creating {}", env.path_dir_out_lib().display()))?;
    Ok(Self {
      env,
      deferred: Vec::new(),
      libc_verdict: None,
      count_captured: 0,
    })
  }

  /// Decides the whole inventory and returns how many libraries were taken from
  /// the host. Ordering is the point: ordinary libraries are decided and acted on
  /// directly, but the C-library family can't be touched until the C library's
  /// decision exists — so classification comes first, then the family-wide step.
  /// Consumes the pass, since a pass runs once.
  pub(crate) fn run(mut self, closure: &[Entry]) -> Result<usize> {
    self.classify(closure)?;
    self.deferred_apply()?;
    Ok(self.count_captured)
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
  /// the same output converges instead of failing.
  fn emit_symlink(&mut self, entry: &Entry) -> Result<()> {
    let target_in_sandbox = self.env.env.target_in_sandbox(&entry.path_host);
    let path_link = self.env.path_dir_out_lib().join(&entry.soname);
    let _ = fs::remove_file(&path_link);
    symlink(&target_in_sandbox, &path_link).with_context(|| format!("symlinking {}", path_link.display()))?;
    self.count_captured += 1;
    Ok(())
  }
}
