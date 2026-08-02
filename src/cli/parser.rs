//! Defines the command-line grammar and parses it into validated values for the
//! rest of the program: the subcommands, their options, and defaults. Does only
//! the checking that needs nothing but the words — syntax and obvious
//! contradictions; anything that needs the host or rootfs is decided
//! downstream. Knows nothing of dependency walks, comparison, or the manifest.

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

/// What flatcapsule can be asked to do. The arms differ in kind: `Generate`
/// writes output, `Analyze` only reads — so whether a run may write is decided
/// the moment the command line is parsed.
#[derive(Subcommand)]
pub enum Cmd {
  /// Capture the host's GPU and audio userspace into per-arch symlink trees,
  /// generated config, mirrored data, and a manifest. The only operation that
  /// writes output.
  Generate(GenerateArgs),
  /// Inspect the host read-only — what a capture would find — without a rootfs
  /// or writing anything. Pick the GPU or audio side.
  Analyze {
    #[command(subcommand)]
    action: AnalyzeAction,
  },
}

/// Which side of the host to inspect. Graphics and audio are separate stacks
/// answering different questions, so the user picks the one they care about.
#[derive(Subcommand)]
pub enum AnalyzeAction {
  /// Inspect the host's GPU side: devices present, each one's vendor and kernel
  /// driver, and whether the matching userspace driver exists per architecture.
  Gpu(AnalyzeGpuArgs),
  /// Inspect the host's audio side: the running sound server, and whether the
  /// audio client libraries exist per architecture.
  Audio(AnalyzeAudioArgs),
}

/// Arguments for the graphics inspection: the host filesystem, the
/// architectures to check, and the output format. No rootfs and no output dir —
/// inspection never writes.
#[derive(clap::Args)]
pub struct AnalyzeGpuArgs {
  /// Filesystem to treat as the host, where the GPU driver libraries are looked
  /// for (default `/`).
  #[arg(long, default_value = "/")]
  pub host: PathBuf,

  /// Architectures to report on (default every supported architecture).
  #[arg(long = "arch")]
  pub arches: Vec<String>,

  /// Output format: `plain` (default) or `json`.
  #[arg(long, value_enum, default_value = "plain")]
  pub format: Format,
}

/// Arguments for the audio inspection: the host filesystem, the architectures
/// to check, and the output format. Like the graphics inspection, it never
/// writes.
#[derive(clap::Args)]
pub struct AnalyzeAudioArgs {
  /// Filesystem to treat as the host, where the audio client libraries are
  /// looked for (default `/`). The sound server is always detected from the
  /// live session, regardless of this path.
  #[arg(long, default_value = "/")]
  pub host: PathBuf,

  /// Architectures to report on (default every supported architecture).
  #[arg(long = "arch")]
  pub arches: Vec<String>,

  /// Output format: `plain` (default) or `json`.
  #[arg(long, value_enum, default_value = "plain")]
  pub format: Format,
}

/// Arguments for a capture. From these the run context is built and the capture
/// choices are set: which architectures and which stacks. States what to compare
/// against (`rootfs`), where to write (`out`), and where the captured libraries
/// will be found inside the sandbox (`host_prefix`).
#[derive(clap::Args)]
pub struct GenerateArgs {
  /// The application's bundled rootfs to compare against (read-only). Each host
  /// library is weighed against this tree's copy.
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

  /// Sandbox-side path where the host filesystem is mounted at runtime (default
  /// `/run/host`). Captured libraries are symlinks under this prefix; must be
  /// absolute.
  #[arg(long, default_value = "/run/host")]
  pub host_prefix: PathBuf,

  /// Architectures to capture for (default those the rootfs's loaders show it
  /// can run).
  #[arg(long = "arch")]
  pub arches: Vec<String>,

  /// Stacks to capture: `gpu`, `audio`, or `all` (default). `all` cannot be
  /// combined with the others.
  #[arg(long = "kind", value_enum)]
  pub kinds: Vec<GenerateKind>,
}

/// One value for `--kind`. The user may give several; together they name the
/// stacks to capture. Graphics and audio are separate stacks with separate
/// pipelines; `all` is a convenience for both.
#[derive(Clone, Copy, clap::ValueEnum, PartialEq, Eq)]
pub enum GenerateKind {
  /// Capture only the graphics stack.
  Gpu,
  /// Capture only the audio stack.
  Audio,
  /// Capture every stack — same as gpu + audio (default).
  All,
}

impl GenerateArgs {
  /// Reduces the repeated, possibly-empty `--kind` choices to a definite set.
  /// Empty means all; specific choices mean exactly those; `all` means
  /// everything, but only on its own — pairing it with a narrower choice is
  /// refused here rather than producing a silently wrong capture. The result is
  /// never empty, so downstream can assume at least one stack.
  pub fn kinds_resolve(&self) -> Result<KindSet> {
    let kinds = &self.kinds;
    if kinds.contains(&GenerateKind::All) {
      if kinds.iter().any(|k| !matches!(k, GenerateKind::All)) {
        bail!("--kind=all is mutually exclusive with --kind=gpu and --kind=audio");
      }
      return Ok(KindSet::all());
    }
    // `All` is handled above, so only the narrow choices remain; mapping `All`
    // to None here keeps the match total.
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
