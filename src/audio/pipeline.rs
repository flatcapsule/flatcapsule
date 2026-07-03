//! The audio arrangement step that follows capture: place the captured plugins
//! where their loaders look, steer ALSA clients at the host's sound server, and
//! make the host's audio data reachable inside the sandbox.
//!
//! Capturing the client libraries is only half the work — an application holding
//! them still can't reach the host's sound server until they're placed where
//! their loaders search and told which server to talk to. After every
//! architecture is captured, this moves the captured plugins into the
//! subdirectories their loaders search, writes a default-device redirect steering
//! ALSA clients at whichever sound server the host runs, and makes the host's
//! audio data — device profiles, server config, firmware topology — reachable
//! inside the sandbox.
//!
//! The shape of all this is set by the one fact the application can't influence:
//! which sound server owns the host session. That selects the redirect template
//! and whether any redirect is written. The result is folded into the manifest.
//! The audio counterpart to the Vulkan ICD rewrite.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result};

use crate::env::Env;
use crate::internal::tree_mirror::TreeMirror;
use crate::manifest::AudioServer;
use crate::outcome::{AudioOutcome, CapturePool};

/// The redirect an ALSA client reads when the host session is owned by PipeWire.
/// Software opening the system's default playback or capture device assumes plain
/// ALSA hardware; this re-points those defaults at the captured PipeWire bridge so
/// unmodified applications reach the running server. Used as the redirect body only
/// when a live PipeWire server was found.
const TEMPLATE_CONF_PIPEWIRE: &str = r#"# Use PipeWire by default
pcm.!default {
    type pipewire
    playback_node "-1"
    capture_node "-1"
}
ctl.!default {
    type pipewire
}
"#;

/// The redirect an ALSA client reads when the host session is owned by PulseAudio.
/// Same purpose as the PipeWire form — steering the default playback and capture
/// devices at the captured server bridge — but keeps a hardware fallback so a
/// client still has somewhere to go if the server is unreachable. Used when a live
/// PulseAudio server, and no PipeWire server, was found.
const TEMPLATE_CONF_PULSEAUDIO: &str = r#"# Use PulseAudio plugin hw
pcm.!default {
    type pulse
    fallback "sysdefault"
    hint {
        show on
        description "Default ALSA Output (currently PulseAudio Sound Server)"
    }
}
ctl.!default {
    type pulse
    fallback "sysdefault"
}
"#;

/// One family of captured audio plugins: the soname shape marking its members,
/// the subdirectory its loader searches beneath each architecture's
/// captured-library directory, and the name the manifest records. The two
/// constants below are the whole set — which sonames belong to a family and where
/// its loader looks are fixed by the upstream projects, not by any run.
struct PluginFamily {
  /// The leading run every member's soname shares; with the `.so` suffix it's the
  /// family's whole membership test, distinct enough to tell members from ordinary
  /// captured libraries.
  soname_prefix: &'static str,
  /// The subdirectory, beneath each architecture's captured-library directory,
  /// this family's loader searches — captured plugins are moved here so they're
  /// reachable, not just present.
  path_dir_loader: &'static str,
  /// The family's location as the manifest records it for the consumer — a parent
  /// of the loader directory for one family, the directory itself for the other,
  /// since the consumer must bind what the loader's search is rooted at.
  path_rel_manifest: &'static str,
}

impl PluginFamily {
  /// ALSA's bridge plugins — the adapters that let an ALSA client
  /// speak to a modern sound server, loaded by ALSA from
  /// configuration at the moment a stream opens.
  const ALSA_BRIDGE: PluginFamily = PluginFamily {
    soname_prefix: "libasound_module_",
    path_dir_loader: "alsa-lib",
    path_rel_manifest: "alsa-lib",
  };

  /// PipeWire's SPA plugins — the modular support pieces the server loads at
  /// runtime rather than linking, without which the client library can't even
  /// initialize.
  const SPA_SUPPORT: PluginFamily = PluginFamily {
    soname_prefix: "libspa-",
    path_dir_loader: "spa-0.2/support",
    path_rel_manifest: "spa-0.2",
  };

  /// Whether a captured soname belongs to this family — the shared
  /// prefix-plus-`.so` shape both families are recognised by.
  fn matches(&self, soname: &str) -> bool {
    soname.starts_with(self.soname_prefix) && soname.ends_with(".so")
  }
}

