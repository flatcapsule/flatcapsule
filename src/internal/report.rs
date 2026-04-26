//! Renders a diagnostic report in either of two forms: flat dotted lines for a
//! person, or structured JSON for a program. Both carry the same findings, so the
//! form is presentation only — it never changes what's reported. Given a report
//! and the chosen form, this renders the flat form through the shared dotted-key
//! flattener or the structured form as indented JSON.
//!
//! Told only an already-serialisable value and the scope its keys hang under; it
//! knows nothing of graphics cards, sound servers, or any domain. That lets every
//! inspection report flow through one renderer rather than each carrying its own
//! print methods.

use std::io::{self, Write};

use anyhow::Result;
use serde::Serialize;

use crate::internal::shout;

/// The two forms a diagnostic report may take. Both describe the same findings —
/// one for a person reading a terminal, one for a program parsing the output — so
/// the choice never changes what's reported, only its form. They carry identical
/// information, so a script and a human can rely on the same run.
#[derive(Clone, Copy, clap::ValueEnum, PartialEq, Eq)]
pub enum Format {
  /// The flat, line-oriented form: every leaf value on its own line under a dotted
  /// path spelling out where it sits. Easy to skim and grep.
  Plain,
  /// The structured form, for a machine to parse back into the shape the report
  /// was built from.
  Json,
}

/// The single renderer every inspection result uses once reduced to a
/// serialisable shape. No state — a rendering is determined by the value handed
/// in, the scope its keys hang under, and the chosen form.
pub struct Report;

impl Report {
  /// Renders one report to stdout in the chosen form, rooting every key under the
  /// given scope so several reports could share one stream without key collisions.
  /// The structured form falls out of the value's own serialisation; the flat form
  /// goes through the shared dotted flattener, folding a list into per-index scopes
  /// and an object into dotted names like every other flat output. The value is
  /// serialised once and both forms read from that one tree, so they can't
  /// disagree.
  pub fn render<T: Serialize>(scope: &str, value: &T, format: Format) -> Result<()> {
    let stdout = io::stdout();
    let mut handle = stdout.lock();
    let value = serde_json::to_value(value)?;
    match format {
      Format::Plain => shout::value_emit(&mut handle, &value, scope)?,
      Format::Json => writeln!(handle, "{}", serde_json::to_string_pretty(&value)?)?,
    }
    Ok(())
  }
}
