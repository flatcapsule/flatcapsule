//! Runs one capture in order. It first captures host libraries for each
//! architecture. When requested, it rewrites the Vulkan ICDs and captures the
//! audio stack. At the end it writes the manifest. This module sequences the steps
//! and collects their outputs into the manifest. The subsystems it calls do the
//! actual work, such as comparing libraries and rewriting an ICD. Sound-server
//! detection also belongs there.

use anyhow::{Context, Result};

use crate::arch::Arch;
use crate::env::Env;
use crate::icd;
use crate::manifest::{AudioInfo, Bind, Manifest};
use crate::outcome::{AudioOutcome, CapturePool};
use crate::seeds::{Kind, KindSet, Seed};

/// State for one capture run. It carries the run context and records which
/// stacks to capture. It also tracks the architectures and the seed libraries to
/// start from. The results collected from each step gather here too.
pub struct Resolver<'e> {
  /// Run context (host path, rootfs path, output dir), opened for reading and
  /// shared by every step.
  env: &'e Env,
  /// Which stacks to capture: GPU, audio, or both.
  kinds: KindSet,
  /// Libraries each per-architecture dependency walk starts from. When the user
  /// requests both GPU and audio, the code merges the two lists, so one walk
  /// covers both rather than retracing shared dependencies.
  seeds: Vec<Seed>,
  /// Architectures to capture for, either given by the user or detected from
  /// the bundled rootfs.
  arches: Vec<&'static Arch>,
  /// Results collected so far. Each per-architecture capture pass folds in as
  /// it completes.
  captured: CapturePool,
  /// The manifest's bind list, folded in as each step completes.
  binds: Vec<Bind>,
  /// What the audio pass produced. None when the run skipped audio.
  audio_outcome: Option<AudioOutcome>,
}

impl<'e> Resolver<'e> {
  /// Builds a `Resolver`, computing the seed libraries from `kinds` and
  /// resolving the architectures. The explicit list takes precedence when
  /// present, otherwise the code uses those the bundled rootfs can run. An error
  /// here (an unknown architecture, or a rootfs that can run none) stops the
  /// run before any capture work begins.
  pub fn new(env: &'e Env, kinds: KindSet, arches_explicit: &[String]) -> Result<Self> {
    let seeds = kinds.seeds();
    let arches: Vec<&'static Arch> = if arches_explicit.is_empty() {
      Arch::detect_in(&env.path_dir_rootfs)?
    } else {
      Arch::by_tuples(arches_explicit)?
    };
    Ok(Self {
      env,
      kinds,
      seeds,
      arches,
      captured: CapturePool::new(),
      binds: Vec::new(),
      audio_outcome: None,
    })
  }

  /// Runs the whole capture. It first captures host libraries for every
  /// architecture. The later steps need to know what the run took. It then
  /// rewrites the Vulkan ICDs and arranges the GBM backends. When the user
  /// requests those kinds, it captures audio as well. At the end it writes the
  /// manifest. Any step's error aborts the run, so a partial capture never
  /// writes a manifest.
  pub fn run(&mut self) -> Result<()> {
    self.capture_closure()?;
    if self.kinds.wants(Kind::Gpu) {
      self.rewrite_icds()?;
      self.relocate_gbm()?;
    }
    if self.kinds.wants(Kind::Audio) {
      self.capture_audio()?;
    }
    self.write_manifest()?;
    Ok(())
  }

  /// Captures the shared library closure, the merged GPU+audio dependency walk
  /// that both kinds draw from. That walk explains the run on every request,
  /// including ones that omit GPU. Each per-architecture pass gets an `Env`
  /// narrowed to one architecture and runs the pipeline against it. The pass
  /// folds the result into `captured`: the per-architecture manifest entry plus
  /// the set of libraries taken, which the ICD rewrite and audio pass read
  /// later. Each architecture's tally and loader override print to stderr.
  fn capture_closure(&mut self) -> Result<()> {
    eprintln!("flatcapsule: arches: {}", self.arches.iter().map(|a| a.tuple).collect::<Vec<_>>().join(", "));

    for arch in &self.arches {
      let env_arch = self.env.narrow(arch);

      let outcome = crate::gpu::Pipeline::new(env_arch, &self.seeds)
        .run()
        .with_context(|| format!("gpu pipeline for {}", arch.tuple))?;

      eprintln!(
        "flatcapsule: {}: {} captured, {} aliases preserved, ld-linux override = {}",
        arch.tuple,
        outcome.libs_captured.len(),
        outcome.count_aliases_preserved,
        outcome
          .entry
          .path_file_ld_linux_override
          .as_deref()
          .unwrap_or("(not needed)"),
      );

      self.captured.absorb(outcome);
    }
    Ok(())
  }

  /// Rewrites the host's Vulkan ICD manifests for the captured drivers and
  /// folds the resulting mount into `binds`. It runs after every architecture
  /// capture, because it acts on the full set of taken libraries. See `icd` for
  /// the rewrite.
  fn rewrite_icds(&mut self) -> Result<()> {
    let bind = icd::IcdRewriter::new(self.env)
      .run(&self.captured)
      .context("ICD rewrite")?;
    self.binds.extend(bind);
    Ok(())
  }

  /// Arranges the captured GBM backends and folds the resulting mounts into
  /// `binds`. It runs after every architecture capture. The choice of each
  /// architecture determines whether a backend goes out. See `gpu::Relocation`
  /// for the arrangement.
  fn relocate_gbm(&mut self) -> Result<()> {
    let binds = crate::gpu::Relocation::new(self.env)
      .run(&self.captured)
      .context("GBM backend relocation")?;
    self.binds.extend(binds);
    Ok(())
  }

  /// Captures the audio stack. It relocates the bridge plugins and points ALSA
  /// at the host's sound server. It also mirrors the audio data and firmware
  /// trees. Client-library capture alone cannot complete the job, since those
  /// extra pieces let an unmodified client reach the host's audio. The pass
  /// folds its mounts into `binds` and keeps the detected server for the
  /// manifest's audio record. See `audio` for the steps.
  fn capture_audio(&mut self) -> Result<()> {
    let outcome = crate::audio::Pipeline::new(self.env)
      .run(&self.captured)
      .context("audio pipeline")?;
    eprintln!("flatcapsule: audio: detected server = {:?}", outcome.audio_server);
    self.binds.extend(outcome.binds.iter().cloned());
    self.audio_outcome = Some(outcome);
    Ok(())
  }

  /// Assembles the manifest from everything collected and writes it under the
  /// output dir. The audio record appears when the run captured audio. This
  /// method produces the producer side of the manifest contract. It states what
  /// the run captured and every mount it requires. The consumer decides how to
  /// perform a mount.
  fn write_manifest(&self) -> Result<()> {
    let top = Manifest {
      archs: self.captured.archs.clone(),
      binds: self.binds.clone(),
      audio: self
        .audio_outcome
        .as_ref()
        .map(|a| AudioInfo { server: a.audio_server }),
    };
    top.write(&self.env.path_dir_out)?;
    eprintln!("flatcapsule: wrote manifest to {}", self.env.path_dir_out.join("manifest.json").display());
    Ok(())
  }
}
