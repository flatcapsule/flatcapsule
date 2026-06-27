//! Places the captured audio plugins where the libraries that load them will
//! look.
//!
//! Most captured libraries are found by the dynamic loader, which searches a path
//! and matches a name, so a link in the architecture's captured-library directory
//! is enough. Two families are not: they are opened from a subdirectory compiled
//! into the library that loads them, and a plugin outside it is never opened and
//! never complained about. This moves each family into the subdirectory its
//! loader owns, and states every sandbox directory that subdirectory must appear
//! at — because the location is a build-time choice distributions disagree on,
//! and a single environment override could not serve a 64- and a 32-bit process
//! at once.
//!
//! It runs after every architecture is captured, since a plugin is moved only if
//! it was taken.

use std::fs;

use anyhow::{Context, Result};

use crate::env::Env;
use crate::outcome::{AudioOutcome, CapturePool};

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
/// bind-prefix locations every step reads, and the record of what was placed
/// fills in as each step completes, to hand to the resolver for the manifest.
/// Holds the context by reference, so it neither owns nor outlives the run.
pub struct Pipeline<'e> {
  env: &'e Env,
  outcome: AudioOutcome,
}

impl<'e> Pipeline<'e> {
  /// Prepares the arrangement against the run context. The record of placed
  /// plugins starts empty; nothing is read or written until the steps run.
  pub fn new(env: &'e Env) -> Self {
    Self {
      env,
      outcome: AudioOutcome {
        path_dir_alsa_plugin: None,
        path_dir_spa_plugin: None,
      },
    }
  }

  /// Runs the whole arrangement and reports what it produced. Given the completed
  /// capture's pooled record — the per-architecture results and the names of every
  /// taken library — because the arrangement touches only those: a plugin is moved
  /// only if it was captured. Each step's emitted location is recorded as it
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
}
