//! The per-architecture availability check both inspections share. It reports
//! which of a stack's expected libraries the host carries for one architecture,
//! and which it can't.
//!
//! The same libraries can appear for one architecture and go missing for another
//! on one host.
//!
//! A machine may have the 64-bit stack but not its 32-bit twin, so whether the
//! host can cover a capture never reduces to a single yes or no.
//!
//! Both the graphics and audio inspections produce this result before reshaping
//! it into what a user sees, so it lives apart from either.
//!
//! A `Tree` does the looking, since it presents an architecture viewed through
//! the host filesystem. The result builds over that view, and nobody re-pairs an
//! architecture with a root by hand.

use crate::seeds;
use crate::tree::Tree;

use super::dri::DriCard;

/// The availability result for one architecture. It reports which of a stack's
/// expected libraries the host carries, and which it can't. Both the GPU and
/// audio inspections produce this common answer internally before reshaping it
/// into the records the user sees. The same libraries can appear for one
/// architecture and go missing for another (a machine may have the 64-bit stack
/// but not its 32-bit twin), so availability never reduces to a single yes or
/// no.
#[derive(Debug, Clone)]
pub struct ArchAvailability {
  /// Which architecture this result concerns, named the way the rest of the
  /// system names architectures.
  pub tuple: String,
  /// The expected libraries the host carries for this architecture.
  pub present: Vec<String>,
  /// The expected libraries the host can't offer for this architecture, the gaps
  /// a real capture would leave.
  pub missing: Vec<String>,
}

impl ArchAvailability {
  /// For one card and one architecture's view of the host, splits that card's
  /// expected graphics libraries into the ones the host carries and the ones it
  /// can't. A graphics driver has a precise soname, so the match uses the exact
  /// string. This produces the per-architecture building block the card report
  /// assembles from.
  pub fn of_card(card: &DriCard, tree: &Tree) -> ArchAvailability {
    let mut present: Vec<String> = Vec::new();
    let mut missing: Vec<String> = Vec::new();
    for soname in card.userspace.sonames() {
      match tree.lib(soname) {
        Ok(Some(_)) => present.push((*soname).to_string()),
        _ => missing.push((*soname).to_string()),
      }
    }
    ArchAvailability {
      tuple: tree.arch().tuple.to_string(),
      present,
      missing,
    }
  }

  /// For one architecture's view of the host, splits the fixed list of audio
  /// libraries into present and missing.
  ///
  /// Audio libraries take work to pin down: their filenames include release
  /// suffixes that shift between distributions. Each gets sought by the stable
  /// part of its name. When the check finds a library it reports the actual
  /// versioned filename as present. The user then sees the concrete library.
  /// When no library turns up it reports the stable name it sought under as
  /// missing.
  pub fn of_audio(tree: &Tree) -> ArchAvailability {
    let mut present: Vec<String> = Vec::new();
    let mut missing: Vec<String> = Vec::new();
    for prefix in seeds::AUDIO_BOM {
      if let Some(soname_found) = tree.lib_by_prefix(prefix) {
        present.push(soname_found);
      } else {
        missing.push((*prefix).to_string());
      }
    }
    ArchAvailability {
      tuple: tree.arch().tuple.to_string(),
      present,
      missing,
    }
  }
}
