//! Discovers the host libraries one architecture's graphics stack reaches, and
//! links in the ones the host is the better source of.
//!
//! A library names only its direct dependencies, and each of those names more, so
//! what a stack really reaches is a closure to discover rather than a list to
//! read. Starting from the seed libraries — the entry points nothing in the
//! closure formally depends on — the walk expands across the host's dependency
//! graph until every reachable library is found.
//!
//! The host copy is wanted only where it's genuinely newer or more compatible,
//! and never where taking it would leave the program's other libraries unable to
//! resolve the symbols they were linked against — so each library reached is
//! weighed against the rootfs's bundled copy. Where the host wins, a symlink is
//! left under the library's own name, pointing at where the host's real file will
//! appear from inside the sandbox. Where the bundled copy wins, nothing is
//! written at all: the sandbox loader finds it on the rootfs's own search path.
//! Nothing is copied, and nothing outside the output directory is written.

use std::collections::{HashSet, VecDeque};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::decide::Verdict;
use crate::env::ArchEnv;
use crate::shared_object::SharedObject;

/// One architecture's capture: the queue of library names still to examine, the
/// record of what has already been seen, and how many links have been written.
/// The host graph has cycles — two libraries can depend on each other — so
/// tracking both seen names and seen files keeps the walk from looping or linking
/// one library twice. The architecture is fixed for the pass: each gets its own,
/// and a name resolves to a different file per architecture, so mixing them would
/// corrupt the result.
pub(crate) struct Capture<'e> {
  /// The read-only context for this architecture: the host and rootfs trees names
  /// are resolved through, the sandbox-side prefix link targets are built on, and
  /// where the emitted links go. Everything this step looks up or writes goes
  /// through it.
  env: ArchEnv<'e>,
  /// Library names still to examine, in the order they were reached.
  queue: VecDeque<String>,
  /// Every host file already taken, keyed on its canonical path, so one file
  /// reached under two names is linked once.
  visited_paths: HashSet<PathBuf>,
  /// Every name already queued, so a name reached twice is examined once.
  visited_sonames: HashSet<String>,
  /// How many links this pass has written — what the command line reports.
  count_captured: usize,
}

impl<'e> Capture<'e> {
  /// Primes a pass for the architecture the context names, from the given
  /// entry-point libraries: the seeds that name the stack's userspace surface but
  /// that nothing in the closure formally depends on, so they'd never be reached
  /// on their own. Each seed is queued once, since a repeated one would only be
  /// re-examined. Creates this architecture's captured-library directory up front
  /// so emission never has to check it exists, and fails only if it can't be
  /// created.
  pub(crate) fn new(env: ArchEnv<'e>, seeds: &[&str]) -> Result<Self> {
    fs::create_dir_all(env.path_dir_out_lib())
      .with_context(|| format!("creating {}", env.path_dir_out_lib().display()))?;
    let mut queue: VecDeque<String> = VecDeque::new();
    let mut visited_sonames: HashSet<String> = HashSet::new();
    for seed in seeds {
      if visited_sonames.insert((*seed).to_string()) {
        queue.push_back((*seed).to_string());
      }
    }
    Ok(Self {
      env,
      queue,
      visited_paths: HashSet::new(),
      visited_sonames,
      count_captured: 0,
    })
  }

  /// Runs the pass to completion and returns how many libraries were taken from
  /// the host. Every library the walk reaches is examined and weighed against its
  /// bundled counterpart, and the walk follows the host's dependency list either
  /// way, since what the host stack reaches is the same question whichever copy
  /// wins. A name that resolves to no file — an optional dependency the host
  /// lacks — is skipped silently, as a missing optional library is normal. Two
  /// kinds of name are dropped before any disk lookup: the kernel-supplied
  /// pseudo-libraries that back no file, and the program loader, which is not a
  /// library the sandbox loader resolves by name. Consumes the pass, since a pass
  /// runs once.
  pub(crate) fn run(mut self) -> Result<usize> {
    while let Some(soname) = self.queue.pop_front() {
      if Self::is_vdso(&soname) || self.env.arch.is_runtime_linker(&soname) {
        continue;
      }
      let Some(path) = self.env.host_tree().lib(&soname)? else {
        continue;
      };
      if !self.visited_paths.insert(path.clone()) {
        continue;
      }
      let parsed = SharedObject::parse(&path)?;
      for needed in &parsed.needed {
        if self.visited_sonames.insert(needed.clone()) {
          self.queue.push_back(needed.clone());
        }
      }
      if self.decide_for(&soname, &path)? == Verdict::UseHost {
        self.emit_symlink(&soname, &path)?;
      }
    }
    Ok(self.count_captured)
  }

  /// Decides one host library against the rootfs's bundled copy. The bundled copy
  /// is the yardstick: a host library compatible enough to stand in for it is
  /// taken, one that isn't is left alone. When the rootfs has no counterpart
  /// there's nothing to preserve, so the host copy is taken. The comparison
  /// itself sets aside the private version namespaces that churn between releases
  /// without a real interface change, so that churn can't make a host copy look
  /// spuriously newer.
  fn decide_for(&self, soname: &str, path_host: &Path) -> Result<Verdict> {
    let Some(path_in_rootfs) = self.env.rootfs_tree().lib(soname)? else {
      return Ok(Verdict::UseHost);
    };
    Verdict::decide(&path_in_rootfs, path_host)
  }

  /// Links one host library into the architecture's captured-library directory.
  /// The link uses the library's loader-visible name and points at the host's
  /// real file — not where it sits on the host now, but where it will appear from
  /// inside the sandbox, beneath the host-bind prefix, since the loader follows
  /// the link far later and on the far side of that boundary. Any stale link from
  /// an earlier run under the same name is removed first, so a second run into
  /// the same output converges instead of failing.
  fn emit_symlink(&mut self, soname: &str, path_host: &Path) -> Result<()> {
    let target_in_sandbox = self.env.env.target_in_sandbox(path_host);
    let path_link = self.env.path_dir_out_lib().join(soname);
    let _ = fs::remove_file(&path_link);
    symlink(&target_in_sandbox, &path_link).with_context(|| format!("symlinking {}", path_link.display()))?;
    self.count_captured += 1;
    Ok(())
  }

  /// Whether a name is one of the kernel's virtual shared object aliases — a
  /// library the kernel maps into every process, backing no file on disk. Such a
  /// name is dropped before any host lookup, which could only fail, and there is
  /// nothing to capture anyway.
  fn is_vdso(soname: &str) -> bool {
    matches!(soname, "linux-vdso.so.1" | "linux-gate.so.1" | "linux-vdso32.so.1" | "linux-vdso64.so.1")
  }
}
