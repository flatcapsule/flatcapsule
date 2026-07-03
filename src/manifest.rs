//! The manifest: the record a capture writes for its consumer to read.
//!
//! Everything a run discovers — which host libraries were taken, where they were
//! placed, how the loader must be overridden, which sound server the host runs —
//! must outlive the run, because the program that binds the host drivers into the
//! sandbox is a separate consumer that runs at every sandbox launch, long after
//! flatcapsule exits. This file defines that record and writes it to disk. It is
//! the producer side of the contract: a plain declarative statement of what the
//! consumer must mount and where. It knows nothing of how a bind is performed or
//! whether it succeeds — it serialises what the earlier stages decided and leaves
//! the rest to the reader.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, anyhow};
use serde::Serialize;

/// The whole-run summary of a capture: the one document the consumer reads to
/// learn what host driver userspace to bind into the sandbox and where. Assembled
/// at the end of a run by folding every step's results — the per-architecture GPU
/// results, the Vulkan ICD rewrite, and the audio post-walk — into one
/// serialisable shape. Most fields concern audio and are absent unless audio
/// capture ran, so the record stays honest about which stacks a run touched: an
/// absent field means "this stack wasn't captured", never "captured but empty".
#[derive(Debug, Serialize)]
pub struct Manifest {
  /// The wiring for every architecture the run captured, in capture order.
  /// A rootfs that runs one architecture yields one entry; a multilib rootfs (for
  /// instance one set up for Wine, running both 64- and 32-bit binaries) yields
  /// one per architecture, and the consumer binds each so a process of any width
  /// finds its matching loader and libraries.
  pub archs: Vec<EntryManifest>,
  /// Where, relative to the output root, the reissued Vulkan driver manifests
  /// were written, for the consumer to mount over the sandbox's own. Empty when
  /// nothing was reissued — no host driver manifest named a captured library — in
  /// which case the bundled rootfs's own manifests are the right ones and stand
  /// as they are.
  pub path_dir_vulkan_icd: String,
  /// Where, relative to the output root, the generated ALSA redirect was written.
  /// Present only when audio capture ran and the host runs a real sound server;
  /// absent for an audio-less run, and absent when the host has no sound server at
  /// all (ALSA talks to the kernel directly, nothing to redirect).
  #[serde(skip_serializing_if = "Option::is_none")]
  pub path_file_alsa_config: Option<String>,
  /// The subdirectory, relative to each architecture's captured-library
  /// directory, the ALSA bridge plugins were gathered into so the ALSA loader
  /// finds them. Present only when audio capture ran and at least one such plugin
  /// was taken from the host.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub path_dir_alsa_plugin: Option<String>,
  /// The subdirectory, relative to each architecture's captured-library
  /// directory, the captured PipeWire SPA support plugins were gathered into so
  /// the SPA loader finds them. Present only when audio capture ran and at least
  /// one such plugin was taken from the host.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub path_dir_spa_plugin: Option<String>,
  /// Where, relative to the output root, the host's ALSA data tree was mirrored as
  /// a symlink farm pointing back at the host. Present only when audio capture ran
  /// and the host has such a tree.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub path_dir_alsa_data: Option<String>,
  /// Where, relative to the output root, the host's PipeWire client configuration
  /// tree was mirrored as a symlink farm pointing back at the host. Present only
  /// when audio capture ran and the host has such a tree.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub path_dir_pipewire_data: Option<String>,
  /// Where, relative to the output root, the host's SOF firmware topology was
  /// mirrored as a symlink farm. Present only when the host has such a tree, which
  /// is the exception — most desktop hardware doesn't use SOF — so this is absent
  /// on most machines.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub path_dir_alsa_topology: Option<String>,
  /// Which sound server the host ran when audio was captured. The consumer uses it
  /// to apply server-specific behaviour without probing the host again, and
  /// diagnostic reports show it. Present only when audio capture ran; absent marks
  /// a GPU-only run.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub audio_server: Option<AudioServer>,
}

impl Manifest {
  /// Writes the assembled record to `manifest.json` under the output root, where
  /// the consumer reads it. Until this succeeds the run has produced symlinks and
  /// configs but nothing telling the consumer how to use them. A serialise or
  /// write failure is reported with the path, since a truncated or missing
  /// manifest would leave the consumer with no instructions.
  pub fn write(&self, path_dir_out: &Path) -> Result<()> {
    let path_file = path_dir_out.join("manifest.json");
    let json = serde_json::to_string_pretty(self).map_err(|e| anyhow!("serializing manifest: {}", e))?;
    fs::write(&path_file, json).with_context(|| format!("writing {}", path_file.display()))?;
    Ok(())
  }
}

