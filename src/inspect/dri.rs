//! The raw half of the graphics inspection: probing the cards the host presents.
//! Discovers each card at its device node, reads the kernel driver and PCI
//! identity the host publishes, and decides which vendor userspace is expected to
//! drive it. Takes nothing from the host and shapes nothing for display — the
//! sibling report module turns what's probed into the records a user sees.
//!
//! The userspace stacks are described by the types naming them. Each open-source
//! family member carries its own facts — the libraries it expects and the name
//! it's shown under — so the mapping from a kernel driver to a library list lives
//! in one place.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::arch::Arch;

/// The libraries an Intel card needs from userspace: the Mesa
/// Vulkan driver for that hardware alongside the GL entry points.
/// A card's report lists which of these the host actually carries.
const SONAMES_INTEL: &[&str] = &["libvulkan_intel.so", "libGLX_mesa.so.0", "libEGL_mesa.so.0"];
/// The libraries an AMD card needs from userspace: the Mesa
/// Vulkan driver for that hardware alongside the GL entry points.
const SONAMES_RADEON: &[&str] = &["libvulkan_radeon.so", "libGLX_mesa.so.0", "libEGL_mesa.so.0"];
/// The libraries the open-source NVIDIA driver needs: the Mesa
/// Vulkan driver for that hardware alongside the GL entry points.
const SONAMES_NOUVEAU: &[&str] = &["libvulkan_nouveau.so", "libGLX_mesa.so.0", "libEGL_mesa.so.0"];
/// The libraries a virtual GPU needs: the Mesa Vulkan driver for
/// the paravirtualized device alongside the GL entry points.
const SONAMES_VIRTIO: &[&str] = &["libvulkan_virtio.so", "libGLX_mesa.so.0", "libEGL_mesa.so.0"];
/// The libraries a Mali card needs: its Mesa Vulkan driver and
/// the GL entry point. No EGL provider is probed, matching the
/// reduced GL surface these embedded GPUs ship.
const SONAMES_PANFROST: &[&str] = &["libvulkan_panfrost.so", "libGLX_mesa.so.0"];
/// The libraries an Adreno card needs: its Mesa Vulkan driver and
/// the GL entry point, with no EGL provider probed.
const SONAMES_FREEDRENO: &[&str] = &["libvulkan_freedreno.so", "libGLX_mesa.so.0"];
/// The libraries a Broadcom VideoCore card needs: its Mesa Vulkan
/// driver and the GL entry point, with no EGL provider probed.
const SONAMES_BROADCOM: &[&str] = &["libvulkan_broadcom.so", "libGLX_mesa.so.0"];
/// The libraries a VMware virtual card needs: only the GL entry
/// points. There is no Vulkan driver to probe for, since none
/// ships for this device.
const SONAMES_VMWARE: &[&str] = &["libGLX_mesa.so.0", "libEGL_mesa.so.0"];
/// The single library Mesa's software renderer needs: a Vulkan driver that runs
/// on the CPU, with no GL providers since it's a pure-Vulkan fallback. No kernel
/// driver maps to it, so the report never reaches for it; it's listed so the
/// family's set of facts stays complete over all its members.
const SONAMES_LVP: &[&str] = &["libvulkan_lvp.so"];
/// The libraries NVIDIA's proprietary stack needs: its own GL
/// provider, the compute runtime, and the management library
/// whose own version-suffixed filename later reveals the driver
/// release.
const SONAMES_NVIDIA: &[&str] = &["libGLX_nvidia.so.0", "libcuda.so.1", "libnvidia-ml.so.1"];

