//! The audio half of the read-only inspection: what an audio capture would find.
//! Names the sound server the live session runs and reports, per architecture,
//! whether the audio client libraries are present — so a missing 32-bit stack on a
//! 64-bit host shows up. Like the graphics half it only reads the host and
//! reports. The per-architecture library result it folds in is the check shared
//! with the graphics side, from the availability module.

use std::path::Path;

use serde::Serialize;

use crate::arch::Arch;
use crate::audio::AudioServer;
use crate::tree::Tree;

use super::availability::ArchAvailability;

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
