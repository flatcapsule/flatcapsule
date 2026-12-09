//! The display half of the graphics inspection shapes what the card probe found
//! into the records the `analyze gpu` report shows. The probe holds machine
//! values while this module shapes everything for display. That covers
//! identities as readable text, the userspace named in words and the
//! per-architecture library result folded in. The probe lives in the sibling
//! device module. The availability result folded in here provides the one piece
//! shared with the audio side, so it lives in its own module.

use std::path::Path;

use serde::Serialize;

use crate::arch::Arch;
use crate::tree::Tree;

use super::availability::ArchAvailability;
use super::dri::{DriCard, UserspaceDriver};

/// One graphics card as `analyze gpu` presents it, the user-facing counterpart
/// to the raw card probe. The probe holds machine values while this record
/// shapes everything for display. That covers identities as readable text, the
/// userspace named in words and the per-architecture library result folded in.
/// The renderer turns this record into the plain-text or JSON the user sees.
#[derive(Serialize)]
pub struct AnalyzeCard {
  /// The per-architecture library results for this card, in the order the caller
  /// requested the architectures. That keeps the report layout predictable.
  pub archs: Vec<EntryAnalyzeCard>,
  /// The card's model identity, as readable text.
  pub device_id: String,
  /// The NVIDIA driver release, present for a proprietary-stack card whose
  /// release the host supplied. Every other card leaves the field empty. A
  /// proprietary card whose release the host couldn't supply does the same. The
  /// report omits the field instead of showing an empty value.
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
  /// The card's maker named in words, reading as unknown when the identity
  /// deserves no recognition on sight.
  pub vendor_name: String,
}

impl AnalyzeCard {
  /// Turns a card probe into the record the report shows, checking its libraries
  /// across every requested architecture. The results prune to the architectures
  /// that carry something for this card so the report doesn't clutter a 64-bit
  /// host with empty 32-bit rows. A card with unrecognized userspace contributes
  /// no results beyond its identity. For a proprietary-stack card, the driver
  /// release comes from the first architecture that can supply it.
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
      path: card.path.to_string_lossy().into_owned(),
      kernel_driver: card.kernel_driver.clone(),
      vendor_id: format!("0x{:04x}", card.vendor_id),
      vendor_name: card.vendor_name.to_string(),
      device_id: format!("0x{:04x}", card.device_id),
      userspace: card.userspace.label().to_string(),
      driver_version,
      archs,
    }
  }
}

/// One architecture's row in a card's report: which of the graphics libraries
/// that card expects the host could offer for that architecture and which it
/// couldn't. This presents one architecture's result in display-ready form.
#[derive(Serialize)]
pub struct EntryAnalyzeCard {
  /// The expected graphics libraries the host couldn't offer for this
  /// architecture, the gaps the user would hit.
  pub missing: Vec<String>,
  /// The expected graphics libraries the host carries for this architecture.
  pub present: Vec<String>,
  /// Which architecture this row concerns.
  pub tuple: String,
}

/// The card row projects the shared availability result straight through: the
/// same three facts under the report's field names. Naming the projection once
/// here keeps the report from restating the result's shape by hand.
impl From<ArchAvailability> for EntryAnalyzeCard {
  fn from(avail: ArchAvailability) -> EntryAnalyzeCard {
    EntryAnalyzeCard {
      tuple: avail.tuple,
      present: avail.present,
      missing: avail.missing,
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::internal::report::{Format, Report};
  use std::path::PathBuf;

  /// A hand-made card record with the fixed output of the probe, pushed
  /// through the report shaping and both render forms. It pins the
  /// `analyze gpu` output bytes without needing a real device tree.
  fn card_fixed() -> DriCard {
    DriCard {
      path: PathBuf::from("/dev/dri/card0"),
      kernel_driver: "i915".to_string(),
      vendor_id: 0x8086,
      vendor_name: "Intel",
      device_id: 0x46a6,
      userspace: UserspaceDriver::for_kernel_driver("i915"),
    }
  }

  #[test]
  fn from_dri_shapes_identity_for_display() {
    // No fixture host tree contains the Mesa libraries, so the result
    // rows prune to empty. This test pins the identity half of the record.
    let tmp = tempfile::tempdir().unwrap();
    let arches = vec![crate::arch::Arch::by_tuple("x86_64-linux-gnu").unwrap()];
    let analysis = AnalyzeCard::from_dri(&card_fixed(), &arches, tmp.path());
    assert_eq!(analysis.path, "/dev/dri/card0");
    assert_eq!(analysis.vendor_id, "0x8086");
    assert_eq!(analysis.device_id, "0x46a6");
    assert_eq!(analysis.userspace, "Mesa intel");
    assert_eq!(analysis.driver_version, None);
    assert!(analysis.archs.is_empty());
  }

  #[test]
  fn rendered_forms_carry_the_shaped_record() {
    let tmp = tempfile::tempdir().unwrap();
    let arches = vec![crate::arch::Arch::by_tuple("x86_64-linux-gnu").unwrap()];
    let analysis = vec![AnalyzeCard::from_dri(&card_fixed(), &arches, tmp.path())];
    let mut plain: Vec<u8> = Vec::new();
    Report::render_to(&mut plain, "gpu", &analysis, Format::Plain).unwrap();
    assert_eq!(
      String::from_utf8(plain).unwrap(),
      "gpu.0.device_id=0x46a6\ngpu.0.kernel_driver=i915\ngpu.0.path=/dev/dri/card0\ngpu.0.userspace=Mesa intel\ngpu.0.vendor_id=0x8086\ngpu.0.vendor_name=Intel\n"
    );
    let mut json: Vec<u8> = Vec::new();
    Report::render_to(&mut json, "gpu", &analysis, Format::Json).unwrap();
    let back: serde_json::Value = serde_json::from_slice(&json).unwrap();
    assert_eq!(back[0]["userspace"], "Mesa intel");
    assert!(back[0].get("driver_version").is_none(), "absent release must be omitted, not null");
  }
}