/// Everything the host can tell us about one graphics card without touching the
/// GPU: where its device node is, what the kernel says is driving it, who made
/// it, and which vendor's userspace is expected to talk to it. The raw data from
/// the host's device view; the report record is built from it. A card the kernel
/// exposes but flatcapsule doesn't recognize is still captured here, with an
/// unknown userspace family, so the inspection can report the card's existence
/// even when it has nothing to say about its libraries.
#[derive(Debug, Clone)]
pub struct DriCard {
  /// Where this card answers as a device — the node a program would open to talk
  /// to it.
  pub path: PathBuf,
  /// The driver the kernel reports as bound to the card. Empty when the host
  /// exposes no such binding — the signal that this is unusual hardware not
  /// advertising the standard identity, which leaves the userspace family
  /// unrecognized.
  pub kernel_driver: String,
  /// The numeric maker identity the card advertises, zero when the host offers
  /// none. Kept raw so the report can both name the vendor and show the number.
  pub vendor_id: u16,
  /// A short, human-friendly maker name resolved from the numeric identity, so the
  /// report needn't. Reads as unknown for any maker outside the small set worth
  /// naming.
  pub vendor_name: &'static str,
  /// The numeric model identity the card advertises, zero when the host offers
  /// none. Shown alongside the vendor for users matching a specific board.
  pub device_id: u16,
  /// Which vendor's userspace is expected to drive this card, and so which
  /// libraries the availability check looks for. Decided from the kernel driver
  /// name; unrecognized when that name maps to no known family, which suppresses
  /// library probing for the card.
  pub userspace: UserspaceDriver,
}

impl DriCard {
  /// Discovers every real graphics card the host presents and what's known about
  /// each. Where `analyze gpu` begins — the cards it returns are the cards the
  /// report describes. Only true display devices are counted; the device directory
  /// also lists render-only and connector aliases, left out so one physical card
  /// isn't reported many times. A host with no graphics device yields an empty
  /// result, not an error. Cards come back in a stable order so repeated runs read
  /// identically.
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
  /// device node: maker and model identity, the bound kernel driver, a friendly
  /// vendor name, and the expected userspace family. Every piece is best-effort —
  /// a card that publishes nothing still yields a complete record with neutral
  /// values, so discovery never discards a device just because the host was sparing
  /// with metadata.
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
    let userspace = UserspaceDriver::for_kernel_driver(&kernel_driver);
    DriCard {
      path: path_card,
      kernel_driver,
      vendor_id,
      vendor_name,
      device_id,
      userspace,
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
  /// Only makers worth recognizing on sight are named; any other identity reads as
  /// unknown rather than a guess, since a wrong name in a diagnostic is worse than
  /// an honest blank.
  fn name_pci_vendor(id: u16) -> &'static str {
    match id {
      0x10de => "NVIDIA",
      0x1002 => "AMD",
      0x8086 => "Intel",
      0x1af4 => "Red Hat (virtio)",
      0x1b36 => "Red Hat (qemu)",
      0x15ad => "VMware",
      0x14e4 => "Broadcom",
      0x17cb => "Qualcomm",
      0x106b => "Apple",
      0x1414 => "Microsoft",
      0x13b5 => "ARM",
      _ => "unknown",
    }
  }

  /// Reads the NVIDIA proprietary driver's release for the report. NVIDIA encodes
  /// it in the real filename its management library points at, so the version is
  /// read straight from where the host's link leads, not by loading code. The
  /// first of the architecture's library locations to yield a real release wins; a
  /// host without the proprietary stack, or whose link carries no real version,
  /// has no version to report, which the card record renders as the field absent.
  pub fn version_nvidia_read(arch: &Arch, path_dir_host: &Path) -> Option<String> {
    for dir in arch.search_dirs {
      let path_link = path_dir_host.join(dir).join("libnvidia-ml.so.1");
      if let Ok(target) = fs::read_link(&path_link) {
        let name = target.file_name()?.to_string_lossy().into_owned();
        let version = name.strip_prefix("libnvidia-ml.so.")?;
        if !version.is_empty() && version != "1" {
          return Some(version.to_string());
        }
      }
    }
    None
  }
}

