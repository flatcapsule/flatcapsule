//! Static, per-architecture reference data and the routines that use it.
//!
//! Libraries, the program loader, and sound-plugin directories sit at locations
//! that vary by architecture and by distribution. Capturing host drivers
//! correctly needs those locations exactly, and needs to tell one
//! architecture's files from another's on a machine that hosts several. This
//! module holds a fixed set of supported architectures, each with the facts the
//! run reads — canonical name, ELF machine marking, loader path, and library and
//! audio-plugin search dirs — plus routines to resolve a library name to a file,
//! detect which architectures a rootfs can run, and find a loader through each
//! distro's symlinks. Read-only; it never decides what to capture or touches
//! output.

use std::path::Path;

use anyhow::{Result, anyhow};

// The `EM_*` machine markings live with the ELF reader that owns the object
// format; this module uses them to build the table and to confirm a candidate's
// architecture. The `FLAG_*` cache markings live with the loader-cache reader
// for the same reason.
use crate::ldcache::{FLAG_AARCH64_LIB64, FLAG_ARM_LIBHF, FLAG_ELF_LIBC6, FLAG_X8664_LIB64};
use crate::shared_object::{EM_386, EM_AARCH64, EM_ARM, EM_X86_64, SharedObject};

/// One supported architecture, reduced to the facts a capture needs to find and
/// identify its userspace: where its libraries and loader live, and how to tell
/// its ELF objects from other architectures'. Static reference data only — no
/// per-run state — so the same value is shared by the walk, the capture, the
/// manifest entry, and the diagnostics.
#[derive(Debug, Clone, Copy)]
pub struct Arch {
  /// The multiarch tuple naming this architecture. Its public identity: what a
  /// user types to request it, the captured-libraries subdirectory name, and the
  /// manifest key for its per-architecture entry.
  pub tuple: &'static str,
  /// The machine marking an ELF object for this architecture carries in its
  /// header. Used to disambiguate on distributions that put every
  /// architecture's libraries in one flat directory, where a name-only search
  /// for a 32-bit library could return the 64-bit copy beside it. Matching this
  /// rejects the wrong-architecture object, which no later step could recover
  /// from.
  pub elf_machine: u16,
  /// The canonical path of this architecture's program loader — what the kernel
  /// opens to start a binary. The anchor for everything loader-related: it marks
  /// which dependency is the loader rather than a library, it's where the host's
  /// real loader is sought, and it's where the consumer binds a loader override
  /// when the host C library was taken over the bundled one.
  pub pt_interp: &'static str,
  /// Other paths different distributions expose the same loader under, most
  /// canonical first. There is no single agreed location, so a binary built on
  /// one distro may name its loader at a path another rootfs never created; an
  /// override bound only at the canonical path would be missed. Detection treats
  /// any of these as evidence the architecture runs, and the manifest carries
  /// them so the consumer binds its override at every name.
  pub ld_linux_aliases: &'static [&'static str],
  /// Where this architecture's libraries are looked for beneath a root, most
  /// specific first. Distributions disagree — some give each architecture its
  /// own directory, some share one flat tree — so resolving a name means trying
  /// these in turn. The per-architecture directory comes before the shared one,
  /// so a host with both yields the correct copy. Used by the dependency walk
  /// and the availability diagnostics.
  pub search_dirs: &'static [&'static str],
  /// Sandbox-side directories where the captured PipeWire SPA plugins for this
  /// architecture must appear. PipeWire's support library has its plugin
  /// directory compiled in at build time, and distributions chose different
  /// ones; it can't be redirected per process, and a single env override would
  /// force one path onto both 64- and 32-bit processes. So the plugins are made
  /// present at every location a host build might expect, listed here for the
  /// consumer to bind. The 32-bit entry omits the flat shared path, which on a
  /// mixed machine belongs to the native architecture.
  pub spa_plugin_dirs_aliases: &'static [&'static str],
  /// Sandbox-side directories where the captured ALSA bridge plugins for this
  /// architecture must appear, for the same reason as the SPA aliases. ALSA's
  /// client library also finds its plugins at a build-time path that varies by
  /// distribution and can't be overridden per process without breaking mixed
  /// 32/64-bit runs, so the plugins are made present at every location, listed
  /// here. The 32-bit entry omits the flat shared path, same as the SPA list.
  pub alsa_plugin_dirs_aliases: &'static [&'static str],
  /// Sandbox-side directories where the captured GBM backends for this
  /// architecture must appear. libgbm dlopens its backend from a build-time
  /// directory that varies by distribution and can't be redirected per
  /// process, so the backends are made present at every location a host
  /// build might expect. The 32-bit entry omits the flat shared path, same
  /// as the SPA list.
  pub gbm_backend_dirs_aliases: &'static [&'static str],
  /// The flag word `ldconfig` stamps on this architecture's entries in
  /// `ld.so.cache`: the libc kind in the low bits combined with the
  /// architecture marking above them (the `FLAG_*` constants restated in
  /// `ldcache`). A multiarch cache lists every architecture's libraries in
  /// one table and the loader picks entries by this word, so asking whether
  /// the cache serves a name is only meaningful together with it.
  pub ld_cache_flags: u32,
}