/// Runs the audio arrangement. The run context supplies the host, output, and
/// bind-prefix locations every step reads; the detected sound server is fixed at
/// the outset, since every later choice depends on it and it can't change mid-run;
/// and the record of what was emitted fills in as each step completes, to hand to
/// the resolver for the manifest. Holds the context by reference, so it neither
/// owns nor outlives the run.
pub struct Pipeline<'e> {
  env: &'e Env,
  server: AudioServer,
  outcome: AudioOutcome,
}

impl<'e> Pipeline<'e> {
  /// Prepares the arrangement. The one decision that shapes everything — which
  /// sound server owns the host session — is settled here at construction rather
  /// than rediscovered per step, so one answer governs the redirect template,
  /// whether a redirect is written, and which server name reaches the manifest.
  /// Detection inspects the live host session. The record of emitted artefacts
  /// starts empty, carrying only the detected server until the steps run.
  pub fn new(env: &'e Env) -> Self {
    let server = AudioServer::detect();
    Self {
      env,
      server,
      outcome: AudioOutcome {
        path_file_alsa_config: None,
        path_dir_alsa_plugin: None,
        path_dir_spa_plugin: None,
        path_dir_alsa_data: None,
        path_dir_pipewire_data: None,
        path_dir_alsa_topology: None,
        audio_server: server,
      },
    }
  }

  /// Runs the whole arrangement and reports what it produced. Given the completed
  /// capture's pooled record — the per-architecture results and the names of every
  /// taken library — because the arrangement touches only those: a plugin is moved
  /// only if it was captured, and the data and redirect work is driven by the
  /// already-known server. Each step's emitted location is recorded as it
  /// succeeds, and the whole is returned for the resolver to write into the
  /// manifest. A step failure aborts the run with context; partial progress on
  /// disk is harmless because every step is safe to repeat.
  pub fn run(mut self, captured: &CapturePool) -> Result<AudioOutcome> {
    self.outcome.path_dir_alsa_plugin = self
      .relocate_plugins(captured, &PluginFamily::ALSA_BRIDGE)
      .context("relocating ALSA bridge plugins")?;
    self.outcome.path_dir_spa_plugin = self
      .relocate_plugins(captured, &PluginFamily::SPA_SUPPORT)
      .context("relocating SPA support plugins")?;
    self.outcome.path_file_alsa_config = self.write_conf().context("writing alsa.conf.d redirect")?;
    self.outcome.path_dir_alsa_data = self
      .mirror_data("usr/share/alsa", "share/alsa")
      .context("mirroring /usr/share/alsa")?;
    self.outcome.path_dir_pipewire_data = self
      .mirror_data("usr/share/pipewire", "share/pipewire")
      .context("mirroring /usr/share/pipewire")?;
    self.outcome.path_dir_alsa_topology = self.mirror_topology().context("mirroring SOF firmware topology")?;
    Ok(self.outcome)
  }

  /// Capture leaves every taken library side by side in one flat directory per
  /// architecture, but a plugin loader doesn't look there — it searches a specific
  /// subdirectory it owns. This moves one family's plugins out of the flat
  /// directory into where their loader will find them, so a captured plugin is
  /// reachable, not just present. The caller names the family, and the family's own
  /// facts — membership test, loader subdirectory, manifest name — drive the move,
  /// so the same logic handles both the ALSA bridges and the SPA support plugins.
  ///
  /// A plugin sought but never resolved on a given architecture — common on a
  /// mixed-architecture host where the secondary architecture's plugins aren't
  /// installed — is skipped silently, matching the walk's tolerance for absent
  /// entry points. The location reported for the manifest differs from where the
  /// plugins land, since for one family the consumer must bind a parent of the
  /// loader's directory, not the directory itself. It's reported only when at least
  /// one plugin was moved, so an empty family leaves nothing to bind.
  fn relocate_plugins(&self, captured: &CapturePool, family: &PluginFamily) -> Result<Option<String>> {
    let mut count_relocated: usize = 0;
    for arch in &captured.archs {
      let path_dir_lib_arch = self.env.path_dir_out.join(&arch.path_dir_lib);
      for soname in &captured.sonames {
        if !family.matches(soname) {
          continue;
        }
        let path_link_src = path_dir_lib_arch.join(soname);
        if path_link_src.symlink_metadata().is_err() {
          // The plugin was a seed but didn't resolve on this arch (e.g. a
          // multilib host where 32-bit plugins aren't installed). Skip silently
          // — this matches the walker's tolerance for missing seeds.
          continue;
        }
        let path_dir_dest = path_dir_lib_arch.join(family.path_dir_loader);
        fs::create_dir_all(&path_dir_dest).with_context(|| format!("creating {}", path_dir_dest.display()))?;
        let path_link_dst = path_dir_dest.join(soname);
        // Idempotent: remove any pre-existing destination from a previous run.
        let _ = fs::remove_file(&path_link_dst);
        fs::rename(&path_link_src, &path_link_dst)
          .with_context(|| format!("relocating {} → {}", path_link_src.display(), path_link_dst.display()))?;
        count_relocated += 1;
      }
    }
    Ok((count_relocated > 0).then(|| family.path_rel_manifest.to_string()))
  }

