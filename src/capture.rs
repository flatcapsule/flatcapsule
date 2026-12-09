//! Decides, for each library in one architecture's inventory, whether to take
//! the host's copy or keep the rootfs's, then acts on that choice.
//!
//! The host copy wins where it proves newer or more compatible, chiefly the
//! graphics and audio userspace that must match the running kernel and session.
//! It never wins where taking it would leave the program's other libraries
//! unable to resolve the symbols they linked against. A host win gives the
//! sandbox loader a symlink to the host's real file. The C library and
//! its kin form the exception to per-library judgment. The unit gets built and
//! released together so these libraries stay held aside and decided together.
//! The output lists everything taken, plus the one fact the GPU step needs next:
//! whether the host's C library appeared among it.

use std::fs;
use std::os::unix::fs::symlink;

use anyhow::{Context, Result};

use crate::alias::AliasPreserver;
use crate::decide::Verdict;
use crate::env::ArchEnv;
use crate::outcome::{CaptureOutcome, LibCaptured};
use crate::policy::{GlibcFamily, VersionFilter};
use crate::seeds::Seed;
use crate::walk::Entry;
use crate::walk::walker::Walker;

// ── Capture struct ───────────────────────────────────────────

/// Holds the pass that decides and emits for one architecture's inventory,
/// keeping the running results. Most libraries get acted on as classification
/// reaches them, but the C-library family can't settle until the C library's
/// own decision arrives. This keeps the libraries already taken, the family
/// members set aside to await that decision, and the decision once reached. It
/// stays bound to one architecture and its run context, alive for one
/// architecture's pass. The GPU pipeline builds it and supplies the inventory.
/// It then reads back the taken set and whether the C library joined.
pub(crate) struct Capture<'e> {
  /// The immutable context for this architecture. It carries the rootfs and host
  /// trees, plus the host-bind prefix. It also carries the emitted-link
  /// destination and the architecture's resolution facts. Every lookup and write
  /// in this step routes through it, and nothing here changes it.
  env: ArchEnv<'e>,
  /// Every library taken from the host so far this pass, each with the name it
  /// took for emission and where its link points. The accumulating result the
  /// GPU pipeline reads back once the pass finishes.
  captured: Vec<LibCaptured>,
  /// C-library family members seen while classifying, held back rather than
  /// decided alone. The family must move as one unit. These members wait here
  /// until the C library's own decision arrives, then take that decision together.
  deferred: Vec<Entry>,
  /// The decision for the C library, once reached, and None until the pass sees
  /// that library. The whole family turns on it. It settles the held-back
  /// members and controls whether the pass gathers the C library's runtime
  /// helpers. It also supplies the one fact the pass reports onward.
  libc_verdict: Option<Verdict>,
}

impl<'e> Capture<'e> {
  /// Starts a fresh pass for the architecture the context names, with empty
  /// results and no decision yet. Creates this architecture's captured-library
  /// directory up front so later emission never checks whether it exists. It
  /// fails when that directory creation fails, and at no other point.
  pub(crate) fn new(env: ArchEnv<'e>) -> Result<Self> {
    fs::create_dir_all(&env.path_dir_out_lib())
      .with_context(|| format!("creating {}", env.path_dir_out_lib().display()))?;
    Ok(Self {
      env,
      captured: Vec::new(),
      deferred: Vec::new(),
      libc_verdict: None,
    })
  }

  /// Decides the whole inventory and returns what it found. Ordering matters.
  /// Ordinary libraries get decided and acted on directly, but the C-library
  /// family can't move until the C library's decision exists, and the family's
  /// runtime helpers can't come together until the pass knows it took the
  /// family. Classification comes first, then the family-wide steps, in that
  /// order. The consumer will override the program loader whenever the pass
  /// takes a C library. That override discards the rootfs loader's compiled-in
  /// search directories. The pass then preserves the rootfs alias names that
  /// those directories served (see `alias`). It does this after every capture
  /// link exists for them to yield to. It returns the libraries taken from the
  /// host and whether the host's C
  /// library appeared among them (which the GPU pipeline reads to know it must
  /// also override the program loader). It also returns the alias names
  /// preserved. It consumes the pass, since a pass runs once.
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

