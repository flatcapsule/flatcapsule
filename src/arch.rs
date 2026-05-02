//! Static, per-architecture reference data and the routines that use it.
//!
//! Libraries and sound-plugin directories sit at locations that vary by
//! architecture and by distribution. Reporting on a host correctly needs those
//! locations exactly, and needs to tell one architecture's files from another's
//! on a machine that hosts several. This module holds a fixed set of supported
//! architectures, each with the facts the run reads — canonical name, ELF machine
//! marking, and library and audio-plugin search dirs — plus routines to resolve a
//! library name against them. Read-only; walking a real directory with these
//! facts belongs to the tree.

use std::path::Path;

use anyhow::{Result, anyhow};

// The machine markings belong to the module that owns the object format; the
// table only quotes them.
use crate::shared_object::{EM_386, EM_AARCH64, EM_ARM, EM_X86_64, machine};

/// One supported architecture, reduced to the facts a library lookup needs: where
/// its libraries live, and how to tell its ELF objects from other architectures'.
/// Static reference data only — no per-run state — so the same value is shared by
/// every lookup naming that architecture.
#[derive(Debug, Clone, Copy)]
pub struct Arch {
  /// The multiarch tuple naming this architecture. Its public identity: what a
  /// user types to request it, and what the report shows it as.
  pub tuple: &'static str,
  /// The machine marking an ELF object for this architecture carries in its
  /// header. Used to disambiguate on distributions that put every
  /// architecture's libraries in one flat directory, where a name-only search
  /// for a 32-bit library could return the 64-bit copy beside it. Matching this
  /// rejects the wrong-architecture object, which no later step could recover
  /// from.
  pub elf_machine: u16,
  /// Where this architecture's libraries are looked for beneath a root, most
  /// specific first. Distributions disagree — some give each architecture its
  /// own directory, some share one flat tree — so resolving a name means trying
  /// these in turn. The per-architecture directory comes before the shared one,
  /// so a host with both yields the correct copy. The audio plugin
  /// subdirectories are listed too, since the ALSA bridges and PipeWire support
  /// plugins live below the flat library directory rather than in it. Used by the
  /// availability diagnostics.
  pub search_dirs: &'static [&'static str],
}

/// Every architecture flatcapsule supports, one fixed entry each. The closed set
/// it can resolve libraries for, and the authority every other step defers to: an
/// explicit request is validated against it, and a run naming none reports on all
/// of it. Adding an architecture means adding an entry here and nowhere else.
pub const ALL: &[Arch] = &[
  Arch {
    tuple: "x86_64-linux-gnu",
    elf_machine: EM_X86_64,
    search_dirs: &[
      "usr/lib/x86_64-linux-gnu",
      "usr/lib64",
      "usr/lib",
      "usr/lib/x86_64-linux-gnu/alsa-lib",
      "usr/lib/x86_64-linux-gnu/pipewire-0.3/jack",
      "usr/lib/x86_64-linux-gnu/spa-0.2/support",
      "usr/lib/x86_64-linux-gnu/pulseaudio",
      "usr/lib64/alsa-lib",
      "usr/lib64/pipewire-0.3/jack",
      "usr/lib64/spa-0.2/support",
      "usr/lib64/pulseaudio",
      "usr/lib/alsa-lib",
      "usr/lib/pipewire-0.3/jack",
      "usr/lib/spa-0.2/support",
      "usr/lib/pulseaudio",
    ],
  },
  Arch {
    tuple: "i386-linux-gnu",
    elf_machine: EM_386,
    search_dirs: &[
      "usr/lib/i386-linux-gnu",
      "usr/lib32",
      "usr/lib",
      "usr/lib/i386-linux-gnu/alsa-lib",
      "usr/lib/i386-linux-gnu/pipewire-0.3/jack",
      "usr/lib/i386-linux-gnu/spa-0.2/support",
      "usr/lib/i386-linux-gnu/pulseaudio",
      "usr/lib32/alsa-lib",
      "usr/lib32/pipewire-0.3/jack",
      "usr/lib32/spa-0.2/support",
      "usr/lib32/pulseaudio",
      "usr/lib/alsa-lib",
      "usr/lib/pipewire-0.3/jack",
      "usr/lib/spa-0.2/support",
      "usr/lib/pulseaudio",
    ],
  },
  Arch {
    tuple: "aarch64-linux-gnu",
    elf_machine: EM_AARCH64,
    search_dirs: &[
      "usr/lib/aarch64-linux-gnu",
      "usr/lib",
      "usr/lib/aarch64-linux-gnu/alsa-lib",
      "usr/lib/aarch64-linux-gnu/pipewire-0.3/jack",
      "usr/lib/aarch64-linux-gnu/spa-0.2/support",
      "usr/lib/aarch64-linux-gnu/pulseaudio",
      "usr/lib/alsa-lib",
      "usr/lib/pipewire-0.3/jack",
      "usr/lib/spa-0.2/support",
      "usr/lib/pulseaudio",
    ],
  },
  Arch {
    tuple: "arm-linux-gnueabihf",
    elf_machine: EM_ARM,
    search_dirs: &[
      "usr/lib/arm-linux-gnueabihf",
      "usr/lib",
      "usr/lib/arm-linux-gnueabihf/alsa-lib",
      "usr/lib/arm-linux-gnueabihf/pipewire-0.3/jack",
      "usr/lib/arm-linux-gnueabihf/spa-0.2/support",
      "usr/lib/arm-linux-gnueabihf/pulseaudio",
      "usr/lib/alsa-lib",
      "usr/lib/pipewire-0.3/jack",
      "usr/lib/spa-0.2/support",
      "usr/lib/pulseaudio",
    ],
  },
];

impl Arch {
  /// Looks up the reference entry for a tuple, turning a name from outside
  /// (typed on the command line) into a usable architecture. An unknown name
  /// yields None rather than a guess, so the caller can reject it instead of
  /// reporting on the wrong architecture.
  pub fn by_tuple(tuple: &str) -> Option<&'static Arch> {
    ALL.iter().find(|a| a.tuple == tuple)
  }

  /// Resolves the architectures named on the command line to reference entries,
  /// or the whole supported set when none was named. Every name must be
  /// supported; an unknown one is rejected with the offending text, so a typo or
  /// unsupported architecture stops the run instead of reporting on the wrong
  /// target.
  pub fn by_tuples(tuples: &[String]) -> Result<Vec<&'static Arch>> {
    if tuples.is_empty() {
      Ok(ALL.iter().collect())
    } else {
      tuples
        .iter()
        .map(|tuple| Arch::by_tuple(tuple).ok_or_else(|| anyhow!("unknown architecture tuple: '{}'", tuple)))
        .collect()
    }
  }

  /// Whether `path` is an ELF object built for this architecture. Lets
  /// resolution confirm a candidate really belongs to the architecture and isn't
  /// just a name match — the case where several architectures share a directory.
  /// Anything that can't be confirmed (won't open, too short, not ELF, wrong
  /// machine) is treated as no match, since the safe answer is to pass it over.
  pub fn matches_elf(&self, path: &Path) -> bool {
    machine(path) == Some(self.elf_machine)
  }
}
