//! Program entry point: parses the command line and runs the operation it names.
//! The grammar and the dispatch live in the cli module and the host probing in
//! the dri module, so this layer only wires the two together.

use clap::Parser;

mod arch;
mod avail;
mod cli;
mod dri;
mod shared_object;
mod tree;

/// Parses the command line and runs the chosen command, handing its result back
/// as the program's own.
fn main() -> anyhow::Result<()> {
  cli::Cli::parse().cmd.run()
}
