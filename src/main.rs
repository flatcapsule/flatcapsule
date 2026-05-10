//! Program entry point: parse the command line, run the chosen command, and
//! translate the result into a process exit code. All real work — including
//! command-line parsing — lives in the library, so this layer stays thin and
//! the same machinery can run as a standalone command or be driven from
//! another program.

use std::process::ExitCode;

use clap::Parser;

use flatcapsule::cli::parser::Cli;

/// Parses the command line, runs the chosen command, and maps the result to an
/// exit code: success on `Ok`, or on error print a readable message to stderr
/// and return failure. Errors are handled here rather than left to panic so a
/// person or a build sees a legible message and a truthful status, not a stack
/// trace.
fn main() -> ExitCode {
  match Cli::parse().cmd.run() {
    Ok(()) => ExitCode::SUCCESS,
    Err(err) => {
      eprintln!("flatcapsule: {err:#}");
      ExitCode::FAILURE
    }
  }
}
