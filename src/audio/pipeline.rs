//! The audio arrangement step that follows capture. It places the captured
//! plugins where their loaders look and steers ALSA clients at the host's sound
//! server. It also exposes the host's audio data inside the sandbox.
//!
//! Capturing the client libraries covers half the work. An application holding
//! them still can't reach the host's sound server until the step places them
//! where their loaders search and tells them which server to talk to. After
//! every architecture undergoes capture, this moves the captured plugins into
//! the subdirectories their loaders search. It writes a default-device redirect
//! steering ALSA clients at whichever sound server the host runs. It then exposes
//! the host's audio data, covering device profiles, server config, and firmware
//! topology, inside the sandbox.
//!
//! One fact the application can't influence shapes all this: which sound server
//! owns the host session. That selects the redirect template and whether the step
//! writes any redirect. The result folds into the manifest. This step mirrors the
//! Vulkan ICD rewrite at the audio layer.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, anyhow};

use crate::arch::Arch;
use crate::env::Env;
use crate::internal::tree_mirror::TreeMirror;
use crate::manifest::{AudioServer, Bind, BindKind};
use crate::outcome::{AudioOutcome, CapturePool};

/// The redirect an ALSA client reads when PipeWire owns the host session.
/// Software opening the system's default playback or capture device assumes plain
/// ALSA hardware. This re-points those defaults at the captured PipeWire bridge so
/// unmodified applications reach the running server. The step uses this body when
/// it found a live PipeWire server.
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

/// The redirect an ALSA client reads when PulseAudio owns the host session.
/// It matches the purpose of the PipeWire form, steering the default playback and
/// capture devices at the captured server bridge, but keeps a hardware fallback
/// so a client still has somewhere to go if the server goes offline. The step
/// uses it when it found a live PulseAudio server and no PipeWire server.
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

/// One family of captured audio plugins. Its soname shape marks the members, and
/// its loader searches a subdirectory beneath each architecture's
/// captured-library directory. The manifest records the family name. The
/// constants below form the whole set. The upstream projects fix which sonames
/// belong to a family and where its loader looks, not any run.
struct PluginFamily {
  /// The leading run every member's soname shares. With the `.so` suffix it forms
  /// the family's whole membership test, distinct enough to tell members from
  /// ordinary captured libraries.
  soname_prefix: &'static str,
  /// The subdirectory, beneath each architecture's captured-library directory,
  /// this family's loader searches. The step moves captured plugins here so a
  /// loader can reach them, rather than finding them present.
  path_dir_loader: &'static str,
  /// The family's tree as the emitted bind mounts it. One family binds a parent
  /// of the loader directory, the other binds the directory itself, since the
  /// consumer must bind whatever the loader's search roots at.
  path_rel_bind: &'static str,
  /// The sandbox destinations where one architecture binds this family's tree,
  /// covering every directory a host build might search.
  dirs_aliases: fn(&Arch) -> &'static [&'static str],
}

impl PluginFamily {
  /// ALSA's bridge plugins, the adapters that let an ALSA client
  /// speak to a modern sound server. ALSA loads them from
  /// configuration at the moment a stream opens.
  const ALSA_BRIDGE: PluginFamily = PluginFamily {
    soname_prefix: "libasound_module_",
    path_dir_loader: "alsa-lib",
    path_rel_bind: "alsa-lib",
    dirs_aliases: |arch| arch.alsa_plugin_dirs_aliases,
  };

  /// PipeWire's SPA plugins, the modular support pieces the server loads at
  /// runtime rather than linking. Without them the client library can't even
  /// initialize.
  const SPA_SUPPORT: PluginFamily = PluginFamily {
    soname_prefix: "libspa-",
    path_dir_loader: "spa-0.2/support",
    path_rel_bind: "spa-0.2",
    dirs_aliases: |arch| arch.spa_plugin_dirs_aliases,
  };

