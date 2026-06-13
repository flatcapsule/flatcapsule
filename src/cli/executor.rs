//! Runs the operation the parsed command line chose. Builds the read-only run
//! context from a few validated values and drives one capture per architecture,
//! or sends a read-only inspection to the diagnostics. The discovering, linking,
//! probing, and rendering live elsewhere; this layer only picks among them,
//! supplies their inputs, names the scope the reported lines hang under, and
//! prints to stderr what the run is doing.

use std::collections::HashSet;

use anyhow::{Context, Result};

use crate::arch::Arch;
use crate::capture::Capture;
use crate::env::ArchEnv;
use crate::icd::IcdRewriter;
use crate::manifest::{EntryManifest, Manifest};
use crate::outcome::LdLinuxPair;
use crate::seeds::{GPU_NVIDIA_PUBLIC, GPU_VENDOR_NEUTRAL, VULKAN_ICDS_MESA};
use crate::walk::walker::Walker;
use crate::{env, inspect};

use crate::internal::report::Report;

use super::parser::{AnalyzeAction, AnalyzeAudioArgs, AnalyzeGpuArgs, Cmd, GenerateArgs};

impl Cmd {
  /// Dispatches the parsed operation to its handler — the real capture, or the
  /// graphics or audio inspection — and returns whatever it reports so the entry
  /// point can turn it into an exit status.
  pub fn run(self) -> Result<()> {
    match self {
      Cmd::Generate(args) => args.run(),
      Cmd::Analyze { action } => match action {
        AnalyzeAction::Gpu(args) => args.run(),
        AnalyzeAction::Audio(args) => args.run(),
      },
    }
  }
}

impl GenerateArgs {
  /// Runs a capture: validates the paths into the run context (a bad rootfs,
  /// host, or prefix is refused here, not midway through a walk), settles which
  /// architectures are in scope — those named on the command line, else those the
  /// rootfs's loaders show it can run — and, for each, walks the GPU seed
  /// libraries to the closure they reach and hands that closure to the capture,
  /// printing the architectures and each one's tally to stderr.
  /// Once every architecture is through, the names they took are pooled into one
  /// set and the host's Vulkan driver manifests are reissued against it — the
  /// judgement is run-wide, so a driver taken for any architecture counts — and
  /// the manifest recording all of it is written under the output root, so a run
  /// that fails partway leaves none. Standard output stays empty: a capture
  /// leaves a tree and a record, not a report.
  pub fn run(self) -> Result<()> {
    let env = env::Env::from_paths(&self.rootfs, &self.host, &self.host_prefix.to_string_lossy(), &self.out)?;

    let arches = if self.arches.is_empty() {
      Arch::detect_in(&env.path_dir_rootfs)?
    } else {
      Arch::by_tuples(&self.arches)?
    };
    eprintln!("flatcapsule: arches: {}", arches.iter().map(|a| a.tuple).collect::<Vec<_>>().join(", "));

    let seeds: Vec<&str> = [GPU_VENDOR_NEUTRAL, VULKAN_ICDS_MESA, GPU_NVIDIA_PUBLIC].concat();
    let mut entries = Vec::new();
    let mut sonames_captured: HashSet<String> = HashSet::new();
    for arch in arches {
      let closure = Walker::new(env.narrow(arch), &seeds)
        .run()
        .with_context(|| format!("walk for {}", arch.tuple))?;
      let outcome = Capture::new(env.narrow(arch))
        .and_then(|capture| capture.run(&closure))
        .with_context(|| format!("capture for {}", arch.tuple))?;
      eprintln!("flatcapsule: {}: {} captured", arch.tuple, outcome.captured.len());
      sonames_captured.extend(outcome.captured);
      let pair = if outcome.libc_was_captured {
        Some(ld_linux_pair(env.narrow(arch))?)
      } else {
        None
      };
      entries.push(EntryManifest {
        tuple: arch.tuple.to_string(),
        path_dir_lib: format!("lib/{}", arch.tuple),
        path_file_ld_linux_override: pair.as_ref().map(|p| p.path_file_host.clone()),
        path_file_pt_interp: arch.pt_interp.to_string(),
        paths_file_pt_interp_aliases: arch.ld_linux_aliases.iter().map(|s| s.to_string()).collect(),
        path_file_pt_interp_canonical: pair.map(|p| p.path_file_rootfs),
      });
    }

    let path_dir_vulkan_icd = IcdRewriter::new(&env)
      .run(&sonames_captured)
      .context("reissuing Vulkan driver manifests")?
      .unwrap_or_default();

    Manifest {
      archs: entries,
      path_dir_vulkan_icd,
    }
    .write(&env.path_dir_out)?;
    eprintln!("flatcapsule: wrote manifest to {}", env.path_dir_out.join("manifest.json").display());
    Ok(())
  }
}

/// Resolves the matched loader pair, only called when the host C library was
/// taken: the bundled loader can't be trusted to start the program, so the host's
/// own loader and the rootfs path it stands in front of are both resolved to real
/// files and returned as one pair the consumer overrides the loader by. If either
/// side can't be resolved it's an error with the architecture named, since an
/// incomplete pair would crash every program before its entry point.
fn ld_linux_pair(env_arch: ArchEnv<'_>) -> Result<LdLinuxPair> {
  let host_real = env_arch
    .host_tree()
    .ld_linux()
    .with_context(|| format!("locating host ld-linux for {}", env_arch.arch.tuple))?;
  let rootfs_real = env_arch
    .rootfs_tree()
    .ld_linux()
    .with_context(|| format!("locating rootfs ld-linux destination for {}", env_arch.arch.tuple))?;
  Ok(LdLinuxPair {
    path_file_host: host_real.to_string_lossy().into_owned(),
    path_file_rootfs: rootfs_real.to_string_lossy().into_owned(),
  })
}

impl AnalyzeGpuArgs {
  /// Reports whether this host has a graphics stack worth capturing, and for
  /// which architectures, without changing anything. Uses the named
  /// architectures or the whole supported set (an unknown name is refused); per
  /// device, reports whether the matching userspace driver is present. Writes to
  /// stdout in the requested format.
  pub fn run(self) -> Result<()> {
    let arches = Arch::by_tuples(&self.arches)?;
    let cards = inspect::DriCard::enumerate()?;
    let analysis: Vec<inspect::AnalyzeCard> = cards
      .iter()
      .map(|card| inspect::AnalyzeCard::from_dri(card, &arches, &self.host))
      .collect();
    Report::render("analyze.gpu", &analysis, self.format)
  }
}

impl AnalyzeAudioArgs {
  /// Reports what an audio capture would find on this host, without changing
  /// anything: the running sound server, and per architecture whether the audio
  /// client libraries are present. Uses the named architectures or the whole
  /// supported set (an unknown name is refused). Writes to stdout in the
  /// requested format.
  pub fn run(self) -> Result<()> {
    let arches = Arch::by_tuples(&self.arches)?;
    let analysis = inspect::AnalyzeAudio::collect(&arches, &self.host);
    Report::render("analyze.audio", &analysis, self.format)
  }
}
