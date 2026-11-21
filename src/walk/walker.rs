//! Performs the dependency walk for one architecture: from a set of entry-point
//! libraries, expand across the host's dependency graph until every reachable
//! library is found, producing the raw inventory the later steps decide over. It
//! draws no host-vs-rootfs conclusions — only which libraries are reachable —
//! leaving every keep-or-replace decision to the step that consumes its result.

use std::collections::{HashSet, VecDeque};
use std::path::PathBuf;

use anyhow::Result;

use crate::env::ArchEnv;
use crate::seeds::Seed;
use crate::shared_object::SharedObject;

use super::Entry;

/// State for one architecture's walk: the architecture-narrowed run context
/// (used to resolve a library name to a host file), the queue of names still to
/// examine, the record of what's already seen, and the inventory taking shape.
/// The host graph has cycles — two libraries can depend on each other — so
/// tracking both seen names and seen files keeps the walk from looping or
/// listing a library twice. The architecture is fixed for the walk: each has its
/// own, and a name resolves to a different file per architecture, so mixing them
/// would corrupt the inventory.
pub(crate) struct Walker<'e> {
  env: ArchEnv<'e>,
  queue: VecDeque<String>,
  visited_paths: HashSet<PathBuf>,
  visited_sonames: HashSet<String>,
  closure: Vec<Entry>,
}

impl<'e> Walker<'e> {
  /// Primes a walk for one architecture from the given entry points — the exact
  /// names and globs that name a stack's userspace surface but that nothing in
  /// the closure formally depends on, so they'd never be reached on their own.
  /// An exact seed queues as written; a glob seed expands against this
  /// architecture's host search locations before anything is queued. Each name
  /// is queued once: the GPU and audio seed lists overlap, and a duplicate would
  /// be re-examined needlessly. Does not run the walk; only readies it.
  pub fn new(env: ArchEnv<'e>, seeds: &[Seed]) -> Self {
    let mut queue: VecDeque<String> = VecDeque::new();
    let mut visited_sonames: HashSet<String> = HashSet::new();
    for seed in seeds {
      match seed {
        Seed::Exact(name) => {
          if visited_sonames.insert((*name).to_string()) {
            queue.push_back((*name).to_string());
          }
        }
        Seed::Glob(pattern) => {
          let Ok(pattern) = glob::Pattern::new(*pattern) else {
            continue;
          };
          for name in env.host_tree().lib_names_matching(&pattern) {
            if visited_sonames.insert(name.clone()) {
              queue.push_back(name);
            }
          }
        }
      }
    }
    Self {
      env,
      queue,
      visited_paths: HashSet::new(),
      visited_sonames,
      closure: Vec::new(),
    }
  }

  /// Runs the walk to completion and returns the inventory: every host library
  /// reachable from the seeds, each as the matched name paired with the real
  /// file it resolved to. Names that resolve to no file — an optional dependency
  /// the host lacks — are skipped silently, since a missing optional library is
  /// normal. Two kinds of name are dropped before any disk lookup: the
  /// kernel-supplied pseudo-libraries that back no file, and the host's program
  /// loader, which travels separately as a matched pair with the C library.
  /// Returns the raw inventory the capture then compares against the bundled
  /// rootfs library by library.
  pub fn run(mut self) -> Result<Vec<Entry>> {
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
      self.closure.push(Entry {
        soname,
        path_host: path,
      });
    }
    Ok(self.closure)
  }

  /// Whether a name is one of the kernel's virtual shared object aliases — a
  /// library the kernel maps into every process, backing no file on disk. Such a
  /// name is dropped before any host lookup, which could only fail, and there is
  /// nothing to capture anyway.
  fn is_vdso(soname: &str) -> bool {
    matches!(soname, "linux-vdso.so.1" | "linux-gate.so.1" | "linux-vdso32.so.1" | "linux-vdso64.so.1")
  }
}
