//! The record a capture writes for its consumer to read.
//!
//! Every detail a run discovers outlives the run. These details include the
//! host libraries the run took and where it placed them, plus how the loader
//! needs an override and which sound server the host runs. The program that
//! binds the host drivers into the sandbox runs as a separate consumer at
//! every sandbox launch, long after flatcapsule exits. This file defines that
//! record and writes it to disk. It covers the producer side of the contract,
//! a plain declarative statement of what the consumer must mount and where. It
//! knows nothing of how a consumer performs a bind or whether that bind
//! succeeds. It serialises what the earlier stages decided and leaves the rest
//! to the reader.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, anyhow};
use serde::Serialize;

/// The whole-run summary of a capture, and the one document the consumer reads
/// to learn what host driver userspace to bind into the sandbox and where.
/// The run assembles it at the end by folding every step's results into one
/// serialisable shape. The audio record stays absent unless audio capture ran,
/// so the document stays honest about which stacks a run touched. Absence means
/// the run skipped this stack, never that it captured an empty one.
#[derive(Debug, Serialize)]
pub struct Manifest {
  /// The wiring for every architecture the run captured, in capture order.
  /// A rootfs that runs one architecture yields one entry. A multilib rootfs,
  /// such as one set up for Wine with both 64- and 32-bit binaries, yields one
  /// per architecture, and the consumer binds each so a process of any width
  /// finds its matching loader and libraries.
  pub archs: Vec<EntryManifest>,
  /// Every mount the consumer must perform beyond the per-architecture
  /// library directories, in emission order. An entry exists when its
  /// captured tree exists.
  pub binds: Vec<Bind>,
  /// The audio facts observed at capture time. Absence marks a run without
  /// audio.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub audio: Option<AudioInfo>,
}

/// One mount the consumer must perform, covering a captured tree (a directory
/// or a single file) and every absolute sandbox path where that tree must
/// appear.
#[derive(Debug, Clone, Serialize)]
pub struct Bind {
  /// The capsule the consumer must enable at launch for this mount to apply.
  pub kind: BindKind,
  /// The captured tree, relative to the output root.
  pub path_rel_src: String,
  /// Every sandbox destination to bind the tree at, most-preferred first,
  /// one per directory a host build might search, since a single-valued
  /// environment override can't serve two widths at once.
  pub paths_dst: Vec<String>,
}

/// The capsule a bind belongs to, in the same vocabulary as the consumer's
/// enable switches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum BindKind {
  Gpu,
  Audio,
}

/// The audio facts a capture observed, recorded so the consumer and the
/// diagnostics act on the same answer without probing the host again.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct AudioInfo {
  /// The sound server owning the host session.
  pub server: AudioServer,
}

impl Manifest {
  /// Writes the assembled record to `manifest.json` under the output root, where
  /// the consumer reads it. Until this succeeds the run has produced symlinks and
  /// configs but nothing telling the consumer how to use them. A serialise or
  /// write failure reports the path, since a truncated or missing manifest
  /// would leave the consumer with no instructions.
  pub fn write(&self, path_dir_out: &Path) -> Result<()> {
    let path_file = path_dir_out.join("manifest.json");
    let json = serde_json::to_string_pretty(self).map_err(|e| anyhow!("serializing manifest: {}", e))?;
    fs::write(&path_file, json).with_context(|| format!("writing {}", path_file.display()))?;
    Ok(())
  }
}

/// Which of the three audio worlds the host runs. Audio userspace needs
/// per-server handling, because the client libraries, the plugins they load,
/// and the configuration wiring them together all depend on the sound server
/// the session talks to. The code decides this once when it inspects the host,
/// then carries the answer so later choices (the config template, the relevant
/// plugins, the report text) happen without re-inspecting the host and risking
/// a different answer. The set stays closed because these cases cover every
/// possibility, namely the modern server, the legacy server it replaced, and
/// the bare kernel interface when neither server exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum AudioServer {
  /// The modern sound server runs live. Its client stack and SPA support
  /// plugins belong in the capture, and its redirect template provides the
  /// one to emit.
  Pipewire,
  /// The legacy sound server runs live while the modern one stays absent. The
  /// code chooses this option after ruling out the modern server, since the
  /// two can coexist and the modern one wins.
  Pulseaudio,
  /// No sound server answers, so audio goes to the kernel directly. With no
  /// daemon to bridge to and no redirect to write, the rootfs's own ALSA path
  /// handles playback.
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

