//! The per-architecture availability check both inspections share, and the
//! records the `analyze gpu` and `analyze audio` reports are shaped into.
//!
//! The same libraries can be present for one architecture and missing for another
//! on one host — a machine may have the 64-bit stack but not its 32-bit twin — so
//! whether the host can satisfy a card or a sound stack is never a single yes or
//! no. The looking is a `Tree`'s job — an architecture viewed through the host
//! filesystem — so the result is built over that view rather than re-pairing an
//! architecture with a root by hand. The probes hold machine values; the records
//! below hold everything shaped for display.

use std::path::Path;

use serde::Serialize;

use crate::arch::Arch;
use crate::audio::AudioServer;
use crate::dri::{DriCard, UserspaceDriver};
use crate::seeds;
use crate::tree::Tree;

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

/// One graphics card as `analyze gpu` presents it — the user-facing counterpart
/// to the raw card probe. The probe holds machine values; this holds everything
/// shaped for display: identities as readable text, the userspace named in words,
/// and the per-architecture library result folded in. What the renderer turns into
/// the plain-text or JSON the user sees.
#[derive(Serialize)]
pub struct AnalyzeCard {
  /// The per-architecture library results for this card, in the order the
  /// requested architectures were given, so the report layout is predictable.
  pub archs: Vec<EntryAnalyzeCard>,
  /// The card's model identity, as readable text.
  pub device_id: String,
  /// The NVIDIA driver release, only for a proprietary-stack card whose release
  /// could be read from the host. For every other card — and a proprietary card
  /// whose release couldn't be read — there's nothing to show, and the field is
  /// omitted rather than shown empty.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub driver_version: Option<String>,
  /// The driver the kernel bound to this card.
  pub kernel_driver: String,
  /// Where the card answers as a device, as readable text.
  pub path: String,
  /// The userspace this card belongs to, named for a person to read.
  pub userspace: String,
  /// The card's maker identity, as readable text.
  pub vendor_id: String,
  /// The card's maker named in words, reading as unknown when the identity isn't
  /// worth recognizing on sight.
  pub vendor_name: String,
}

impl AnalyzeCard {
  /// Turns a card probe into the record the report shows, checking its libraries
  /// across every requested architecture. The results are pruned to the
  /// architectures that carry something for this card, so the report doesn't
  /// clutter a 64-bit host with empty 32-bit rows; a card with unrecognized
  /// userspace contributes no results, only its identity. For a proprietary-stack
  /// card, the driver release is read from the first architecture that can supply
  /// it.
  pub fn from_dri(card: &DriCard, arches: &[&'static Arch], path_dir_host: &Path) -> AnalyzeCard {
    let archs: Vec<EntryAnalyzeCard> = if matches!(card.userspace, UserspaceDriver::Unknown) {
      Vec::new()
    } else {
      arches
        .iter()
        .filter_map(|arch| {
          let avail = ArchAvailability::of_card(card, &Tree::host(arch, path_dir_host));
          if avail.present.is_empty() {
            None
          } else {
            Some(EntryAnalyzeCard::from(avail))
          }
        })
        .collect()
    };

    let driver_version = if matches!(card.userspace, UserspaceDriver::NvidiaProprietary) {
      arches
        .iter()
        .find_map(|arch| DriCard::version_nvidia_read(arch, path_dir_host))
    } else {
      None
    };

    AnalyzeCard {
      archs,
      device_id: format!("0x{:04x}", card.device_id),
      driver_version,
      kernel_driver: card.kernel_driver.clone(),
      path: card.path.to_string_lossy().into_owned(),
      userspace: card.userspace.label().to_string(),
      vendor_id: format!("0x{:04x}", card.vendor_id),
      vendor_name: card.vendor_name.to_string(),
    }
  }
}

/// One architecture's row in a card's report: which of the graphics libraries
/// that card expects the host could offer for that architecture and which it
/// couldn't. The display-ready form of one architecture's result.
#[derive(Serialize)]
pub struct EntryAnalyzeCard {
  /// The expected graphics libraries the host couldn't offer for this
  /// architecture — the gaps the user would hit.
  pub missing: Vec<String>,
  /// The expected graphics libraries the host carries for this architecture.
  pub present: Vec<String>,
  /// Which architecture this row is about.
  pub tuple: String,
}

/// The card row is a straight projection of the shared availability result — the
/// same three facts under the report's field names. Naming the projection once
/// here keeps the report from restating the result's shape by hand.
impl From<ArchAvailability> for EntryAnalyzeCard {
  fn from(avail: ArchAvailability) -> EntryAnalyzeCard {
    EntryAnalyzeCard {
      missing: avail.missing,
      present: avail.present,
      tuple: avail.tuple,
    }
  }
}

/// The `analyze audio` result: which sound server runs on this host, and how
/// complete the audio client userspace is per requested architecture. Together
/// they tell a user whether a real audio capture would have a server to bridge to
/// and the libraries to bridge with. The whole record the renderer turns into the
/// user's output.
#[derive(Serialize)]
pub struct AnalyzeAudio {
  /// The per-architecture audio-library results, in the order the requested
  /// architectures were given. Empty only when no architecture was asked about,
  /// which is unusual since asking nothing defaults to every supported
  /// architecture.
  pub archs: Vec<EntryAnalyzeAudio>,
  /// The sound server found running, named the way the rest of the system names
  /// it. Always set, since detection always settles on one — falling back to bare
  /// ALSA when no server is reachable.
  pub audio_server: String,
}

impl AnalyzeAudio {
  /// Gathers the host's audio picture into one report: the live sound server plus
  /// the per-architecture audio-library result. Where `analyze audio` does its
  /// looking; like the rest of inspection it only reads the host. Every requested
  /// architecture contributes a row, including one with nothing present, since an
  /// architecture the host cannot serve at all is exactly the finding a user
  /// needs to see.
  pub fn collect(arches: &[&'static Arch], path_dir_host: &Path) -> AnalyzeAudio {
    let server = AudioServer::detect();
    let archs: Vec<EntryAnalyzeAudio> = arches
      .iter()
      .map(|arch| EntryAnalyzeAudio::from(ArchAvailability::of_audio(&Tree::host(arch, path_dir_host))))
      .collect();
    AnalyzeAudio {
      audio_server: server.label().to_string(),
      archs,
    }
  }
}

/// One architecture's row in the audio report: which audio client libraries the
/// host could offer for that architecture and which it couldn't. The
/// display-ready form of one architecture's audio result.
#[derive(Serialize)]
pub struct EntryAnalyzeAudio {
  /// The audio libraries the host couldn't offer for this architecture, named by
  /// the stable identity each was sought under.
  pub sonames_missing: Vec<String>,
  /// The audio libraries the host carries for this architecture, named by the
  /// concrete versioned filename found.
  pub sonames_present: Vec<String>,
  /// Which architecture this row is about.
  pub tuple: String,
}

/// The audio row is a straight projection of the shared availability result — the
/// same three facts under the report's field names, which spell out that these are
/// library names sought by their stable identities. Naming the projection once
/// here keeps the report from restating the result's shape by hand.
impl From<ArchAvailability> for EntryAnalyzeAudio {
  fn from(avail: ArchAvailability) -> EntryAnalyzeAudio {
    EntryAnalyzeAudio {
      tuple: avail.tuple,
      sonames_present: avail.present,
      sonames_missing: avail.missing,
    }
  }
}
