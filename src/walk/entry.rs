//! The record the dependency walk emits for each library it finds. It provides
//! enough for the later comparison to act on without re-discovering anything.
//! It provides the walk's single output type and classification's single
//! input.

use std::path::PathBuf;

/// One host library the walk reached, reduced to the two facts every later step
/// needs: the name the loader would have matched it under along with the real
/// host file that name resolved to. The walk emits these in dependency order.
/// The comparison then weighs each host file against the bundled rootfs and
/// decides whether to adopt it. The record notes what the walk found. It leaves
/// what to do with that finding to the judging step. That step owns the version
/// info, the sandbox-relative path and the host-vs-bundled verdict.
#[derive(Debug, Clone)]
pub struct Entry {
  /// The library's name as the runtime loader refers to it, and the same name
  /// another object's dependency references use. Classification uses it twice.
  /// It finds the same library in the bundled rootfs for comparison. It also
  /// recognises the members of the C library family that classification adopts
  /// or keeps together. When classification takes the host copy, this also
  /// becomes the symlink's file name in the sandbox. The in-sandbox loader then
  /// finds it under the expected name.
  pub soname: String,
  /// Where the library lives on the host, after following every symlink to the
  /// file. The comparison reads this file to weigh host against bundled. The
  /// eventual symlink points back to this file. It stores a bare host path on
  /// purpose. The sandbox-side prefix belongs to the consumer and gets applied
  /// when the sandbox target gets composed, so storing it here would bake in a
  /// decision this step shouldn't make.
  pub path_host: PathBuf,
}
