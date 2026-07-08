//! Decides, for one architecture, which GPU libraries to take from the host and
//! which to leave to the bundled rootfs. (The host's GPU userspace can't be
//! bundled — it's paired to the running kernel and card — and the choice must be
//! made per architecture, since 64- and 32-bit programs need different files.)
//! Starting from the GPU entry points, it discovers the reachable host
//! libraries, compares each against its bundled counterpart, and — if the host C
//! library wins — names its program loader alongside it as a matched pair. The
//! result is one architecture's finished description. How libraries are compared
//! and bound later lives elsewhere; this is only the sequencing from one
//! architecture's seed list to its answer.

use anyhow::{Context, Result};

use crate::capture::Capture;
use crate::env::ArchEnv;
use crate::manifest::EntryManifest;
use crate::outcome::{GpuOutcome, LdLinuxPair};
use crate::walk;

/// One architecture's GPU capture, bundled so it can be run as a unit. Holds the
/// run context already narrowed to one architecture, plus the GPU entry-point
/// names the discovery starts from — from that pair the whole answer for this
/// architecture follows. The resolver builds one per architecture and runs each.
pub struct Pipeline<'e> {
  /// The run context narrowed to this architecture — its rootfs and host roots,
  /// the host-bind prefix, the output location, and the architecture metadata.
  /// A borrowing view, not an owner: one context underlies every architecture,
  /// viewed one at a time.
  env: ArchEnv<'e>,
  /// The GPU entry-point names the discovery starts from — the vendor-neutral
  /// graphics and Vulkan surface plus the vendor libraries loaded by name rather
  /// than declared as dependencies, which a link-following discovery would miss.
  /// Borrowed from the caller, who builds the list once and reuses it across
  /// architectures.
  seeds: &'e [&'e str],
}

impl<'e> Pipeline<'e> {
  /// Pairs an architecture-narrowed context with the seeds to discover from.
  /// Only gathers inputs; no host or rootfs is touched until `run`.
  pub fn new(env: ArchEnv<'e>, seeds: &'e [&'e str]) -> Self {
    Self { env, seeds }
  }

  /// Produces this architecture's finished description. Discovers the reachable
  /// host libraries from the entry points, compares each against its bundled
  /// counterpart and takes it from the host or leaves it to the rootfs, and
  /// notes which were taken. Matched-pair rule for the C library: when the host
  /// C library is taken, the bundled loader can't be trusted to start the
  /// program, so the host loader is located and the rootfs path it stands in
  /// front of is resolved to a real file — both recorded so the consumer can
  /// override the loader. When the C library is not taken, neither is recorded.
  /// Returns the per-architecture description plus the list of taken libraries.
  /// Any walk, classify, or loader-resolution failure is reported with the
  /// architecture named.
  pub fn run(self) -> Result<GpuOutcome> {
    let closure = walk::walker::Walker::new(self.env, self.seeds)
      .run()
      .with_context(|| format!("walking closure for {}", self.env.arch.tuple))?;

    let capture = Capture::new(self.env)?;
    let outcome = capture
      .run(&closure)
      .with_context(|| format!("capture for {}", self.env.arch.tuple))?;

    let pair = if outcome.libc_was_captured {
      Some(self.ld_linux_pair()?)
    } else {
      None
    };

    let arch = self.env.arch;
    let entry = EntryManifest {
      tuple: arch.tuple.to_string(),
      path_dir_lib: format!("lib/{}", arch.tuple),
      path_file_ld_linux_override: pair.as_ref().map(|p| p.path_file_host.clone()),
      path_file_pt_interp: arch.pt_interp.to_string(),
      paths_file_pt_interp_aliases: arch.ld_linux_aliases.iter().map(|s| s.to_string()).collect(),
      path_file_pt_interp_canonical: pair.map(|p| p.path_file_rootfs),
      paths_dir_spa_plugin_aliases: arch.spa_plugin_dirs_aliases.iter().map(|s| s.to_string()).collect(),
      paths_dir_alsa_plugin_aliases: arch.alsa_plugin_dirs_aliases.iter().map(|s| s.to_string()).collect(),
    };
    Ok(GpuOutcome {
      entry,
      libs_captured: outcome.captured,
      count_aliases_preserved: outcome.aliases_preserved.len(),
    })
  }

  /// Resolves the matched loader pair, only when the host C library was taken:
  /// the bundled loader can't be trusted to start the program, so the host's own
  /// loader and the rootfs path it stands in front of are both resolved to real
  /// files and returned as one pair the consumer overrides the loader by. If
  /// either side can't be resolved it's an error with the architecture named,
  /// since an incomplete pair would crash every program before its entry point.
  fn ld_linux_pair(&self) -> Result<LdLinuxPair> {
    let host_real = self
      .env
      .host_tree()
      .ld_linux()
      .with_context(|| format!("locating host ld-linux for {}", self.env.arch.tuple))?;
    let rootfs_real = self
      .env
      .rootfs_tree()
      .ld_linux()
      .with_context(|| format!("locating rootfs ld-linux destination for {}", self.env.arch.tuple))?;
    Ok(LdLinuxPair {
      path_file_host: host_real.to_string_lossy().into_owned(),
      path_file_rootfs: rootfs_real.to_string_lossy().into_owned(),
    })
  }
}