/// Everything the consumer needs for wiring one architecture inside the
/// sandbox. A machine sometimes hosts binaries of more than one width. Each
/// width carries its own loader plus its library directory and plugin
/// locations, and this struct gathers that data for one of them. The capture
/// produces it for each architecture and collects it into the whole-run
/// manifest. The audio post-walk also reads it, since it needs where each
/// architecture's captured libraries sit before gathering the audio plugins
/// among them into their loader-expected subdirectories. The struct stays
/// purely declarative, stating what to bind and where and leaving the binding
/// to the consumer.
#[derive(Debug, Clone, Serialize)]
pub struct EntryManifest {
  /// The multiarch name of this architecture, doubling as its identity throughout
  /// the record and the directory name its captured libraries live under. One name
  /// for both keeps the on-disk layout legible and removes ambiguity about which
  /// entry owns which directory.
  pub tuple: String,
  /// Where, relative to the output root, the capture placed this architecture's
  /// libraries. The consumer mounts this in the sandbox and has the loader
  /// search it ahead of the rootfs's own libraries, so the host's driver
  /// userspace wins wherever the capture took it.
  pub path_dir_lib: String,
  /// The host's program loader on the outer filesystem, recorded when the host
  /// C library replaced the bundled one. Both travel as a matched pair. A
  /// capture that takes the C library needs the loader override too because
  /// the process would crash before its entry point without it. The pair
  /// appears when the loader needs an override and stays absent when the
  /// bundled loader remains the right one to keep. The record gives a plain
  /// host path rather than a sandbox-relative one since the consumer resolves
  /// it while setting up the binds before the sandbox exists.
  pub path_file_ld_linux_override: Option<String>,
  /// The loader path the kernel reads out of this architecture's executables.
  /// With an override in force, this path names the destination in front of
  /// it, where a running program looks for its loader and where the host
  /// loader must appear.
  pub path_file_pt_interp: String,
  /// Other paths that name the same loader across distributions. Any that exist in
  /// the rootfs must also get the override, so a program expecting the loader under
  /// any of these names still finds the host one.
  pub paths_file_pt_interp_aliases: Vec<String>,
  /// The loader destination after following every rootfs symlink through to a
  /// single real file, present alongside the override for the same reason that
  /// override exists. The consumer prefers this path over the nominal loader
  /// path and its aliases, because a bind can't apply at a path whose parent
  /// itself takes the form of a symlink. A mount point needs the resolved
  /// real-file location.
  pub path_file_pt_interp_canonical: Option<String>,
}

#[cfg(test)]
mod tests {
  use super::*;

  /// Pins the serialized shape of the cross-repository contract. The consumer
  /// in FlatImage parses this exact JSON, and no test in either repository
  /// would catch a drift. The assertion below states the producer's half.
  #[test]
  fn bind_and_audio_serialize_to_the_contract_shape() {
    let bind = Bind {
      kind: BindKind::Gpu,
      path_rel_src: "lib/x86_64-linux-gnu/gbm".to_string(),
      paths_dst: vec!["/usr/lib/x86_64-linux-gnu/gbm".to_string(), "/usr/lib/gbm".to_string()],
    };
    let json = serde_json::to_value(&bind).unwrap();
    assert_eq!(
      json,
      serde_json::json!({
        "kind": "gpu",
        "path_rel_src": "lib/x86_64-linux-gnu/gbm",
        "paths_dst": ["/usr/lib/x86_64-linux-gnu/gbm", "/usr/lib/gbm"]
      })
    );
    let audio = AudioInfo {
      server: AudioServer::Pipewire,
    };
    assert_eq!(serde_json::to_value(audio).unwrap(), serde_json::json!({ "server": "pipewire" }));
  }

  /// A manifest with no audio must omit the audio record entirely. Absence
  /// means the run captured no audio, and the consumer relies on that
  /// distinction.
  #[test]
  fn manifest_without_audio_omits_the_audio_key() {
    let manifest = Manifest {
      archs: Vec::new(),
      binds: Vec::new(),
      audio: None,
    };
    let json = serde_json::to_value(&manifest).unwrap();
    assert!(json.get("audio").is_none(), "GPU-only manifest must not carry an audio key");
    assert!(json.get("binds").is_some(), "binds is always present, empty or not");
  }
}
