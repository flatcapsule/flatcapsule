//! Defines the command-line grammar, parses it, and runs the operation it names.
//! The one operation reports the graphics cards the host presents, so a run only
//! reads. Also holds the printing of that report, since there is a single place
//! the cards are shown and no renderer to hand them to yet.

use anyhow::Result;
use clap::{Parser, Subcommand};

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
  /// Inspect the host's GPU side: the cards present, and each one's kernel
  /// driver, maker, model and expected userspace driver.
  Gpu,
}

impl Cmd {
  /// Dispatches the parsed operation to its handler and returns whatever it
  /// reports, so the entry point can turn it into an exit status.
  pub fn run(self) -> Result<()> {
    match self {
      Cmd::Analyze { action } => match action {
        AnalyzeAction::Gpu => {
          cards_print(&DriCard::enumerate()?);
          Ok(())
        }
      },
    }
  }
}

/// Writes the discovered cards to stdout, one `path=value` line per fact, each
/// scoped by the command that produced it and the card's position in the report.
/// Fields go out in name order and identities are shown as the four-digit hex the
/// host publishes them as, so two runs on an unchanged machine read identically.
fn cards_print(cards: &[DriCard]) {
  if cards.is_empty() {
    println!("no graphics cards found");
    return;
  }
  for (i, card) in cards.iter().enumerate() {
    println!("analyze.gpu.{i}.device_id=0x{:04x}", card.device_id);
    println!("analyze.gpu.{i}.kernel_driver={}", card.kernel_driver);
    println!("analyze.gpu.{i}.path={}", card.path.display());
    println!("analyze.gpu.{i}.userspace={}", card.userspace);
    println!("analyze.gpu.{i}.vendor_id=0x{:04x}", card.vendor_id);
    println!("analyze.gpu.{i}.vendor_name={}", card.vendor_name);
  }
}