/// A kernel driver is only half the story: every card also needs matching
/// userspace, from one of a few distinct stacks. This names which stack a card
/// belongs to and, with it, which libraries the availability check looks for —
/// since "the right libraries" differ entirely between an open-source card and the
/// proprietary stack. A card whose kernel driver fits none of the known stacks is
/// held as such, so the inspection can still report the card while honestly saying
/// it knows nothing about its libraries.
#[derive(Debug, Clone)]
pub enum UserspaceDriver {
  /// The card uses the open-source userspace stack. The family member it is
  /// carries everything else — the name the report shows and the exact libraries
  /// the availability check looks for — so nothing is stored here the member
  /// already implies.
  Mesa(MesaVariant),
  /// The card uses NVIDIA's proprietary userspace, separate from the open-source
  /// stack. The libraries it expects are a single fixed fact, so the availability
  /// check looks for the proprietary surface rather than the open-source one.
  NvidiaProprietary,
  /// The card's kernel driver matches no userspace stack flatcapsule knows. The
  /// inspection reports the card's existence but probes for nothing, refusing to
  /// guess at a library set that would only mislead.
  Unknown,
}

impl UserspaceDriver {
  /// Decides, from the kernel driver bound to a card, which userspace stack the
  /// card belongs to. The bridge from kernel-level fact to the userspace question
  /// the inspection cares about. The proprietary stack is recognised by its own
  /// driver names; every other name goes to the open-source family, which answers
  /// which member it reveals. A name that fits no known stack is taken as
  /// unrecognized rather than forced into the nearest family, since reporting a
  /// card with the wrong expected libraries is worse than admitting ignorance.
  pub fn for_kernel_driver(kernel_driver: &str) -> UserspaceDriver {
    match kernel_driver {
      "nvidia" | "nvidia_drm" => UserspaceDriver::NvidiaProprietary,
      name => MesaVariant::for_kernel_driver(name)
        .map(UserspaceDriver::Mesa)
        .unwrap_or(UserspaceDriver::Unknown),
    }
  }

  /// A short phrase naming this userspace stack for a person reading the report —
  /// distinguishing the open-source member, the proprietary stack, and the
  /// unrecognized case at a glance. The open-source member supplies its own.
  pub fn label(&self) -> &'static str {
    match self {
      UserspaceDriver::Mesa(variant) => variant.label(),
      UserspaceDriver::NvidiaProprietary => "NVIDIA proprietary",
      UserspaceDriver::Unknown => "unknown",
    }
  }

  /// The libraries this userspace stack expects, which the availability check
  /// looks for. An open-source card answers with its member's own list; an
  /// unrecognized card expects nothing, yielding an empty set — and the
  /// availability check, looking for nothing, reports nothing for it.
  pub(crate) fn sonames(&self) -> &'static [&'static str] {
    match self {
      UserspaceDriver::Mesa(variant) => variant.sonames(),
      UserspaceDriver::NvidiaProprietary => SONAMES_NVIDIA,
      UserspaceDriver::Unknown => &[],
    }
  }
}

/// The open-source stack is one project but many drivers, one per hardware
/// family. This pins down which member a card uses, so the report can name the
/// exact driver and the availability check can look for that driver's own
/// library. Each member matches a hardware family the host's kernel driver name
/// reveals, and each owns its own facts — the kernel names that reveal it, the
/// libraries it expects, and the name it's shown under — so a member's facts live
/// in one place.
#[derive(Debug, Clone, Copy)]
pub enum MesaVariant {
  /// Intel integrated and discrete graphics.
  Intel,
  /// AMD graphics, both the current and legacy kernel drivers.
  Radeon,
  /// The open-source driver for NVIDIA hardware, distinct from
  /// NVIDIA's own proprietary world.
  Nouveau,
  /// The paravirtualized GPU a guest sees under common
  /// virtual machines — graphics without real hardware behind it.
  Virtio,
  /// Mali graphics, the GPUs found in many Arm-family devices.
  Panfrost,
  /// Adreno graphics, the GPUs in Qualcomm mobile chips.
  Freedreno,
  /// Broadcom VideoCore graphics, the GPU of the Raspberry Pi.
  Broadcom,
  /// The graphics device a guest sees under VMware
  /// virtualization.
  Vmware,
  /// The CPU-rendered software fallback used when no hardware
  /// Vulkan driver is available. No kernel driver maps to it, so
  /// it is named here for completeness rather than reached during
  /// inspection.
  Lvp,
}

