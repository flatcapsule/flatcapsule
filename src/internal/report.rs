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
    Self::render_to(&mut handle, scope, value, format)
  }

  /// The rendering proper, writing to any sink rather than fixing on stdout — the
  /// same split the flattener keeps, so a test can render into a buffer it inspects
  /// while the live path writes to the locked output stream. The form is chosen
  /// exactly as the public renderer chooses it; only the destination differs.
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
    // A list of report rows renders exactly as the per-element dotted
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
