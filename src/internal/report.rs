//! Renders a diagnostic report in one of two forms: flat dotted lines for a
//! person or structured JSON for a program. Both forms convey the same
//! findings so the form affects presentation alone and never changes what the
//! report contains. Given a report and the chosen form this renders the flat
//! form through the shared dotted-key flattener or the structured form as
//! indented JSON.
//!
//! It receives an already-serialisable value and the scope its keys hang under.
//! It knows nothing of graphics cards, sound servers, or any domain. That lets
//! every inspection report flow through one renderer instead of each carrying
//! its own print methods.

use std::io::{self, Write};

use anyhow::Result;
use serde::Serialize;

use crate::internal::shout;

/// The forms a diagnostic report may take. Both describe the same findings. One
/// form serves a person reading a terminal. The other serves a program parsing
/// the output. The choice never changes the content, merely the presentation.
/// Each form conveys the same information, so a script and a human can rely on
/// the same run.
#[derive(Clone, Copy, clap::ValueEnum, PartialEq, Eq)]
pub enum Format {
  /// The flat, line-oriented form: every leaf value on its own line under a dotted
  /// path spelling out where it sits. A reader can skim it or grep it with ease.
  Plain,
  /// The structured form, for a machine to parse back into the shape the report
  /// came from.
  Json,
}

/// The single renderer every inspection result uses once reduced to a
/// serialisable shape. It keeps no state. The value handed in, the scope its
/// keys hang under and the chosen form together determine each rendering.
pub struct Report;

impl Report {
  /// Renders one report to stdout in the chosen form. It roots every key under
  /// the scope argument so more than one report could share a stream without key
  /// collisions. The structured form falls out of the value's own serialisation.
  /// The flat form goes through the shared dotted flattener. It folds a list into
  /// per-index scopes and an object into dotted names like every other flat
  /// output. The value gets serialised once. Both forms read from that one tree
  /// so they can't disagree.
  pub fn render<T: Serialize>(scope: &str, value: &T, format: Format) -> Result<()> {
    let stdout = io::stdout();
    let mut handle = stdout.lock();
    Self::render_to(&mut handle, scope, value, format)
  }

  /// The rendering proper writes to any sink instead of fixing on stdout. It
  /// keeps the same split the flattener keeps so a test can render into a buffer
  /// it inspects while the live path writes to the locked output stream. The
  /// public renderer chooses the form the same way and the destination alone
  /// differs.
  pub fn render_to<W: Write, T: Serialize>(out: &mut W, scope: &str, value: &T, format: Format) -> Result<()> {
    let value = serde_json::to_value(value)?;
    match format {
      Format::Plain => shout::value_emit(out, &value, scope)?,
      Format::Json => writeln!(out, "{}", serde_json::to_string_pretty(&value)?)?,
    }
    Ok(())
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use serde::Serialize;

  #[derive(Serialize)]
  struct Row {
    present: Vec<String>,
    tuple: String,
  }

  fn render(scope: &str, value: &impl Serialize, format: Format) -> String {
    let mut buf: Vec<u8> = Vec::new();
    Report::render_to(&mut buf, scope, value, format).unwrap();
    String::from_utf8(buf).unwrap()
  }

  #[test]
  fn plain_folds_a_list_under_indexed_scope() {
    // A list of report rows renders the same way as the per-element dotted
    // scoping the inspection used to build by hand: scope.<i>.<field>.
    let rows = vec![
      Row {
        present: vec!["libGL.so.1".into()],
        tuple: "x86_64-linux-gnu".into(),
      },
      Row {
        present: vec![],
        tuple: "i686-linux-gnu".into(),
      },
    ];
    let out = render("gpu", &rows, Format::Plain);
    assert_eq!(out, "gpu.0.present.0=libGL.so.1\ngpu.0.tuple=x86_64-linux-gnu\ngpu.1.tuple=i686-linux-gnu\n");
  }

  #[test]
  fn plain_renders_an_object_under_bare_scope() {
    let row = Row {
      present: vec!["libasound.so.2".into()],
      tuple: "x86_64-linux-gnu".into(),
    };
    let out = render("audio", &row, Format::Plain);
    assert_eq!(out, "audio.present.0=libasound.so.2\naudio.tuple=x86_64-linux-gnu\n");
  }

  #[test]
  fn json_is_indented_and_round_trips() {
    let row = Row {
      present: vec!["libGL.so.1".into()],
      tuple: "x86_64-linux-gnu".into(),
    };
    let out = render("gpu", &row, Format::Json);
    let back: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(back["tuple"], "x86_64-linux-gnu");
    assert_eq!(back["present"][0], "libGL.so.1");
    assert!(out.contains("\n  "), "expected pretty-printed JSON with indentation");
  }
}
