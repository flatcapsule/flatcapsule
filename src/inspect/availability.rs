//! The per-architecture availability check both inspections share: which of a
//! stack's expected libraries the host carries for one architecture, and which it
//! can't.
//!
//! The same libraries can be present for one architecture and missing for another
//! on one host — a machine may have the 64-bit stack but not its 32-bit twin — so
//! whether the host can satisfy a card or a sound stack is never a single yes or
//! no. Both the graphics and audio inspections produce this before reshaping it
//! into what a user sees, so it lives apart from either. The looking is a `Tree`'s
//! job — an architecture viewed through the host filesystem — so the result is
//! built over that view rather than re-pairing an architecture with a root by
//! hand.

use crate::seeds;
use crate::tree::Tree;

use super::dri::DriCard;

/// The availability result for one architecture: which of a stack's expected
/// libraries the host carries, and which it can't. The common answer both the GPU
/// and audio inspections produce internally, before reshaping it into the records
/// the user sees. (The same libraries can be present for one architecture and
/// missing for another — a machine may have the 64-bit stack but not its 32-bit
/// twin — so availability is never a single yes or no.)
#[derive(Debug, Clone)]
pub struct ArchAvailability {
  /// Which architecture this result is about, named the way the rest of the
  /// system names architectures.
  pub tuple: String,
  /// The expected libraries the host carries for this architecture.
  pub present: Vec<String>,
  /// The expected libraries the host can't offer for this architecture — the gaps
  /// a real capture would leave.
  pub missing: Vec<String>,
}

impl ArchAvailability {
  /// For one card and one architecture's view of the host, splits that card's
  /// expected graphics libraries into the ones the host carries and the ones it
  /// can't. Names are matched exactly, since a graphics driver has a precise
  /// soname. The per-architecture building block the card report is assembled
  /// from.
  pub fn of_card(card: &DriCard, tree: &Tree) -> ArchAvailability {
    let mut present: Vec<String> = Vec::new();
    let mut missing: Vec<String> = Vec::new();
    for soname in card.userspace.sonames() {
      match tree.lib(soname) {
        Some(_) => present.push((*soname).to_string()),
        None => missing.push((*soname).to_string()),
      }
    }
    ArchAvailability {
      tuple: tree.arch().tuple.to_string(),
      present,
      missing,
    }
  }

  /// For one architecture's view of the host, splits the fixed list of audio
  /// libraries into present and missing. Audio libraries are awkward to pin down:
  /// their filenames carry release suffixes that shift between distributions, so
  /// each is sought by the stable part of its name. When found, the actual
  /// versioned filename is reported as present, so the user sees the concrete
  /// library; when not, the stable name it was sought under is reported as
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
