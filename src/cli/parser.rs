//! Defines the command-line grammar and parses it into validated values for the
//! rest of the program. The grammar declares each subcommand together with its
//! options and their defaults. It performs the checking that needs nothing but
//! the words: syntax and obvious contradictions. Anything that needs the host or
//! rootfs waits for a downstream decision. It knows nothing of dependency walks,
//! comparison, or the manifest.

use std::path::PathBuf;

use anyhow::{Result, bail};
use clap::{Parser, Subcommand};

use crate::internal::report::Format;
use crate::seeds::{Kind, KindSet};

/// A parsed flatcapsule invocation. The entry point parses this, then runs the
/// chosen `cmd`.
#[derive(Parser)]
#[command(name = "flatcapsule", about, long_about = None, version)]
pub struct Cli {
  /// The operation this invocation asked for.
  #[command(subcommand)]
  pub cmd: Cmd,
}

/// What flatcapsule can do. The arms differ in kind: `Generate` writes output,
/// while `Analyze` reads. The parse of the command line settles whether a run
/// may write.
#[derive(Subcommand)]
pub enum Cmd {
  /// Capture the host's GPU and audio userspace into per-arch symlink trees,
  /// generated config, mirrored data, and a manifest. The sole operation that
  /// writes output.
  Generate(GenerateArgs),
  /// Inspect the host without writing or a rootfs, showing what a capture would
  /// find. Pick the GPU or audio side.
  Analyze {
    #[command(subcommand)]
    action: AnalyzeAction,
  },
}

/// Which side of the host to inspect. Graphics and audio form separate stacks
/// answering different questions, so the user picks the one they care about.
#[derive(Subcommand)]
pub enum AnalyzeAction {
  /// Inspect the host's GPU side. The report lists the devices present, with
  /// each one's vendor and kernel driver. It also asks whether the matching
  /// userspace driver exists per architecture.
  Gpu(AnalyzeGpuArgs),
  /// Inspect the host's audio side: the running sound server, and whether the
  /// audio client libraries exist per architecture.
  Audio(AnalyzeAudioArgs),
}

/// Arguments for the graphics inspection name the host filesystem and the
/// output format, while callers pick the architectures to check. Inspection
/// writes nothing, so it takes no rootfs and no output dir.
#[derive(clap::Args)]
pub struct AnalyzeGpuArgs {
  /// Filesystem to treat as the host, where the GPU driver libraries live
  /// (default `/`).
  #[arg(long, default_value = "/")]
  pub host: PathBuf,

  /// Architectures to report on (default every supported architecture).
  #[arg(long = "arch")]
  pub arches: Vec<String>,

  /// Output format: `plain` (default) or `json`.
  #[arg(long, value_enum, default_value = "plain")]
  pub format: Format,
}

/// Arguments for the audio inspection name the host filesystem and the output
/// format, while callers pick the architectures to check. Like the graphics
/// inspection, this one writes nothing, so it takes no rootfs and no output
/// dir.
#[derive(clap::Args)]
pub struct AnalyzeAudioArgs {
  /// Filesystem to treat as the host, where the audio client libraries live
  /// (default `/`). Detection always reads the sound server from the live
  /// session, regardless of this path.
  #[arg(long, default_value = "/")]
  pub host: PathBuf,

  /// Architectures to report on (default every supported architecture).
  #[arg(long = "arch")]
  pub arches: Vec<String>,

  /// Output format: `plain` (default) or `json`.
  #[arg(long, value_enum, default_value = "plain")]
  pub format: Format,
}

/// Arguments for a capture. They build the run context and settle the capture
/// choices: which architectures and which stacks. They state what to compare
/// against (`rootfs`) and where to write (`out`). They also name where the
/// sandbox will expose the captured libraries (`host_prefix`).
#[derive(clap::Args)]
pub struct GenerateArgs {
  /// The application's bundled rootfs to compare against, with writes forbidden.
  /// Each host library meets this tree's copy in the comparison.
  #[arg(value_name = "ROOTFS")]
  pub rootfs: PathBuf,

  /// Output directory for the per-arch symlink trees, generated config, mirrored
  /// data, and the manifest.
  #[arg(value_name = "OUT")]
  pub out: PathBuf,

  /// Filesystem to treat as the host, the source of the real driver and
  /// sound-stack libraries (default `/`).
  #[arg(long, default_value = "/")]
  pub host: PathBuf,

  /// Sandbox-side path where the host filesystem appears at runtime (default
  /// `/run/host`). Captured libraries become symlinks under this prefix.
  /// Callers must pass an absolute path.
  #[arg(long, default_value = "/run/host")]
  pub host_prefix: PathBuf,

  /// Architectures to capture for (default those the rootfs's loaders show it
  /// can run).
  #[arg(long = "arch")]
  pub arches: Vec<String>,

  /// Stacks to capture: `gpu`, `audio`, or `all` (default). `all` admits no
  /// other value.
  #[arg(long = "kind", value_enum)]
  pub kinds: Vec<GenerateKind>,
}

/// One value for `--kind`. The user may give more than one, and together they
/// name the stacks to capture. Graphics and audio form separate stacks with
/// separate pipelines. `all` bundles both for convenience.
#[derive(Clone, Copy, clap::ValueEnum, PartialEq, Eq)]
pub enum GenerateKind {
  /// Capture the graphics stack alone.
  Gpu,
  /// Capture the audio stack alone.
  Audio,
  /// Capture every stack, same as gpu + audio (default).
  All,
}

impl GenerateArgs {
  /// Reduces the repeated, possibly-empty `--kind` choices to a definite set.
  /// Empty means all, and specific choices mean those given. `all` means
  /// everything but stands alone, since pairing it with a narrower choice fails
  /// here rather than yielding a wrong capture without warning. The result
  /// never comes out empty, so downstream can assume at least one stack.
  pub fn kinds_resolve(&self) -> Result<KindSet> {
    let kinds = &self.kinds;
    if kinds.contains(&GenerateKind::All) {
      if kinds.iter().any(|k| !matches!(k, GenerateKind::All)) {
        bail!("--kind=all is mutually exclusive with --kind=gpu and --kind=audio");
      }
      return Ok(KindSet::all());
    }
    // The code above handles `All`, so the narrow choices remain. Mapping
    // `All` to None here keeps the match total.
    let chosen: Vec<Kind> = kinds
      .iter()
      .filter_map(|k| match k {
        GenerateKind::Gpu => Some(Kind::Gpu),
        GenerateKind::Audio => Some(Kind::Audio),
        GenerateKind::All => None,
      })
      .collect();
    Ok(KindSet::of(&chosen))
  }
}