  /// Reports whether a captured soname belongs to this family, which both
  /// families recognise by the shared prefix-plus-`.so` shape.
  fn matches(&self, soname: &str) -> bool {
    soname.starts_with(self.soname_prefix) && soname.ends_with(".so")
  }
}

/// Runs the audio arrangement. The run context supplies the host, output, and
/// bind-prefix locations every step reads. The detected sound server stays fixed
/// at the outset, since every later choice depends on it and it can't change
/// mid-run. The record of what the pass emitted fills in as each step completes,
/// then goes to the resolver for the manifest. It holds the context by reference,
/// so it neither owns nor outlives the run.
pub struct Pipeline<'e> {
  env: &'e Env,
  server: AudioServer,
  outcome: AudioOutcome,
}

impl<'e> Pipeline<'e> {
  /// Prepares the arrangement. The constructor settles one fact that shapes
  /// everything, namely which sound server owns the host session. It settles that
  /// fact here rather than rediscovering it per step. One answer then governs the
  /// redirect template, whether the pass writes a redirect, plus which server name
  /// reaches the manifest. Detection inspects the live host session. The record of
  /// emitted artefacts starts empty, carrying the detected server alone until the
  /// steps run.
  pub fn new(env: &'e Env) -> Self {
    let server = AudioServer::detect();
    Self {
      env,
      server,
      outcome: AudioOutcome {
        binds: Vec::new(),
        audio_server: server,
      },
    }
  }

  /// Runs the whole arrangement and reports what it produced. It takes the
  /// completed capture's pooled record, the per-architecture results plus the
  /// names of every taken library, because the arrangement touches no other
  /// input. A plugin moves when the capture took it, and no plugin moves
  /// otherwise. The data work and redirect work follow the already-known server.
  /// Each step states the mounts its artefacts require, and the pass returns the
  /// collected whole for the resolver to write into the manifest. A step failure
  /// aborts the run with context. Partial progress on disk causes no harm,
  /// because the pass can repeat every step.
  pub fn run(mut self, captured: &CapturePool) -> Result<AudioOutcome> {
    let mut binds: Vec<Bind> = Vec::new();
    binds.extend(
      self
        .relocate_plugins(captured, &PluginFamily::ALSA_BRIDGE)
        .context("relocating ALSA bridge plugins")?,
    );
    binds.extend(
      self
        .relocate_plugins(captured, &PluginFamily::SPA_SUPPORT)
        .context("relocating SPA support plugins")?,
    );
    binds.extend(self.write_conf().context("writing alsa.conf.d redirect")?);
    binds.extend(
      self
        .mirror_data("usr/share/alsa", "share/alsa", "/usr/share/alsa")
        .context("mirroring /usr/share/alsa")?,
    );
    binds.extend(
      self
        .mirror_data("usr/share/pipewire", "share/pipewire", "/usr/share/pipewire")
        .context("mirroring /usr/share/pipewire")?,
    );
    binds.extend(self.mirror_topology().context("mirroring SOF firmware topology")?);
    self.outcome.binds = binds;
    Ok(self.outcome)
  }

