//! Program entry point: parses the command line and runs the operation it names.
//! The grammar and the dispatch live in the cli module and the host probing in
//! the dri module, so this layer only wires the two together.

use std::process::ExitCode;

use clap::Parser;

mod arch;
mod avail;
mod cli;
mod dri;
mod shared_object;
mod tree;

/// Parses the command line, runs the chosen command, and maps the result to an
/// exit code: success on `Ok`, or on error print a readable message to stderr
/// and return failure. Errors are handled here rather than left to panic so a
/// person or a build sees a legible message and a truthful status, not a stack
/// trace.
fn main() -> ExitCode {
  match cli::Cli::parse().cmd.run() {
    Ok(()) => ExitCode::SUCCESS,
    Err(err) => {
      eprintln!("flatcapsule: {err:#}");
      ExitCode::FAILURE
    }
  }
}
