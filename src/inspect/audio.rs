//! The audio half of the host inspection reports what an audio capture would
//! find. It names the sound server the live session runs. It reports per
//! architecture whether the audio client libraries exist, so a missing 32-bit
//! stack on a 64-bit host shows up. Like the graphics half it reads the host and
//! reports, and it never compares against a rootfs or writes a file. The
//! per-architecture library result it folds in comes from the availability
//! module, the check shared with the graphics side.

use std::path::Path;

use serde::Serialize;

use crate::arch::Arch;
use crate::manifest::AudioServer;
use crate::tree::Tree;

use super::availability::ArchAvailability;

/// The `analyze audio` result reports which sound server runs on this host and
/// how complete the audio client userspace looks per requested architecture.
/// Together these tell a user whether a real audio capture would have a server
/// to bridge to and the libraries to bridge with. The renderer turns this whole
/// record into the user's output.
#[derive(Serialize)]
pub struct AnalyzeAudio {
  /// The per-architecture audio-library results, in the order the caller
  /// requested the architectures. Empty when no architecture got asked about, an
  /// unusual case since asking nothing defaults to every supported architecture.
  pub archs: Vec<EntryAnalyzeAudio>,
  /// The sound server found running, named the way the manifest and consumer name
  /// it so the report and the real capture agree. The field always holds a value.
  /// Detection always settles on one, falling back to bare ALSA when no server
  /// stays reachable.
  pub audio_server: String,
}

impl AnalyzeAudio {
  /// Gathers the host's audio picture into one report: the live sound server plus
  /// the per-architecture audio-library result. This does the looking for
  /// `analyze audio`. Like the rest of inspection it reads the host and nothing
  /// more.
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

/// One architecture's row in the audio report lists the audio client libraries
/// the host could offer for that architecture and the ones it couldn't. This
/// presents one architecture's audio result in display-ready form.
#[derive(Serialize)]
pub struct EntryAnalyzeAudio {
  /// The audio libraries the host couldn't offer for this architecture, named by
  /// the stable identity the check sought each under.
  pub sonames_missing: Vec<String>,
  /// The audio libraries the host carries for this architecture, named by the
  /// concrete versioned filename found.
  pub sonames_present: Vec<String>,
  /// Which architecture this row concerns.
  pub tuple: String,
}

/// The audio row projects the shared availability result straight through: the
/// same three facts under the report's field names. Those field names spell out
/// that these library names come from a search by stable identity. Naming the
/// projection once here keeps the report from restating the result's shape by
/// hand.
impl From<ArchAvailability> for EntryAnalyzeAudio {
  fn from(avail: ArchAvailability) -> EntryAnalyzeAudio {
    EntryAnalyzeAudio {
      tuple: avail.tuple,
      sonames_present: avail.present,
      sonames_missing: avail.missing,
    }
  }
}
