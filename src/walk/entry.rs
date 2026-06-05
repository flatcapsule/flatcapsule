//! The record the dependency walk emits for each library it finds: enough for
//! the later comparison to act on without re-discovering anything. It is the
//! walk's only output type and classification's only input.

use std::path::PathBuf;

/// One host library the walk reached, reduced to the two facts every later step
/// needs: the name the loader would have matched it under, and the real host
/// file that name resolved to. The walk emits these in dependency order; the
/// comparison then weighs each host file against the bundled rootfs to decide
/// whether to adopt it.
///
/// It records what was found, not what to do with it: no version info, no
/// sandbox-relative path, no host-vs-bundled verdict — those belong to the step
/// that judges each library, not the one that enumerates them.
#[derive(Debug, Clone)]
pub struct Entry {
  /// The library's name as the dynamic loader refers to it — the same name
  /// carried in another object's dependency references. Used twice by
  /// classification: to find the same library in the bundled rootfs for
  /// comparison, and to recognise the members of the C library family that are
  /// adopted or kept together. When the host copy is taken, this is also the
  /// symlink's file name in the sandbox, so the in-sandbox loader finds it under
  /// the expected name.
  pub soname: String,
  /// Where the library really lives on the host, after every symlink is followed
  /// to the file. The file the comparison reads to weigh host against bundled,
  /// and the file the eventual symlink points back to. Stored as a bare host
  /// path on purpose: the sandbox-side prefix is the consumer's choice, applied
  /// only when the sandbox target is composed, so storing it here would bake in
  /// a decision this step shouldn't make.
  pub path_host: PathBuf,
}