  /// Writes the config drop-in that makes an unaware ALSA client open the host's
  /// sound server instead of raw hardware. The body and filename follow from which
  /// server owns the host session, settled when the arrangement began. A host with
  /// no modern sound server needs no steering — plain ALSA already works — so
  /// nothing is written and the absence is reported, leaving no stray directory.
  /// The location reported is what the manifest records for the consumer to bind.
  fn write_conf(&self) -> Result<Option<String>> {
    let (str_filename, str_content) = match self.server {
      AudioServer::Pipewire => ("99-pipewire-default.conf", TEMPLATE_CONF_PIPEWIRE),
      AudioServer::Pulseaudio => ("50-pulseaudio.conf", TEMPLATE_CONF_PULSEAUDIO),
      AudioServer::AlsaOnly => return Ok(None),
    };
    let path_dir_confd_rel = "etc/alsa/conf.d";
    let path_dir_confd = self.env.path_dir_out.join(path_dir_confd_rel);
    fs::create_dir_all(&path_dir_confd).with_context(|| format!("creating {}", path_dir_confd.display()))?;
    let path_file_conf = path_dir_confd.join(str_filename);
    fs::write(&path_file_conf, str_content).with_context(|| format!("writing {}", path_file_conf.display()))?;
    Ok(Some(format!("{}/{}", path_dir_confd_rel, str_filename)))
  }

  /// Makes one of the host's audio data trees reachable inside the sandbox without
  /// copying it. The captured libraries read device profiles and server config at
  /// runtime, and those files live only on the host; this reproduces the tree's
  /// shape under the output as links pointing back at the originals through the
  /// host-bind location, so the data stays current and unduplicated. When the host
  /// has no such tree, nothing is made reachable and the absence is reported. The
  /// location reported is what the manifest records for the consumer.
  fn mirror_data(&self, src_rel: &str, dst_rel: &str) -> Result<Option<String>> {
    let path_dir_src = self.env.path_dir_host.join(src_rel);
    if !path_dir_src.is_dir() {
      return Ok(None);
    }
    let path_dir_dst = self.env.path_dir_out.join(dst_rel);
    let target_prefix = self.env.target_in_sandbox(Path::new(src_rel));
    TreeMirror::mirror(&path_dir_src, &path_dir_dst, &target_prefix)?;
    Ok(Some(dst_rel.to_string()))
  }

  /// Makes the host's audio firmware topology reachable inside the sandbox, for the
  /// machines that need it. Systems with an Intel audio DSP load a topology
  /// description at runtime that must match the host's; like the other data trees
  /// it's reproduced as links pointing back at the host through the host-bind
  /// location, not copied. The host keeps this in either of two places depending on
  /// whether its system directories are merged, so both are tried and the first
  /// that exists is used. Most machines have no such DSP, so finding neither is the
  /// ordinary case and is reported as nothing to mirror, not a fault.
  fn mirror_topology(&self) -> Result<Option<String>> {
    let candidates = ["usr/lib/firmware/intel/sof-tplg", "lib/firmware/intel/sof-tplg"];
    for candidate in candidates {
      let path_dir_src = self.env.path_dir_host.join(candidate);
      if !path_dir_src.is_dir() {
        continue;
      }
      let path_dir_dst = self.env.path_dir_out.join("lib/firmware/intel/sof-tplg");
      let target_prefix = self.env.target_in_sandbox(Path::new(candidate));
      TreeMirror::mirror(&path_dir_src, &path_dir_dst, &target_prefix)?;
      return Ok(Some("lib/firmware/intel/sof-tplg".to_string()));
    }
    Ok(None)
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::env::Env;
  use crate::manifest::AudioServer;
  use crate::outcome::AudioOutcome;
  use tempfile::TempDir;

  /// Build a Pipeline over `env` with a chosen server, bypassing host detection
  /// so `write_conf`/`mirror_data` can be exercised deterministically.
  fn pipeline_for(env: &Env, server: AudioServer) -> Pipeline<'_> {
    Pipeline {
      env,
      server,
      outcome: AudioOutcome {
        path_file_alsa_config: None,
        path_dir_alsa_plugin: None,
        path_dir_spa_plugin: None,
        path_dir_alsa_data: None,
        path_dir_pipewire_data: None,
        path_dir_alsa_topology: None,
        audio_server: server,
      },
    }
  }

