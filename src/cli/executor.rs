//! Runs the operation the parsed command line chose. It builds the run context
//! shared across the capture from validated values, then either hands a real
//! capture to the resolver or sends a non-mutating inspection to the
//! diagnostics. The walking, comparing, capturing and rendering live elsewhere.
//! This layer picks among them and supplies their inputs. It prints to stderr
//! what the run does.

use anyhow::Result;

use crate::arch::Arch;
use crate::{env, inspect, resolver};

use crate::internal::report::Report;

use super::parser::{AnalyzeAction, AnalyzeAudioArgs, AnalyzeGpuArgs, Cmd, GenerateArgs};

impl Cmd {
  /// Dispatches the parsed operation to its handler and returns whatever it
  /// reports. The handler runs the real capture or the graphics or audio
  /// inspection. The entry point turns the report into an exit status.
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
  /// Runs a capture. It validates the paths into the run context (a bad rootfs,
  /// host or prefix gets refused here before any walk begins) and reduces the
  /// `--kind` choices to a definite set. It prints the chosen stacks to stderr
  /// and hands off to the resolver. Returns the resolver's result.
  pub fn run(self) -> Result<()> {
    let env = env::Env::from_paths(&self.rootfs, &self.host, &self.host_prefix.to_string_lossy(), &self.out)?;

    let kinds = self.kinds_resolve()?;
    eprintln!("flatcapsule: kinds: {}", kinds.label());

    resolver::Resolver::new(&env, kinds, &self.arches)?.run()
  }
}

impl AnalyzeGpuArgs {
  /// Reports whether this host has a graphics stack worth capturing and for
  /// which architectures. It changes nothing. It uses the architectures the
  /// caller named or the whole supported set (an unknown name gets refused).
  /// Per device, it reports whether the matching userspace driver exists. Writes
  /// to stdout in the requested format.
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
  /// Reports what an audio capture would find on this host without changing
  /// anything: the running sound server and per architecture whether the audio
  /// client libraries exist. It uses the architectures the caller named or the
  /// whole supported set (an unknown name gets refused). Writes to stdout in the
  /// requested format.
  pub fn run(self) -> Result<()> {
    let arches = Arch::by_tuples(&self.arches)?;
    let analysis = inspect::AnalyzeAudio::collect(&arches, &self.host);
    Report::render("analyze.audio", &analysis, self.format)
  }
}
