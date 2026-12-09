//! Rewrites the host's Vulkan ICD manifests so the sandbox loads the captured
//! drivers.
//!
//! A Vulkan ICD manifest tells the loader where the host's GPU driver lives by an
//! absolute host path. That path stays correct on the host yet meaningless in the
//! sandbox. The file sits absent, and reaching back to the host would defeat the
//! per-library choice the capture already made. Once every architecture reaches
//! capture and the full set of taken libraries becomes known, the reissue step
//! writes the host's driver manifests into the output with the absolute path
//! stripped to the library's bare name. The sandbox's own library search then
//! resolves that name to the captured copy.
//!
//! The reissue covers the manifests whose driver it actually took. A manifest
//! pointing at a library kept from the bundled root stays untouched, since the
//! bundled root already advertises it. This step cannot run until every
//! architecture reaches capture, because the decision on which manifests to
//! rewrite depends on the full set of taken libraries.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use serde_json::Value;

use crate::env::Env;
use crate::manifest::{Bind, BindKind};
use crate::outcome::CapturePool;

/// Reissues the host's Vulkan driver manifests. It carries the one piece of
/// context this step needs, the host-root location and the output assembly
/// location, so the reissue becomes one call once the captured-library set
/// becomes known. The resolver builds one after every architecture reaches
/// capture, and nothing else uses it.
pub(crate) struct IcdRewriter<'e> {
  /// The run's shared, immutable context, borrowed because this step neither
  /// outlives the run nor changes it, reading where the host root and the
  /// output tree live.
  env: &'e Env,
}

impl<'e> IcdRewriter<'e> {
  /// Prepares the reissuer against the run context. Construction takes no
  /// captured-library set, since that set stays incomplete at construction time.
  /// It arrives once the work runs, after every architecture contributes.
  pub(crate) fn new(env: &'e Env) -> Self {
    Self { env }
  }

  /// Reissues every host driver manifest that points at a captured library, and
  /// states the mount that puts the reissued directory over the sandbox's own.
  ///
  /// The taken-library set across every architecture provides the sole input. A
  /// manifest earns a reissue when its driver library belongs to that set. Each
  /// reissued manifest starts as the host's own, with the driver's absolute path
  /// collapsed to a bare name so the sandbox's library search resolves it to the
  /// captured copy.
  ///
  /// Emitting nothing gives a real answer. No host driver pointed at a captured
  /// library, so the step states no mount and the bundled root's own manifests
  /// stay in place.
  ///
  /// Runs in two phases: decide, then commit. It gathers every manifest worth
  /// reissuing first. If that found anything, it then creates the output directory
  /// and writes each reissued form. This leaves no empty directory behind for a
  /// run that touches nothing, without the writing step tracking whether it acted
  /// first.
  pub(crate) fn run(&self, captured: &CapturePool) -> Result<Option<Bind>> {
    let rewrites = self.rewrites_collect(captured)?;
    if rewrites.is_empty() {
      return Ok(None);
    }
    let path_dir_icds_out = self.env.path_dir_out.join("etc/vulkan/icd.d");
    fs::create_dir_all(&path_dir_icds_out)
      .with_context(|| format!("create_dir_all {}", path_dir_icds_out.display()))?;
    for (name_file, rewritten) in &rewrites {
      let path_file_icd_out = path_dir_icds_out.join(name_file);
      let bytes_out = serde_json::to_vec_pretty(rewritten)
        .with_context(|| format!("serializing rewritten {}", path_file_icd_out.display()))?;
      fs::write(&path_file_icd_out, &bytes_out).with_context(|| format!("writing {}", path_file_icd_out.display()))?;
    }
    Ok(Some(Bind {
      kind: BindKind::Gpu,
      path_rel_src: "etc/vulkan/icd.d".to_string(),
      paths_dst: vec!["/etc/vulkan/icd.d".to_string()],
    }))
  }

  /// Gathers every (filename, reissued manifest) pair to commit, in host scan
  /// order, with the system location's manifests before the local-override
  /// location's. Both files go into one output directory keyed by filename, so
  /// when the same name appears in both, the local-override copy, written second,
  /// wins. It skips any manifest that names no driver library or whose library
  /// came from the bundled root, so the committing phase needs no judgment of its
  /// own.
  fn rewrites_collect(&self, captured: &CapturePool) -> Result<Vec<(OsString, Value)>> {
    let mut rewrites: Vec<(OsString, Value)> = Vec::new();
    for path_dir_icds_host in &self.host_icd_dirs() {
      if !path_dir_icds_host.exists() {
        continue;
      }
      let entries =
        fs::read_dir(path_dir_icds_host).with_context(|| format!("read_dir {}", path_dir_icds_host.display()))?;
      for entry in entries {
        let path_file_icd_host = entry?.path();
        if path_file_icd_host.extension().is_none_or(|e| e != "json") {
          continue;
        }
        let Some(rewritten) = self.rewrite_one(&path_file_icd_host, captured)? else {
          continue;
        };
        let name_file = path_file_icd_host
          .file_name()
          .ok_or_else(|| anyhow!("ICD path has no filename"))?;
        rewrites.push((name_file.to_owned(), rewritten));
      }
    }
    Ok(rewrites)
  }

  /// The host locations where Vulkan driver manifests conventionally live, the
  /// system location first and the local-override location second. The reissue
  /// writes both into one output directory keyed by filename, so when a name
  /// appears in both, the local-override copy (reissued second) overwrites it:
  /// the override wins as the last write. Both paths derive from the host root,
  /// so the same step works whether the host holds the real filesystem or a
  /// mounted image.
  fn host_icd_dirs(&self) -> [PathBuf; 2] {
    [
      self.env.path_dir_host.join("usr/share/vulkan/icd.d"),
      self.env.path_dir_host.join("etc/vulkan/icd.d"),
    ]
  }

  /// Considers one host driver manifest and produces its reissued form when
  /// warranted.
  ///
  /// It produces a reissued manifest when the manifest names a driver library that
  /// belongs to the taken set. Then the driver's location collapses from an
  /// absolute host path to the bare name, and the rest of the manifest stays as
  /// the host wrote it. It produces nothing when the manifest names no driver
  /// library or names one kept from the bundled root rather than taken from the
  /// host. The sandbox has no use for the host's advertisement in either case. A
  /// malformed driver location that can't even reduce to a name counts as an
  /// error, since a manifest that names a captured driver but can't honour it
  /// shouldn't pass without complaint.
  fn rewrite_one(&self, path_file_icd_host: &Path, captured: &CapturePool) -> Result<Option<Value>> {
    let bytes_json = fs::read(path_file_icd_host).with_context(|| format!("read {}", path_file_icd_host.display()))?;
    let mut json: Value =
      serde_json::from_slice(&bytes_json).with_context(|| format!("parse JSON {}", path_file_icd_host.display()))?;

    let Some(library_path) = json
      .get("ICD")
      .and_then(|icd| icd.get("library_path"))
      .and_then(|v| v.as_str())
    else {
      return Ok(None);
    };

    let basename = Path::new(library_path)
      .file_name()
      .ok_or_else(|| anyhow!("{} library_path '{}' has no filename", path_file_icd_host.display(), library_path))?
      .to_string_lossy()
      .into_owned();

    if !captured.contains(&basename) {
      return Ok(None);
    }

    json["ICD"]["library_path"] = Value::String(basename);
    Ok(Some(json))
  }
}