  #[test]
  fn write_conf_pipewire_emits_99_pipewire_default() {
    let tmp = TempDir::new().expect("tempdir");
    let env = Env::from_paths(tmp.path(), tmp.path(), "/run/host", tmp.path()).unwrap();
    let outcome = pipeline_for(&env, AudioServer::Pipewire)
      .write_conf()
      .expect("write_conf Pipewire");
    assert_eq!(outcome.as_deref(), Some("etc/alsa/conf.d/99-pipewire-default.conf"));
    let str_content = fs::read_to_string(tmp.path().join("etc/alsa/conf.d/99-pipewire-default.conf")).expect("read");
    assert!(str_content.contains("type pipewire"), "PipeWire template must contain 'type pipewire'");
  }

  #[test]
  fn write_conf_pulseaudio_emits_50_pulseaudio() {
    let tmp = TempDir::new().expect("tempdir");
    let env = Env::from_paths(tmp.path(), tmp.path(), "/run/host", tmp.path()).unwrap();
    let outcome = pipeline_for(&env, AudioServer::Pulseaudio)
      .write_conf()
      .expect("write_conf Pulseaudio");
    assert_eq!(outcome.as_deref(), Some("etc/alsa/conf.d/50-pulseaudio.conf"));
    let str_content = fs::read_to_string(tmp.path().join("etc/alsa/conf.d/50-pulseaudio.conf")).expect("read");
    assert!(str_content.contains("type pulse"), "PulseAudio template must contain 'type pulse'");
  }

  #[test]
  fn write_conf_alsa_only_writes_nothing() {
    let tmp = TempDir::new().expect("tempdir");
    let env = Env::from_paths(tmp.path(), tmp.path(), "/run/host", tmp.path()).unwrap();
    let outcome = pipeline_for(&env, AudioServer::AlsaOnly)
      .write_conf()
      .expect("write_conf AlsaOnly");
    assert_eq!(outcome, None);
    assert!(!tmp.path().join("etc/alsa/conf.d").exists(), "alsa-only must not create conf.d");
  }

  #[test]
  fn mirror_data_creates_symlink_tree_pointing_at_host_prefix() {
    let tmp_host = TempDir::new().expect("host tempdir");
    let tmp_out = TempDir::new().expect("out tempdir");
    let path_dir_ucm = tmp_host.path().join("usr/share/alsa/ucm2/example");
    fs::create_dir_all(&path_dir_ucm).unwrap();
    fs::write(path_dir_ucm.join("HiFi.conf"), b"# stub").unwrap();
    let env = Env::from_paths(tmp_host.path(), tmp_host.path(), "/run/host", tmp_out.path()).unwrap();
    let outcome = pipeline_for(&env, AudioServer::AlsaOnly)
      .mirror_data("usr/share/alsa", "share/alsa")
      .expect("mirror_data");
    assert_eq!(outcome.as_deref(), Some("share/alsa"));
    let target = fs::read_link(tmp_out.path().join("share/alsa/ucm2/example/HiFi.conf")).expect("read_link");
    assert_eq!(
      target.to_string_lossy(),
      "/run/host/usr/share/alsa/ucm2/example/HiFi.conf",
      "symlink must encode host_prefix + relative path"
    );
  }

  #[test]
  fn mirror_data_returns_none_when_host_dir_absent() {
    let tmp_host = TempDir::new().expect("host tempdir");
    let tmp_out = TempDir::new().expect("out tempdir");
    let env = Env::from_paths(tmp_host.path(), tmp_host.path(), "/run/host", tmp_out.path()).unwrap();
    let outcome = pipeline_for(&env, AudioServer::AlsaOnly)
      .mirror_data("usr/share/alsa", "share/alsa")
      .expect("mirror_data absent");
    assert_eq!(outcome, None);
  }
}
