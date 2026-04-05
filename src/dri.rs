//! Probes the graphics cards the host presents: where each card answers as a
//! device, which driver the kernel bound to it, and the numeric maker and model
//! identity it advertises. Every fact is read from the device directory and the
//! metadata the kernel publishes beside it, so the probe writes nothing and
//! loads no code from the host.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;

/// Everything the host can tell us about one graphics card without touching the
/// GPU: where its device node is, what the kernel says is driving it, and who
/// made it. A card the host publishes nothing about is still held here, with
/// neutral values, so the report can state the card's existence even when it has
/// nothing else to say about it.
#[derive(Debug, Clone)]
pub struct DriCard {
  /// Where this card answers as a device — the node a program would open to talk
  /// to it.
  pub path: PathBuf,
  /// The driver the kernel reports as bound to the card. Empty when the host
  /// exposes no such binding, which is the signal that this is unusual hardware
  /// not advertising the standard identity.
  pub kernel_driver: String,
  /// The numeric maker identity the card advertises, zero when the host offers
  /// none. Kept raw so the report can both name the vendor and show the number.
  pub vendor_id: u16,
  /// A short, human-friendly maker name resolved from the numeric identity, so
  /// the report needn't. Reads as unknown for any maker outside the small set
  /// worth naming.
  pub vendor_name: &'static str,
  /// The numeric model identity the card advertises, zero when the host offers
  /// none. Shown alongside the vendor for users matching a specific board.
  pub device_id: u16,
}

impl DriCard {
  /// Discovers every real graphics card the host presents and what's known about
  /// each. Where `analyze gpu` begins — the cards it returns are the cards the
  /// report describes. Only true display devices are counted; the device
  /// directory also lists render-only and connector aliases, left out so one
  /// physical card isn't reported many times. A host with no graphics device
  /// yields an empty result, not an error. Cards come back in a stable order so
  /// repeated runs read identically.
  pub fn enumerate() -> Result<Vec<DriCard>> {
    let path_dir_dri = Path::new("/dev/dri");
    if !path_dir_dri.exists() {
      return Ok(Vec::new());
    }
    let mut cards: Vec<DriCard> = Vec::new();
    for entry in fs::read_dir(path_dir_dri)? {
      let entry = entry?;
      let name = entry.file_name();
      let name_str = name.to_string_lossy();
      // Match cardN exactly (digits only) — exclude render nodes
      // (renderD128) and connector aliases (card0-DP-1).
      if !name_str.starts_with("card") {
        continue;
      }
      let suffix = &name_str["card".len()..];
      if suffix.is_empty() || !suffix.bytes().all(|b| b.is_ascii_digit()) {
        continue;
      }
      let path_card = entry.path();
      let path_dir_sys = Path::new("/sys/class/drm").join(&*name_str).join("device");
      cards.push(Self::from_sysfs(path_card, &path_dir_sys));
    }
    cards.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(cards)
  }

  /// Assembles one card's full picture from what the host publishes alongside its
  /// device node: the bound kernel driver, the maker and model identity, and a
  /// friendly vendor name. Every piece is best-effort — a card that publishes
  /// nothing still yields a complete record with neutral values, so discovery
  /// never discards a device just because the host was sparing with metadata.
  fn from_sysfs(path_card: PathBuf, path_dir_sys: &Path) -> DriCard {
    let vendor_id = Self::id_pci_read(&path_dir_sys.join("vendor")).unwrap_or(0);
    let device_id = Self::id_pci_read(&path_dir_sys.join("device")).unwrap_or(0);
    let kernel_driver = match fs::read_link(path_dir_sys.join("driver")) {
      Ok(target) => target
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default(),
      Err(_) => String::new(),
    };
    let vendor_name = Self::name_pci_vendor(vendor_id);
    DriCard {
      path: path_card,
      kernel_driver,
      vendor_id,
      vendor_name,
      device_id,
    }
  }

  /// Reads a card's maker or model identity, which the host records as hex text,
  /// into the number it stands for, tolerating the surrounding whitespace and
  /// prefix. Anything unreadable or unparseable is absent rather than fatal, so a
  /// card missing one identity still gets a usable record.
  fn id_pci_read(path_file: &Path) -> Option<u16> {
    let s = fs::read_to_string(path_file).ok()?;
    let s = s.trim().trim_start_matches("0x");
    u16::from_str_radix(s, 16).ok()
  }

  /// Turns a card's numeric maker identity into a readable name for the report.
  /// Only makers worth recognizing on sight are named; any other identity reads
  /// as unknown rather than a guess, since a wrong name in a diagnostic is worse
  /// than an honest blank.
  fn name_pci_vendor(id: u16) -> &'static str {
    match id {
      0x10de => "NVIDIA",
      0x1002 => "AMD",
      0x8086 => "Intel",
      0x1af4 => "Red Hat (virtio)",
      0x15ad => "VMware",
      0x13b5 => "ARM",
      _ => "unknown",
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn name_pci_vendor_names_the_makers_worth_naming() {
    assert_eq!(DriCard::name_pci_vendor(0x10de), "NVIDIA");
    assert_eq!(DriCard::name_pci_vendor(0x1002), "AMD");
    assert_eq!(DriCard::name_pci_vendor(0x8086), "Intel");
    assert_eq!(DriCard::name_pci_vendor(0x1af4), "Red Hat (virtio)");
    assert_eq!(DriCard::name_pci_vendor(0x15ad), "VMware");
    assert_eq!(DriCard::name_pci_vendor(0x13b5), "ARM");
  }

  #[test]
  fn name_pci_vendor_admits_what_it_cannot_name() {
    // A maker outside the named set reads as unknown rather than a
    // guess, and the neutral zero left by a card that published no
    // identity gets the same honest answer.
    assert_eq!(DriCard::name_pci_vendor(0x1234), "unknown");
    assert_eq!(DriCard::name_pci_vendor(0), "unknown");
  }
}