  /// Decides every library that stands alone, emitting a link at once where the
  /// host's copy wins. C-library family members form the exception. The pass
  /// sets each aside untouched because the family stands or falls together. It
  /// decides the C library here like any other. It also remembers that decision,
  /// since the held-back members and the family's runtime helpers turn on it.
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
  /// once. This enforces the all-or-nothing rule. The members talk through
  /// private symbols with no stable cross-release meaning. A host member beside
  /// a bundled one would break before the program runs. The pass takes the
  /// family from the host when it took the C library. Otherwise it leaves the
  /// family to the rootfs. If the C library never appeared, keep the bundled
  /// family since taking nothing can't mismatch.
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

  /// Captures the glibc relatives, but solely when the pass took the host C
  /// library, since a relative beside a mismatched rootfs C library would break.
  /// This function carries the precondition gate alone, while
  /// [`capture_relative_closure`] holds the work, split out so it can undergo
  /// testing without a C-library verdict to stand on.
  fn relatives_capture(&mut self) -> Result<()> {
    if self.libc_verdict != Some(Verdict::UseHost) {
      return Ok(());
    }
    self.capture_relative_closure()
  }

  /// Captures each glibc relative together with the libraries it links against,
  /// so a relative taken from the host never reaches at runtime for a dependency
  /// the rootfs can't supply. It walks the relatives as seeds to their full
  /// closure, reusing the GPU/audio walk. It classifies every library found. The
  /// walk drops any relative the host lacks, so none needs a presence check
  /// first.
  fn capture_relative_closure(&mut self) -> Result<()> {
    let seeds: Vec<Seed> = GlibcFamily::relatives().iter().copied().map(Seed::Exact).collect();
    let closure = Walker::new(self.env, &seeds).run()?;
    for entry in &closure {
      self.classify_relative_entry(entry)?;
    }
    Ok(())
  }

  /// Classifies one library from the relatives' closure. It skips any library
  /// already captured. The pass takes the relatives and any C-library family
  /// members among their dependencies from the host unconditionally, to stay
  /// matched to the host C library this path runs under. It compares every other
  /// dependency against the rootfs like a seed-closure library, taking it from
  /// the host wherever it wins or the rootfs has nothing at that soname.
  fn classify_relative_entry(&mut self, entry: &Entry) -> Result<()> {
    if self.captured.iter().any(|c| c.soname == entry.soname) {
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

  /// Reports whether the pass took the host's own C library, the fact the rest
  /// of the run depends on, most of all the program loader. The loader must
  /// switch to the host's in lockstep with a host C library. Without that
  /// switch, the process won't reach its entry point. A family the pass never
  /// settled reads as no. The same holds for a family settled toward the rootfs.
  fn libc_was_captured(&self) -> bool {
    self.libc_verdict == Some(Verdict::UseHost)
  }

  /// Decides one host library against the rootfs's bundled copy, which sets the
  /// standard. The pass takes a host library compatible enough to stand in for
  /// that copy, and leaves alone one that fails the test. When the rootfs offers
  /// no counterpart, the pass has nothing to preserve, so it takes the host
  /// copy. Some libraries publish internal version namespaces that churn between
  /// releases without a real interface change. The pass then tells the
  /// comparison which names to disregard for this library first, lest that churn
  /// make a host copy look spuriously newer.
  fn decide_for(&self, entry: &Entry) -> Result<Verdict> {
    let Some(path_in_rootfs) = self.env.rootfs_tree().lib(&entry.soname)? else {
      return Ok(Verdict::UseHost);
    };
    let filter = VersionFilter::for_soname(&entry.soname);
    Verdict::decide(&path_in_rootfs, &entry.path_host, filter)
  }

  /// Links one host library into the architecture's captured-library directory
  /// and records that the pass took it. The link uses the library's
  /// loader-visible name. It points at the host's real file. That path will
  /// appear in the sandbox beneath the host-bind prefix rather than at its
  /// current host location. The loader follows the link far later on the far
  /// side of that boundary. The pass first removes any stale link from an
  /// earlier run under the same name, and the record carries the name and
  /// destination the rest of the run matches the library by.
  fn emit_symlink(&mut self, entry: &Entry) -> Result<()> {
    let target_in_sandbox = self.env.env.target_in_sandbox(&entry.path_host);
    let path_link = self.env.path_dir_out_lib().join(&entry.soname);
    let _ = fs::remove_file(&path_link);
    symlink(&target_in_sandbox, &path_link).with_context(|| format!("symlinking {}", path_link.display()))?;
    self.captured.push(LibCaptured {
      soname: entry.soname.clone(),
      target_in_sandbox,
    });
    Ok(())
  }
}
