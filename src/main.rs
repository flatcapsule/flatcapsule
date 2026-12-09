//! Program entry point. It reads the command line and runs the chosen command.
//! The result becomes a process exit code. All real work, including
//! command-line parsing, lives in the library, so this layer stays thin and
//! the same machinery can run as a standalone command or serve as the target
//! another program drives.

use std::process::ExitCode;

use clap::Parser;

use flatcapsule::cli::parser::Cli;

/// Reads the command line and runs the chosen command. A successful run maps to
/// a zero exit code. On error it prints a readable message to stderr and
/// returns failure. Handling errors here keeps a person or a build looking at a
/// legible message and a truthful status instead of a stack trace.
fn main() -> ExitCode {
  match Cli::parse().cmd.run() {
    Ok(()) => ExitCode::SUCCESS,
    Err(err) => {
      eprintln!("flatcapsule: {err:#}");
      ExitCode::FAILURE
    }
  }
}