/// Which of the three audio worlds the host runs. Audio userspace can't be
/// captured generically: the client libraries, the plugins they load, and the
/// configuration wiring them together all depend on the sound server the session
/// talks to. This is decided once when the host is inspected, then carried so
/// every later choice — which config template to emit, which plugins matter, what
/// to report — is made without re-inspecting the host and risking a different
/// answer. A closed set because these three cases are exhaustive: the modern
/// server, the legacy server it replaced, and the bare kernel interface when
/// neither is present.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum AudioServer {
  /// The modern sound server is live. Its client stack and SPA support plugins are
  /// the ones worth capturing, and its redirect template is the one to emit.
  Pipewire,
  /// The legacy sound server is live and the modern one isn't. Chosen only after
  /// the modern server is ruled out, since the two can coexist and the modern one
  /// is preferred.
  Pulseaudio,
  /// Neither sound server is reachable, so audio goes to the kernel directly. No
  /// daemon to bridge to and no redirect to write — the rootfs's own ALSA path
  /// stands on its own.
  AlsaOnly,
}

impl AudioServer {
  /// The stable, human-readable name of the sound server, in the same spelling the
  /// serialised form uses. Diagnostic reports show this text and take it from here
  /// rather than the serialiser, so the two renderings always agree.
  pub fn label(&self) -> &'static str {
    match self {
      Self::Pipewire => "pipewire",
      Self::Pulseaudio => "pulseaudio",
      Self::AlsaOnly => "alsa-only",
    }
  }
}

/// Everything the consumer needs to wire up one architecture inside the sandbox.
/// A machine may run binaries of more than one width, each with its own loader,
/// library directory, and plugin locations; this gathers all of that for one of
/// them. Produced by capturing one architecture and collected into the whole-run
/// manifest. The audio post-walk also reads it, since it needs where each
/// architecture's captured libraries are before gathering the audio plugins among
/// them into their loader-expected subdirectories. Purely declarative — it states
/// what to bind and where, and leaves the binding to the consumer.
#[derive(Debug, Clone, Serialize)]
pub struct EntryManifest {
  /// The multiarch name of this architecture, doubling as its identity throughout
  /// the record and the directory name its captured libraries live under. One name
  /// for both keeps the on-disk layout legible and removes ambiguity about which
  /// entry owns which directory.
  pub tuple: String,
  /// Where, relative to the output root, this architecture's captured libraries
  /// were placed. The consumer mounts this in the sandbox and has the loader
  /// search it ahead of the rootfs's own libraries, so the host's driver userspace
  /// wins wherever it was taken.
  pub path_dir_lib: String,
  /// The host's program loader on the outer filesystem, recorded only when the
  /// host C library was taken over the bundled one. Capturing the C library
  /// without overriding the loader would crash the process before its entry point,
  /// so the two travel as a matched pair: present exactly when the loader must be
  /// overridden, absent when the bundled loader is the right one to keep. Given as
  /// a plain host path, not sandbox-relative, since the consumer resolves it while
  /// setting up the binds — before the sandbox exists.
  pub path_file_ld_linux_override: Option<String>,
  /// The loader path the kernel reads out of this architecture's executables. When
  /// an override is in force, this is the destination it stands in front of —
  /// where a running program looks for its loader, so where the host loader must
  /// appear.
  pub path_file_pt_interp: String,
  /// Other paths that name the same loader across distributions. Any that exist in
  /// the rootfs must also get the override, so a program expecting the loader under
  /// any of these names still finds the host one.
  pub paths_file_pt_interp_aliases: Vec<String>,
  /// The loader destination after every rootfs symlink is followed to a single
  /// real file, present alongside the override for the same reason it exists. The
  /// consumer prefers this over the nominal loader path and its aliases because a
  /// bind can't be planted on a path whose parent is itself a symlink — only the
  /// resolved real-file location is a valid mount point.
  pub path_file_pt_interp_canonical: Option<String>,
  /// The sandbox locations to bind the captured SPA plugin tree at, most-preferred
  /// first. Per architecture, bound at every alias rather than steered by an
  /// environment variable, since a single-valued variable can't serve binaries of
  /// two widths at once.
  pub paths_dir_spa_plugin_aliases: Vec<String>,
  /// The sandbox locations to bind the captured ALSA bridge plugin tree at,
  /// most-preferred first. Bound at every alias for the same multiarch reason as
  /// the SPA aliases.
  pub paths_dir_alsa_plugin_aliases: Vec<String>,
}
