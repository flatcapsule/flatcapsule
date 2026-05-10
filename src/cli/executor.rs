//! Runs the operation the parsed command line chose. Every operation is a
//! read-only inspection of a side of the host — the graphics cards it presents,
//! or the sound server and audio libraries it carries. The probing and the
//! rendering live elsewhere; this layer only picks among them, supplies their
//! inputs, and names the scope the reported lines hang under.

use anyhow::Result;

use crate::arch::Arch;
use crate::inspect;

use crate::internal::report::Report;

use super::parser::{AnalyzeAction, AnalyzeAudioArgs, AnalyzeGpuArgs, Cmd};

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
