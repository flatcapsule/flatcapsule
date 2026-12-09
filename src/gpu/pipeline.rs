//! Decides, for one architecture, which GPU libraries to take from the host and
//! which to leave to the bundled rootfs. The bundle cannot carry the host's GPU
//! userspace, since that userspace pairs with the running kernel and card. The
//! choice also happens per architecture, since 64- and 32-bit programs need
//! different files. Starting from the GPU entry points, it discovers the
//! reachable host libraries and compares each against its bundled counterpart.
//! If the host C library wins, it names that library's program loader alongside
//! it as a matched pair. The call returns one architecture's finished
//! description. Library comparison and binding belong elsewhere. This code
//! handles the sequencing from one architecture's seed list to its answer.

use anyhow::{Context, Result};

use crate::capture::Capture;
use crate::env::ArchEnv;
use crate::manifest::EntryManifest;
use crate::outcome::{GpuOutcome, LdLinuxPair};
use crate::seeds::Seed;
use crate::walk;

/// One architecture's GPU capture, bundled so it runs as a unit. Holds the run
/// context already narrowed to one architecture, plus the GPU entry-point
/// names the discovery starts from. From that pair the whole answer for this
/// architecture follows. The resolver builds one per architecture and runs
/// each.
pub struct Pipeline<'e> {
  /// The run context narrowed to this architecture, including its rootfs and
  /// host roots, the host-bind prefix, the output location, and the architecture
  /// metadata. This field borrows a view rather than owning the context. One
  /// context underlies every architecture, viewed one at a time.
  env: ArchEnv<'e>,
  /// The GPU entry-point names the discovery starts from: the vendor-neutral
  /// graphics and Vulkan surface plus the vendor libraries loaded by name,
  /// rather than declared as dependencies. A link-following discovery would miss
  /// those. This field borrows the list. The caller builds it once and reuses it
  /// across architectures.
  seeds: &'e [Seed],
}

impl<'e> Pipeline<'e> {
  /// Pairs an architecture-narrowed context with the seeds to discover from.
  /// This constructor gathers inputs and touches neither host nor rootfs until
  /// `run`.
  pub fn new(env: ArchEnv<'e>, seeds: &'e [Seed]) -> Self {
    Self { env, seeds }
  }

  /// Produces this architecture's finished description. It discovers the
  /// reachable host libraries from the entry points and compares each against
  /// its bundled counterpart. Each library comes from the host or stays with the
  /// rootfs. The result notes which ones the run took. Matched-pair rule for the
  /// C library applies when the run takes the host C library. The bundled loader
  /// can't start the program reliably, so the code locates the host loader. It
  /// then resolves the rootfs path that loader stands in front of to a real
  /// file. Both go on record so the consumer can override the loader. When the
  /// run leaves the C library to the rootfs, neither goes on record. Returns the
  /// per-architecture description plus the list of taken libraries. Any walk,
  /// classify, or loader-resolution failure surfaces with the architecture
  /// named.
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
    };
    Ok(GpuOutcome {
      entry,
      libs_captured: outcome.captured,
      count_aliases_preserved: outcome.aliases_preserved.len(),
    })
  }

  /// Resolves the matched loader pair, when the host C library came from the
  /// host. The bundled loader can't start the program reliably. This method
  /// resolves the host's own loader and the rootfs path that loader stands in
  /// front of to real files. Both return as one pair the consumer overrides the
  /// loader by. If either side fails to resolve, the error names the
  /// architecture. An incomplete pair would crash every program before its
  /// entry point.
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
