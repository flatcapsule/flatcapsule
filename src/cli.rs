//! Defines the command-line grammar, parses it, and runs the operation it names.
//! Both operations report on a side of the host — the graphics cards it presents,
//! or the sound server and audio libraries it carries — so a run only reads. The
//! reports themselves go out through the shared renderer, so this layer only picks
//! the operation, supplies its inputs, and names the scope its lines hang under.

use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};

use crate::arch::Arch;
use crate::avail::{AnalyzeAudio, AnalyzeCard};
use crate::dri::DriCard;
use crate::internal::report::{Format, Report};

/// A parsed flatcapsule invocation. The entry point parses this, then runs the
/// chosen `cmd`.
#[derive(Parser)]
#[command(name = "flatcapsule", about, long_about = None, version)]
pub struct Cli {
  /// The operation this invocation asked for.
  #[command(subcommand)]
  pub cmd: Cmd,
}

/// What flatcapsule can be asked to do. Only inspection exists so far, so every
/// invocation is read-only.
#[derive(Subcommand)]
pub enum Cmd {
  /// Inspect the host read-only — what a capture would find — without writing
  /// anything. Pick the GPU or audio side.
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

impl Cmd {
  /// Dispatches the parsed operation to its handler and returns whatever it
  /// reports, so the entry point can turn it into an exit status.
  pub fn run(self) -> Result<()> {
    match self {
      Cmd::Analyze { action } => match action {
        AnalyzeAction::Gpu(args) => args.run(),
        AnalyzeAction::Audio(args) => args.run(),
      },
    }
  }
}

impl AnalyzeGpuArgs {
  /// Reports whether this host has a graphics stack worth capturing, and for
  /// which architectures, without changing anything. Uses the named
  /// architectures or the whole supported set (an unknown name is refused); per
  /// device, reports whether the matching userspace driver is present. Writes to
  /// stdout in the requested format.
  pub fn run(self) -> Result<()> {
    let arches = Arch::by_tuples(&self.arches)?;
    let cards = DriCard::enumerate()?;
    let analysis: Vec<AnalyzeCard> = cards
      .iter()
      .map(|card| AnalyzeCard::from_dri(card, &arches, &self.host))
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
    let analysis = AnalyzeAudio::collect(&arches, &self.host);
    Report::render("analyze.audio", &analysis, self.format)
  }
}
