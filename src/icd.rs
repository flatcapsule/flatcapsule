//! Rewrites the host's Vulkan ICD manifests so the sandbox loads the captured
//! drivers.
//!
//! A Vulkan ICD manifest tells the loader where the host's GPU driver lives by an
//! absolute host path. That path is correct on the host but meaningless in the
//! sandbox: the file isn't there, and reaching back to the host would defeat the
//! per-library choice the capture already made. So once every architecture is
//! captured and the full set of taken libraries is known, the host's driver
//! manifests are reissued into the output with the absolute path stripped to the
//! library's bare name; the sandbox's own library search then resolves it to the
//! captured copy.
//!
//! Only manifests whose driver was actually taken are reissued — a manifest
//! pointing at a library kept from the bundled root is left alone, since the
//! bundled root already advertises it correctly. That's why this can't run until
//! every architecture is captured: which manifests to rewrite is decided against
//! the full set of taken libraries.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use serde_json::Value;

use crate::env::Env;
use crate::manifest::{Bind, BindKind};
use crate::outcome::CapturePool;

/// Reissues the host's Vulkan driver manifests. Binds the one piece of context
/// this needs — where the host root is and where output is assembled — so the
/// reissue is one call once the captured-library set is known. The resolver
/// builds one after every architecture is captured; nothing else uses it.
pub(crate) struct IcdRewriter<'e> {
  /// The run's shared, read-only context, borrowed because this step neither
  /// outlives the run nor changes it — it only reads where the host root and the
  /// output tree are.
  env: &'e Env,
}

impl<'e> IcdRewriter<'e> {
  /// Prepares the reissuer against the run context. The captured-library set
  /// isn't passed here: it isn't complete at construction time, and is handed over
  /// only when the work runs, after every architecture has contributed.
  pub(crate) fn new(env: &'e Env) -> Self {
    Self { env }
  }

  /// Reissues every host driver manifest that points at a captured library, and
  /// states the mount that puts the reissued directory over the sandbox's own.
  ///
  /// The set of taken libraries (across every architecture) is the only input: a
  /// manifest is reissued exactly when its driver library is in that set. Each
  /// reissued manifest is the host's own, with the driver's absolute path
  /// collapsed to a bare name so the sandbox's library search resolves it to the
  /// captured copy.
  ///
  /// Emitting nothing is meaningful, not a failure: no host driver pointed at a
  /// captured library, so no mount is stated and the bundled root's own
  /// manifests stay in place.
  ///
  /// Runs in two phases — decide, then commit. Every manifest worth reissuing is
  /// gathered first, and only if that found anything is the output directory
  /// created and each reissued form written. This leaves no empty directory behind
  /// for a run that touches nothing, without the writing step tracking whether it
  /// acted first.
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
  /// order — the system location's manifests before the local-override
  /// location's. That order matters: both are later written into one output
  /// directory keyed by filename, so when the same name appears in both, the
  /// local-override copy, written second, wins. Manifests naming no driver
  /// library, or whose library was kept from the bundled root, are skipped here,
  /// so the committing phase needs no judgment of its own.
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

  /// The two host locations where Vulkan driver manifests conventionally live —
  /// the system location first, the local-override location second. Both are
  /// reissued into one output directory keyed by filename, so when a name appears
  /// in both, the local-override copy (reissued second) overwrites it: the
  /// override wins by being the last write. Both are expressed against the host
  /// root, so the same step works whether the host is the real filesystem or a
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
  /// A reissued manifest is produced only when the manifest names a driver library
  /// and that library is among the ones taken; then the driver's location is
  /// collapsed from an absolute host path to the bare name, leaving the rest of
  /// the manifest as the host wrote it. Nothing is produced when the manifest
  /// names no driver library, or names one kept from the bundled root rather than
  /// taken from the host — in either case the host's advertisement is irrelevant
  /// to the sandbox. A malformed driver location that can't even be reduced to a
  /// name is an error, since a manifest that names a captured driver but can't be
  /// honoured shouldn't pass silently.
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
