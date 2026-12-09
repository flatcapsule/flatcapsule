//! Performs the dependency walk for one architecture. From a set of entry-point
//! libraries it expands across the host's dependency graph until it reaches every
//! reachable library, and produces the raw inventory the later steps decide over.
//! It draws no host-vs-rootfs conclusions and reports which libraries it reached,
//! leaving every keep-or-replace decision to the step that consumes its result.

use std::collections::{HashSet, VecDeque};
use std::path::PathBuf;

use anyhow::Result;

use crate::env::ArchEnv;
use crate::seeds::Seed;
use crate::shared_object::SharedObject;

use super::Entry;

/// State for one architecture's walk. It holds the architecture-narrowed run
/// context that resolves a library name against a host file. It also holds the
/// queue of names still awaiting examination and the record of names already
/// seen. A final field collects the inventory as it takes shape. The host graph
/// has cycles, so two libraries can depend on each other. Tracking both seen names
/// and seen files stops the walk from looping or listing a library twice. Each
/// architecture pins this state because a name resolves to a different file per
/// architecture and mixing them would corrupt the inventory.
pub(crate) struct Walker<'e> {
  env: ArchEnv<'e>,
  queue: VecDeque<String>,
  visited_paths: HashSet<PathBuf>,
  visited_sonames: HashSet<String>,
  closure: Vec<Entry>,
}

impl<'e> Walker<'e> {
  /// Primes a walk for one architecture from the entry points, the exact names
  /// and globs that name a stack's userspace surface but that nothing in the
  /// closure formally depends on. Those seeds never surface on their own. An
  /// exact seed queues as written, while a glob seed expands against this
  /// architecture's host search locations before anything joins the queue. Each
  /// name enters the queue once: the GPU and audio seed lists overlap, and a
  /// duplicate would cost a needless re-examination. It does not run the walk
  /// here and readies it for a later call.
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

  /// Runs the walk until the queue empties and returns the inventory. That
  /// inventory lists every host library reachable from the seeds, each as the
  /// matched name paired with the real file it resolved to. A name that resolves
  /// to no file, such as an optional dependency the host lacks, disappears
  /// without complaint, since a missing optional library looks normal. The walk
  /// also drops the kernel-supplied pseudo-libraries that back no file and the
  /// host's program loader, which travels separately as a matched pair with the C
  /// library. The result supplies the raw inventory the capture then compares
  /// against the bundled rootfs library by library.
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

  /// Whether a name belongs to the kernel's virtual shared object aliases, a
  /// library the kernel maps for every process and that backs no file on disk.
  /// The walk drops such a name before any host lookup, which would fail, and
  /// leaves nothing to capture anyway.
  fn is_vdso(soname: &str) -> bool {
    matches!(soname, "linux-vdso.so.1" | "linux-gate.so.1" | "linux-vdso32.so.1" | "linux-vdso64.so.1")
  }
}