impl MesaVariant {
  /// The kernel-driver names that reveal each family member; None for a name
  /// belonging to no member — including the proprietary stack's names, which
  /// aren't this family's and are recognised before the family is consulted. The
  /// software fallback is revealed by no kernel driver, so no name maps to it.
  pub fn for_kernel_driver(kernel_driver: &str) -> Option<MesaVariant> {
    match kernel_driver {
      "i915" | "xe" => Some(MesaVariant::Intel),
      "amdgpu" | "radeon" => Some(MesaVariant::Radeon),
      "nouveau" => Some(MesaVariant::Nouveau),
      "virtio_gpu" | "virtio_pci" => Some(MesaVariant::Virtio),
      "vmwgfx" => Some(MesaVariant::Vmware),
      "panfrost" => Some(MesaVariant::Panfrost),
      "msm" => Some(MesaVariant::Freedreno),
      "vc4" | "v3d" => Some(MesaVariant::Broadcom),
      _ => None,
    }
  }

  /// The libraries this member expects from the host — the member's own fact,
  /// complete over the family, the software fallback included even though no card
  /// report reaches it.
  pub fn sonames(self) -> &'static [&'static str] {
    match self {
      MesaVariant::Intel => SONAMES_INTEL,
      MesaVariant::Radeon => SONAMES_RADEON,
      MesaVariant::Nouveau => SONAMES_NOUVEAU,
      MesaVariant::Virtio => SONAMES_VIRTIO,
      MesaVariant::Panfrost => SONAMES_PANFROST,
      MesaVariant::Freedreno => SONAMES_FREEDRENO,
      MesaVariant::Broadcom => SONAMES_BROADCOM,
      MesaVariant::Vmware => SONAMES_VMWARE,
      MesaVariant::Lvp => SONAMES_LVP,
    }
  }

  /// The display name the card report shows for this member, naming both the
  /// family and the specific driver at a glance.
  pub fn label(self) -> &'static str {
    match self {
      MesaVariant::Intel => "Mesa intel",
      MesaVariant::Radeon => "Mesa radeon",
      MesaVariant::Nouveau => "Mesa nouveau",
      MesaVariant::Virtio => "Mesa virtio",
      MesaVariant::Panfrost => "Mesa panfrost",
      MesaVariant::Freedreno => "Mesa freedreno",
      MesaVariant::Broadcom => "Mesa broadcom",
      MesaVariant::Vmware => "Mesa vmwgfx",
      MesaVariant::Lvp => "Mesa lavapipe",
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn for_kernel_driver_maps_each_world() {
    assert!(matches!(UserspaceDriver::for_kernel_driver("i915"), UserspaceDriver::Mesa(MesaVariant::Intel)));
    assert!(matches!(UserspaceDriver::for_kernel_driver("amdgpu"), UserspaceDriver::Mesa(MesaVariant::Radeon)));
    assert!(matches!(UserspaceDriver::for_kernel_driver("nvidia"), UserspaceDriver::NvidiaProprietary));
    assert!(matches!(UserspaceDriver::for_kernel_driver("floppy"), UserspaceDriver::Unknown));
    assert!(matches!(UserspaceDriver::for_kernel_driver(""), UserspaceDriver::Unknown));
  }

  #[test]
  fn sonames_follow_the_member() {
    // The library list is the member's own fact: the world's answer and
    // the member's answer are one and the same, never a stored copy.
    assert_eq!(UserspaceDriver::Mesa(MesaVariant::Intel).sonames(), MesaVariant::Intel.sonames());
    assert_eq!(UserspaceDriver::NvidiaProprietary.sonames(), SONAMES_NVIDIA);
    assert!(UserspaceDriver::Unknown.sonames().is_empty());
    // Total over the family: the software fallback answers too.
    assert_eq!(MesaVariant::Lvp.sonames(), SONAMES_LVP);
  }

  #[test]
  fn labels_name_member_and_worlds() {
    assert_eq!(UserspaceDriver::Mesa(MesaVariant::Vmware).label(), "Mesa vmwgfx");
    assert_eq!(UserspaceDriver::Mesa(MesaVariant::Lvp).label(), "Mesa lavapipe");
    assert_eq!(UserspaceDriver::NvidiaProprietary.label(), "NVIDIA proprietary");
    assert_eq!(UserspaceDriver::Unknown.label(), "unknown");
  }
}