/// Every architecture flatcapsule supports, one fixed entry each. The closed set
/// it can resolve libraries and loaders for, and the authority every other step
/// defers to: detection checks a rootfs against it, an explicit request is
/// validated against it, and an unspecified run captures all of it. Adding an
/// architecture means adding an entry here and nowhere else.
pub const ALL: &[Arch] = &[
  Arch {
    tuple: "x86_64-linux-gnu",
    elf_machine: EM_X86_64,
    pt_interp: "/lib64/ld-linux-x86-64.so.2",
    ld_linux_aliases: &[
      "/lib/x86_64-linux-gnu/ld-linux-x86-64.so.2",
      "/usr/lib/x86_64-linux-gnu/ld-linux-x86-64.so.2",
      "/usr/lib64/ld-linux-x86-64.so.2",
    ],
    search_dirs: &[
      "usr/lib/x86_64-linux-gnu",
      "lib/x86_64-linux-gnu",
      "usr/lib64",
      "lib64",
      "usr/lib",
      "lib",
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
      "usr/lib/x86_64-linux-gnu/gbm",
      "usr/lib64/gbm",
      "usr/lib/gbm",
    ],
    spa_plugin_dirs_aliases: &[
      "/usr/lib/x86_64-linux-gnu/spa-0.2",
      "/usr/lib/spa-0.2",
      "/usr/lib64/spa-0.2",
    ],
    alsa_plugin_dirs_aliases: &[
      "/usr/lib/x86_64-linux-gnu/alsa-lib",
      "/usr/lib/alsa-lib",
      "/usr/lib64/alsa-lib",
    ],
    gbm_backend_dirs_aliases: &["/usr/lib/x86_64-linux-gnu/gbm", "/usr/lib/gbm", "/usr/lib64/gbm"],
    ld_cache_flags: FLAG_ELF_LIBC6 | FLAG_X8664_LIB64,
  },
  Arch {
    tuple: "i386-linux-gnu",
    elf_machine: EM_386,
    pt_interp: "/lib/ld-linux.so.2",
    ld_linux_aliases: &[
      "/lib/i386-linux-gnu/ld-linux.so.2",
      "/usr/lib/i386-linux-gnu/ld-linux.so.2",
    ],
    search_dirs: &[
      "usr/lib/i386-linux-gnu",
      "lib/i386-linux-gnu",
      "usr/lib32",
      "lib32",
      "usr/lib",
      "lib",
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
      "usr/lib/i386-linux-gnu/gbm",
      "usr/lib32/gbm",
    ],
    spa_plugin_dirs_aliases: &["/usr/lib/i386-linux-gnu/spa-0.2", "/usr/lib32/spa-0.2"],
    alsa_plugin_dirs_aliases: &["/usr/lib/i386-linux-gnu/alsa-lib", "/usr/lib32/alsa-lib"],
    gbm_backend_dirs_aliases: &["/usr/lib/i386-linux-gnu/gbm", "/usr/lib32/gbm"],
    // 32-bit x86 carries no architecture bits beside the libc kind.
    ld_cache_flags: FLAG_ELF_LIBC6,
  },
  Arch {
    tuple: "aarch64-linux-gnu",
    elf_machine: EM_AARCH64,
    pt_interp: "/lib/ld-linux-aarch64.so.1",
    ld_linux_aliases: &[
      "/lib/aarch64-linux-gnu/ld-linux-aarch64.so.1",
      "/usr/lib/aarch64-linux-gnu/ld-linux-aarch64.so.1",
    ],
    search_dirs: &[
      "usr/lib/aarch64-linux-gnu",
      "lib/aarch64-linux-gnu",
      "usr/lib",
      "lib",
      "usr/lib/aarch64-linux-gnu/alsa-lib",
      "usr/lib/aarch64-linux-gnu/pipewire-0.3/jack",
      "usr/lib/aarch64-linux-gnu/spa-0.2/support",
      "usr/lib/aarch64-linux-gnu/pulseaudio",
      "usr/lib/alsa-lib",
      "usr/lib/pipewire-0.3/jack",
      "usr/lib/spa-0.2/support",
      "usr/lib/pulseaudio",
      "usr/lib/aarch64-linux-gnu/gbm",
      "usr/lib/gbm",
    ],
    spa_plugin_dirs_aliases: &[
      "/usr/lib/aarch64-linux-gnu/spa-0.2",
      "/usr/lib/spa-0.2",
      "/usr/lib64/spa-0.2",
    ],
    alsa_plugin_dirs_aliases: &[
      "/usr/lib/aarch64-linux-gnu/alsa-lib",
      "/usr/lib/alsa-lib",
      "/usr/lib64/alsa-lib",
    ],
    gbm_backend_dirs_aliases: &["/usr/lib/aarch64-linux-gnu/gbm", "/usr/lib/gbm", "/usr/lib64/gbm"],
    ld_cache_flags: FLAG_ELF_LIBC6 | FLAG_AARCH64_LIB64,
  },
  Arch {
    tuple: "arm-linux-gnueabihf",
    elf_machine: EM_ARM,
    pt_interp: "/lib/ld-linux-armhf.so.3",
    ld_linux_aliases: &[
      "/lib/arm-linux-gnueabihf/ld-linux-armhf.so.3",
      "/usr/lib/arm-linux-gnueabihf/ld-linux-armhf.so.3",
    ],
    search_dirs: &[
      "usr/lib/arm-linux-gnueabihf",
      "lib/arm-linux-gnueabihf",
      "usr/lib",
      "lib",
      "usr/lib/arm-linux-gnueabihf/alsa-lib",
      "usr/lib/arm-linux-gnueabihf/pipewire-0.3/jack",
      "usr/lib/arm-linux-gnueabihf/spa-0.2/support",
      "usr/lib/arm-linux-gnueabihf/pulseaudio",
      "usr/lib/alsa-lib",
      "usr/lib/pipewire-0.3/jack",
      "usr/lib/spa-0.2/support",
      "usr/lib/pulseaudio",
      "usr/lib/arm-linux-gnueabihf/gbm",
      "usr/lib/gbm",
    ],
    spa_plugin_dirs_aliases: &["/usr/lib/arm-linux-gnueabihf/spa-0.2", "/usr/lib/spa-0.2"],
    alsa_plugin_dirs_aliases: &["/usr/lib/arm-linux-gnueabihf/alsa-lib", "/usr/lib/alsa-lib"],
    gbm_backend_dirs_aliases: &["/usr/lib/arm-linux-gnueabihf/gbm", "/usr/lib/gbm"],
    ld_cache_flags: FLAG_ELF_LIBC6 | FLAG_ARM_LIBHF,
  },
];

