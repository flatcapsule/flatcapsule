//! Runs one capture in order: capture host libraries for each architecture,
//! then (when requested) rewrite the Vulkan ICDs and capture the audio stack,
//! then write the manifest. This module only sequences the steps and collects
//! their outputs into the manifest; the actual work — comparing libraries,
//! rewriting an ICD, detecting the sound server — lives in the subsystems it
//! calls.

use anyhow::{Context, Result};

use crate::arch::Arch;
use crate::env::Env;
use crate::icd;
use crate::manifest::Manifest;
use crate::outcome::{AudioOutcome, CapturePool};
use crate::seeds::{Kind, KindSet};

/// State for one capture run: the run context, which stacks to capture, the
/// architectures and seed libraries to start from, and the results collected
/// from each step.
pub struct Resolver<'e> {
  /// Run context (host path, rootfs path, output dir); read-only, shared by
  /// every step.
  env: &'e Env,
  /// Which stacks to capture: GPU, audio, or both.
  kinds: KindSet,
  /// Libraries each per-architecture dependency walk starts from. When both
  /// GPU and audio are requested the two lists are merged, so one walk covers
  /// both rather than retracing shared dependencies.
  seeds: Vec<&'static str>,
  /// Architectures to capture for, either given by the user or detected from
  /// the bundled rootfs.
  arches: Vec<&'static Arch>,
  /// Results collected so far: one per-architecture capture pass is folded in
  /// as it completes.
  captured: CapturePool,
  /// Where, relative to the output root, the reissued Vulkan driver manifests
  /// were written, folded in when that step completes.
  path_dir_vulkan_icd: String,
  /// What the audio pass produced: the emitted config, plugin, and mirror
  /// locations plus the detected sound server. None when audio was not
  /// captured.
  audio_outcome: Option<AudioOutcome>,
}

impl<'e> Resolver<'e> {
  /// Builds a `Resolver`, computing the seed libraries from `kinds` and
  /// resolving the architectures: the explicit list when given, otherwise
  /// those the bundled rootfs can run. Errors here (unknown architecture, or a
  /// rootfs that can run none) so the run fails before any capture work begins.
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
      path_dir_vulkan_icd: String::new(),
      audio_outcome: None,
    })
  }

  /// Runs the whole capture: capture host libraries for every architecture
  /// first (the later steps need to know what was taken), then rewrite the
  /// Vulkan ICDs and capture audio when those kinds were requested, then write
  /// the manifest. Any step's error aborts the run, so no manifest is written
  /// for a partial capture.
  pub fn run(&mut self) -> Result<()> {
    self.capture_closure()?;
    if self.kinds.wants(Kind::Gpu) {
      self.rewrite_icds()?;
    }
    if self.kinds.wants(Kind::Audio) {
      self.capture_audio()?;
    }
    self.write_manifest()?;
    Ok(())
  }

  /// Captures the shared library closure — the merged GPU+audio dependency
  /// walk that both kinds draw from, which is why this runs for every request,
  /// not just GPU ones. Each per-architecture pass gets an `Env` narrowed to
  /// one architecture, runs the pipeline against it, and folds the result into
  /// `captured`: the per-architecture manifest entry plus the set of libraries
  /// taken (which the ICD rewrite and audio pass read later). Each
  /// architecture's tally and loader override are printed to stderr.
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
  /// records where they were written. Runs after every architecture is
  /// captured because it acts on the full set of taken libraries. See `icd`
  /// for the rewrite itself.
  fn rewrite_icds(&mut self) -> Result<()> {
    self.path_dir_vulkan_icd = icd::IcdRewriter::new(self.env)
      .run(&self.captured)
      .context("ICD rewrite")?
      .unwrap_or_default();
    Ok(())
  }

  /// Captures the audio stack: relocates the bridge plugins, points ALSA at the
  /// host's sound server, and mirrors the audio data and firmware trees.
  /// Capturing the client libraries alone is not enough — those extra pieces
  /// are what let an unmodified client reach the host's audio. Stores the
  /// result (including the detected sound server) in `audio_outcome`. See
  /// `audio` for the steps.
  fn capture_audio(&mut self) -> Result<()> {
    let outcome = crate::audio::Pipeline::new(self.env)
      .run(&self.captured)
      .context("audio pipeline")?;
    eprintln!("flatcapsule: audio: detected server = {:?}", outcome.audio_server);
    self.audio_outcome = Some(outcome);
    Ok(())
  }

  /// Assembles the manifest from everything collected — per-architecture
  /// entries, the ICD directory, and the audio locations and detected server —
  /// and writes it under the output dir. Audio fields are set only when audio
  /// was captured. This is the producer side of the manifest contract: it
  /// records what was captured and where, not how to bind it.
  fn write_manifest(&self) -> Result<()> {
    let audio = self.audio_outcome.as_ref();
    let top = Manifest {
      archs: self.captured.archs.clone(),
      path_dir_vulkan_icd: self.path_dir_vulkan_icd.clone(),
      path_file_alsa_config: audio.and_then(|a| a.path_file_alsa_config.clone()),
      path_dir_alsa_plugin: audio.and_then(|a| a.path_dir_alsa_plugin.clone()),
      path_dir_spa_plugin: audio.and_then(|a| a.path_dir_spa_plugin.clone()),
      path_dir_alsa_data: audio.and_then(|a| a.path_dir_alsa_data.clone()),
      path_dir_pipewire_data: audio.and_then(|a| a.path_dir_pipewire_data.clone()),
      path_dir_alsa_topology: audio.and_then(|a| a.path_dir_alsa_topology.clone()),
      audio_server: audio.map(|a| a.audio_server),
    };
    top.write(&self.env.path_dir_out)?;
    eprintln!("flatcapsule: wrote manifest to {}", self.env.path_dir_out.join("manifest.json").display());
    Ok(())
  }
}
