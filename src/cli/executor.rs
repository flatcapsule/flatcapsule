//! Runs the operation the parsed command line chose. Builds the read-only run
//! context from a few validated values and either hands a real capture to the
//! resolver or sends a read-only inspection to the diagnostics. The walking,
//! comparing, capturing, and rendering live elsewhere; this layer only picks
//! among them, supplies their inputs, and prints to stderr what the run is
//! doing.

use anyhow::Result;

use crate::arch::Arch;
use crate::{env, inspect, resolver};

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
  /// host, or prefix is refused here, not midway through a walk), reduces the
  /// `--kind` choices to a definite set, prints the chosen stacks to stderr, and
  /// hands off to the resolver. Returns the resolver's result.
  pub fn run(self) -> Result<()> {
    let env = env::Env::from_paths(&self.rootfs, &self.host, &self.host_prefix.to_string_lossy(), &self.out)?;

    let kinds = self.kinds_resolve()?;
    eprintln!("flatcapsule: kinds: {}", kinds.label());

    resolver::Resolver::new(&env, kinds, &self.arches)?.run()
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