  /// Capture leaves every taken library side by side in one flat directory per
  /// architecture, but a plugin loader doesn't look there. It searches a specific
  /// subdirectory it owns. This moves one family's plugins to where their loader
  /// will find them. It emits one mount per architecture that had any and points
  /// that mount at the architecture's alias directories.
  ///
  /// The pass skips a plugin that it sought but never resolved on an
  /// architecture, and raises no error. That case proves common on a
  /// mixed-architecture host where the secondary architecture lacks those
  /// plugins, and matches the walk's tolerance for absent entry points.
  fn relocate_plugins(&self, captured: &CapturePool, family: &PluginFamily) -> Result<Vec<Bind>> {
    let mut binds: Vec<Bind> = Vec::new();
    for arch in &captured.archs {
      let path_dir_lib_arch = self.env.path_dir_out.join(&arch.path_dir_lib);
      let mut count_relocated: usize = 0;
      for soname in &captured.sonames {
        if !family.matches(soname) {
          continue;
        }
        let path_link_src = path_dir_lib_arch.join(soname);
        if path_link_src.symlink_metadata().is_err() {
          // The plugin started as a seed but didn't resolve on this arch (e.g. a
          // multilib host where 32-bit plugins stay absent). Skip without an
          // error, matching the walker's tolerance for missing seeds.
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
      if count_relocated == 0 {
        continue;
      }
      let arch_ref = Arch::by_tuple(&arch.tuple)
        .ok_or_else(|| anyhow!("captured entry names unknown architecture tuple '{}'", arch.tuple))?;
      binds.push(Bind {
        kind: BindKind::Audio,
        path_rel_src: format!("{}/{}", arch.path_dir_lib, family.path_rel_bind),
        paths_dst: (family.dirs_aliases)(arch_ref).iter().map(|s| s.to_string()).collect(),
      });
    }
    Ok(binds)
  }

  /// Writes the config drop-in that makes an unaware ALSA client open the host's
  /// sound server instead of raw hardware. The body and filename follow from which
  /// server owns the host session, settled when the arrangement began. A host with
  /// no modern sound server needs no steering, since plain ALSA already works, so
  /// the pass writes nothing and emits nothing, leaving no stray directory. The
  /// emitted mount places the file at the same path inside the sandbox, so any
  /// other drop-ins the rootfs carries beside it survive. A directory mount would
  /// mask them.
  fn write_conf(&self) -> Result<Option<Bind>> {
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
    Ok(Some(Bind {
      kind: BindKind::Audio,
      path_rel_src: format!("{}/{}", path_dir_confd_rel, str_filename),
      paths_dst: vec![format!("/{}/{}", path_dir_confd_rel, str_filename)],
    }))
  }

  /// Makes one of the host's audio data trees reachable inside the sandbox without
  /// copying it. The captured libraries read device profiles and server config at
  /// runtime, and those files live on the host alone. This reproduces the tree's
  /// shape under the output as links pointing back at the originals through the
  /// host-bind location, so the data stays current and unduplicated. When the host
  /// has no such tree, the pass makes nothing reachable and emits nothing. The
  /// emitted mount places the mirrored tree at `dst_abs`, the fixed sandbox path
  /// the captured libraries read the tree from.
  fn mirror_data(&self, src_rel: &str, dst_rel: &str, dst_abs: &str) -> Result<Option<Bind>> {
    let path_dir_src = self.env.path_dir_host.join(src_rel);
    if !path_dir_src.is_dir() {
      return Ok(None);
    }
    let path_dir_dst = self.env.path_dir_out.join(dst_rel);
    let target_prefix = self.env.target_in_sandbox(Path::new(src_rel));
    TreeMirror::mirror(&path_dir_src, &path_dir_dst, &target_prefix)?;
    Ok(Some(Bind {
      kind: BindKind::Audio,
      path_rel_src: dst_rel.to_string(),
      paths_dst: vec![dst_abs.to_string()],
    }))
  }

  /// Makes the host's audio firmware topology reachable inside the sandbox for the
  /// machines that need it. Systems with an Intel audio DSP load a topology
  /// description at runtime that must match the host's. Like other data trees
  /// this mirrors as links pointing back at the host through the host-bind
  /// location rather than copying it. The host keeps this in either of two places
  /// depending on whether its system directories merge. The pass tries both and
  /// uses the first that exists. The emitted mount occupies the merged-layout path
  /// either way so the sandbox's libraries can read it. Most machines have no such
  /// DSP. Finding neither proves the ordinary case and emits nothing rather than
  /// a fault.
  fn mirror_topology(&self) -> Result<Option<Bind>> {
    let candidates = ["usr/lib/firmware/intel/sof-tplg", "lib/firmware/intel/sof-tplg"];
    for candidate in candidates {
      let path_dir_src = self.env.path_dir_host.join(candidate);
      if !path_dir_src.is_dir() {
        continue;
      }
      let path_dir_dst = self.env.path_dir_out.join("lib/firmware/intel/sof-tplg");
      let target_prefix = self.env.target_in_sandbox(Path::new(candidate));
      TreeMirror::mirror(&path_dir_src, &path_dir_dst, &target_prefix)?;
      return Ok(Some(Bind {
        kind: BindKind::Audio,
        path_rel_src: "lib/firmware/intel/sof-tplg".to_string(),
        paths_dst: vec!["/usr/lib/firmware/intel/sof-tplg".to_string()],
      }));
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

  /// Builds a Pipeline over `env` with a chosen server, bypassing host detection
  /// so `write_conf` and `mirror_data` run deterministically.
  fn pipeline_for(env: &Env, server: AudioServer) -> Pipeline<'_> {
    Pipeline {
      env,
      server,
      outcome: AudioOutcome {
        binds: Vec::new(),
        audio_server: server,
      },
    }
  }

  #[test]
  fn write_conf_pipewire_emits_99_pipewire_default() {
    let tmp = TempDir::new().expect("tempdir");
    let env = Env::from_paths(tmp.path(), tmp.path(), "/run/host", tmp.path()).unwrap();
    let bind = pipeline_for(&env, AudioServer::Pipewire)
      .write_conf()
      .expect("write_conf Pipewire")
      .expect("PipeWire host must emit a redirect bind");
    assert_eq!(bind.kind, BindKind::Audio);
    assert_eq!(bind.path_rel_src, "etc/alsa/conf.d/99-pipewire-default.conf");
    assert_eq!(bind.paths_dst, vec!["/etc/alsa/conf.d/99-pipewire-default.conf".to_string()]);
    let str_content = fs::read_to_string(tmp.path().join("etc/alsa/conf.d/99-pipewire-default.conf")).expect("read");
    assert!(str_content.contains("type pipewire"), "PipeWire template must contain 'type pipewire'");
  }

  #[test]
  fn write_conf_pulseaudio_emits_50_pulseaudio() {
    let tmp = TempDir::new().expect("tempdir");
    let env = Env::from_paths(tmp.path(), tmp.path(), "/run/host", tmp.path()).unwrap();
    let bind = pipeline_for(&env, AudioServer::Pulseaudio)
      .write_conf()
      .expect("write_conf Pulseaudio")
      .expect("PulseAudio host must emit a redirect bind");
    assert_eq!(bind.path_rel_src, "etc/alsa/conf.d/50-pulseaudio.conf");
    assert_eq!(bind.paths_dst, vec!["/etc/alsa/conf.d/50-pulseaudio.conf".to_string()]);
    let str_content = fs::read_to_string(tmp.path().join("etc/alsa/conf.d/50-pulseaudio.conf")).expect("read");
    assert!(str_content.contains("type pulse"), "PulseAudio template must contain 'type pulse'");
  }

  #[test]
  fn write_conf_alsa_only_writes_nothing() {
    let tmp = TempDir::new().expect("tempdir");
    let env = Env::from_paths(tmp.path(), tmp.path(), "/run/host", tmp.path()).unwrap();
    let bind = pipeline_for(&env, AudioServer::AlsaOnly)
      .write_conf()
      .expect("write_conf AlsaOnly");
    assert!(bind.is_none(), "alsa-only must emit no redirect bind");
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
    let bind = pipeline_for(&env, AudioServer::AlsaOnly)
      .mirror_data("usr/share/alsa", "share/alsa", "/usr/share/alsa")
      .expect("mirror_data")
      .expect("present host tree must emit a bind");
    assert_eq!(bind.path_rel_src, "share/alsa");
    assert_eq!(bind.paths_dst, vec!["/usr/share/alsa".to_string()]);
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
    let bind = pipeline_for(&env, AudioServer::AlsaOnly)
      .mirror_data("usr/share/alsa", "share/alsa", "/usr/share/alsa")
      .expect("mirror_data absent");
    assert!(bind.is_none(), "absent host tree must emit no bind");
  }
}