impl Arch {
  /// Looks up the reference entry for a tuple, turning a name from outside
  /// (typed on the command line) into a usable architecture. An unknown name
  /// yields None rather than a guess, so the caller can reject it instead of
  /// capturing for the wrong architecture.
  pub fn by_tuple(tuple: &str) -> Option<&'static Arch> {
    ALL.iter().find(|a| a.tuple == tuple)
  }

  /// Whether `path` is an ELF object built for this architecture. Lets
  /// resolution confirm a candidate really belongs to the architecture and isn't
  /// just a name match — the case where several architectures share a directory.
  /// Anything that can't be confirmed (won't open, too short, not ELF, wrong
  /// machine) is treated as no match, since the safe answer is to pass it over.
  pub fn matches_elf(&self, path: &Path) -> bool {
    SharedObject::machine(path) == Some(self.elf_machine)
  }

  /// Detects which supported architectures a rootfs can run, so a capture with no
  /// explicit architecture targets exactly the right ones. The signal is the
  /// program loader: a root that runs an architecture's binaries carries its
  /// loader, at the canonical path or any alias. A root with no loader for any
  /// supported architecture is an error, not an empty result, since such a
  /// capture could produce nothing.
  pub fn detect_in(path_dir_rootfs: &Path) -> Result<Vec<&'static Arch>> {
    let found: Vec<&'static Arch> = ALL.iter().filter(|arch| arch.has_loader_in(path_dir_rootfs)).collect();
    if found.is_empty() {
      return Err(anyhow!(
        "no supported architecture found in rootfs {}: no ld-linux file at any known path",
        path_dir_rootfs.display(),
      ));
    }
    Ok(found)
  }

  /// Whether this architecture's program loader is present under `rootfs` —
  /// at the canonical PT_INTERP path or any known alias. The loader's presence
  /// is the signal `detect` uses to decide the rootfs can run this
  /// architecture's binaries. Each candidate path is anchored under `rootfs`,
  /// so the leading slash is stripped first (an absolute join would discard the
  /// prefix).
  fn has_loader_in(&self, rootfs: &Path) -> bool {
    std::iter::once(self.pt_interp)
      .chain(self.ld_linux_aliases.iter().copied())
      .any(|loader| rootfs.join(loader.trim_start_matches('/')).exists())
  }

  /// Resolves the architectures named on the command line to reference entries,
  /// or the whole supported set when none was named. Every name must be
  /// supported; an unknown one is rejected with the offending text, so a typo or
  /// unsupported architecture stops the run instead of capturing for the wrong
  /// target. Used by both analysis and capture.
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

  /// Whether a name seen during the walk is this architecture's program loader
  /// rather than an ordinary library. The loader appears as a dependency like
  /// any other but must not go into the captured-library tree — it's handled as
  /// the matched-pair override the manifest records separately. Telling it apart
  /// lets the walk drop it from the closure.
  pub fn is_runtime_linker(&self, soname: &str) -> bool {
    self.pt_interp.rsplit('/').next().is_some_and(|name| name == soname)
  }
}
