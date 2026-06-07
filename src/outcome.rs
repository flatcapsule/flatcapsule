//! The structured records the capture's stages hand to each other.
//!
//! A stage tells the next exactly what it found, as a named record rather than a
//! loose tuple, so the step that writes the manifest can fold it in without
//! re-deriving it. The records carry no behaviour.

/// The matched loader override one architecture's pass settled on: the host's
/// real program loader and the rootfs path it must stand in front of. The pair
/// exists exactly when the host C library was taken — a host C library started by
/// the bundled loader, or the reverse, crashes before the entry point — so the
/// two paths are inseparable by construction, and an absent pair means the bundled
/// loader is the right one to keep.
pub struct LdLinuxPair {
  /// The host loader's real file on the outer filesystem, with every link
  /// followed — a bare host path, because the consumer must read it while setting
  /// up its binds, before any sandbox view exists.
  pub path_file_host: String,
  /// The loader destination inside the rootfs, resolved within the root's own
  /// symlinks down to the real file the override must cover.
  pub path_file_rootfs: String,
}
