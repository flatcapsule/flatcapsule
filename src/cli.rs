//! Defines the command-line grammar, parses it, and runs the operation it names.
//! The one operation reports the graphics cards the host presents, so a run only
//! reads. Also holds the printing of that report, since there is a single place
//! the cards are shown and no renderer to hand them to yet.

use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};

use crate::arch::Arch;
use crate::avail::AnalyzeCard;
use crate::dri::DriCard;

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
  /// anything. Pick the side of the host to look at.
  Analyze {
    #[command(subcommand)]
    action: AnalyzeAction,
  },
}

/// Which side of the host to inspect. Graphics is the only side answered for
/// now; the audio side is a separate stack asking a different question.
#[derive(Subcommand)]
pub enum AnalyzeAction {
  /// Inspect the host's GPU side: devices present, each one's vendor and kernel
  /// driver, and whether the matching userspace driver exists per architecture.
  Gpu(AnalyzeGpuArgs),
}

/// Arguments for the graphics inspection: the host filesystem and the
/// architectures to check. No rootfs and no output dir — inspection never writes.
#[derive(clap::Args)]
pub struct AnalyzeGpuArgs {
  /// Filesystem to treat as the host, where the GPU driver libraries are looked
  /// for (default `/`).
  #[arg(long, default_value = "/")]
  pub host: PathBuf,

  /// Architectures to report on (default every supported architecture).
  #[arg(long = "arch")]
  pub arches: Vec<String>,
}

impl Cmd {
  /// Dispatches the parsed operation to its handler and returns whatever it
  /// reports, so the entry point can turn it into an exit status.
  pub fn run(self) -> Result<()> {
    match self {
      Cmd::Analyze { action } => match action {
        AnalyzeAction::Gpu(args) => args.run(),
      },
    }
  }
}

impl AnalyzeGpuArgs {
  /// Reports whether this host has a graphics stack worth capturing, and for
  /// which architectures, without changing anything. Uses the named
  /// architectures or the whole supported set (an unknown name is refused); per
  /// device, reports whether the matching userspace driver is present. Writes to
  /// stdout.
  pub fn run(self) -> Result<()> {
    let arches = Arch::by_tuples(&self.arches)?;
    let cards = DriCard::enumerate()?;
    let analysis: Vec<AnalyzeCard> = cards
      .iter()
      .map(|card| AnalyzeCard::from_dri(card, &arches, &self.host))
      .collect();
    cards_print(&analysis);
    Ok(())
  }
}

/// Writes the report to stdout, one `path=value` line per fact, each scoped by
/// the command that produced it and the card's position in the report. Fields go
/// out in name order and a list is written one element per line under its own
/// index, so two runs on an unchanged machine read identically and an empty list
/// writes nothing at all. A fact the host could not supply is left out entirely
/// rather than written with an empty value, which would read as a real answer.
fn cards_print(cards: &[AnalyzeCard]) {
  if cards.is_empty() {
    println!("no graphics cards found");
    return;
  }
  for (i, card) in cards.iter().enumerate() {
    for (j, entry) in card.archs.iter().enumerate() {
      for (k, soname) in entry.missing.iter().enumerate() {
        println!("analyze.gpu.{i}.archs.{j}.missing.{k}={soname}");
      }
      for (k, soname) in entry.present.iter().enumerate() {
        println!("analyze.gpu.{i}.archs.{j}.present.{k}={soname}");
      }
      println!("analyze.gpu.{i}.archs.{j}.tuple={}", entry.tuple);
    }
    println!("analyze.gpu.{i}.device_id={}", card.device_id);
    if let Some(version) = &card.driver_version {
      println!("analyze.gpu.{i}.driver_version={version}");
    }
    println!("analyze.gpu.{i}.kernel_driver={}", card.kernel_driver);
    println!("analyze.gpu.{i}.path={}", card.path);
    println!("analyze.gpu.{i}.userspace={}", card.userspace);
    println!("analyze.gpu.{i}.vendor_id={}", card.vendor_id);
    println!("analyze.gpu.{i}.vendor_name={}", card.vendor_name);
  }
}
