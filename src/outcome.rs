//! The structured records the capture's stages hand to each other.
//!
//! Each stage tells the next exactly what it found, as named records rather than
//! loose tuples: what one architecture's classification produced, and the loader
//! override its pass settled on — so the step that writes the manifest can fold
//! each in without re-deriving it. The records carry no behaviour.

/// The result of comparing one architecture's libraries against the bundled
/// rootfs: which host libraries were taken in the rootfs's place, and the one
/// fact that governs everything downstream — whether the host's C library was
/// among them.
///
/// The command layer reads the C-library answer to know whether the host program
/// loader must travel as a matched pair with it, and folds the taken libraries
/// into the cross-architecture set that steers the Vulkan driver manifest
/// reissue. Holding both in one record keeps the decision and its consequence
/// together, so a step can't act on the libraries while overlooking the loader
/// obligation they imply.
pub struct CaptureOutcome {
  /// Every library taken from the host in this architecture's pass, under the
  /// loader-visible name its symlink was emitted with. Those names are the key
  /// the rest of the run uses — the set folded across architectures to decide
  /// which Vulkan driver manifests still point at the host.
  pub captured: Vec<String>,
  /// Whether the host's C library was the one taken. The pivot the whole glibc
  /// family turns on, and the trigger for overriding the program loader: when
  /// true the bundled loader can't be trusted, since a process it starts against
  /// a host C library would fail before reaching its entry point.
  pub libc_was_captured: bool,
}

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
