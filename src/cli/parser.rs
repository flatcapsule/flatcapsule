//! Defines the command-line grammar and parses it into validated values for the
//! rest of the program: the subcommands, their options, and defaults. Does only
//! the checking that needs nothing but the words — syntax and obvious
//! contradictions; anything that needs the host is decided downstream.

use std::path::PathBuf;

use clap::{Parser, Subcommand};

use crate::internal::report::Format;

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
