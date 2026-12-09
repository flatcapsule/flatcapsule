//! Detects which sound server owns the host session.
//!
//! On Linux desktop, audio reaches one of its sound servers, whether the modern
//! one, the legacy one it replaced, or the bare kernel interface when neither
//! runs. Which owns the session changes over time, since it depends on the daemon
//! listening right now. That answer shapes audio-user-space capture, because each
//! server wants its own client stack, plugins, and redirect. The enum itself
//! carries a manifest schema type. This file finds which case holds, by looking
//! for a sound server that accepts connections in the session's runtime area. The
//! result feeds the start of audio capture (it governs the redirect template and
//! what reaches the manifest) and the inspection report after that.

use std::env;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

use crate::manifest::AudioServer;

impl AudioServer {
  /// Detects which sound server the current session talks to, the question every
  /// later audio decision depends on. The session advertises where its per-user
  /// sockets live. When that advertisement goes missing, the conventional per-user
  /// location from the caller's UID stands in, so detection still has a place to
  /// search on a bare login. This never fails: every host belongs to one of three
  /// cases, and the kernel fallback covers the worst case. The audio capture asks
  /// once at the outset so one answer governs the run. The inspection report also
  /// asks it to tell the user.
  pub fn detect() -> AudioServer {
    let path_dir_runtime = env::var_os("XDG_RUNTIME_DIR")
      .map(PathBuf::from)
      .unwrap_or_else(|| PathBuf::from(format!("/run/user/{}", Self::getuid())));
    Self::detect_in(&path_dir_runtime)
  }

  /// Decides which sound server runs live within one runtime directory, without
  /// consulting the session environment. The modern and legacy servers can
  /// coexist, so the modern one gets the first check and wins whenever it answers.
  /// Detection considers the legacy server when the modern one stays silent. When
  /// both stay silent, it concludes that no daemon runs, so audio must reach the
  /// kernel directly. Taking the directory as an argument makes the preference
  /// order testable against a constructed environment rather than the machine's
  /// session.
  pub fn detect_in(path_dir_runtime: &Path) -> AudioServer {
    if Self::socket_live(&path_dir_runtime.join("pipewire-0")) {
      return AudioServer::Pipewire;
    }
    if Self::socket_live(&path_dir_runtime.join("pulse").join("native")) {
      return AudioServer::Pulseaudio;
    }
    AudioServer::AlsaOnly
  }

  /// Whether something listens at a socket path, rather than a leftover file. A
  /// crashed daemon often leaves its socket file behind, and its mere existence
  /// would announce a live server by mistake. The sole trustworthy signal comes
  /// from whether a connection succeeds: a stale file refuses, while a listening
  /// daemon answers.
  fn socket_live(path: &Path) -> bool {
    UnixStream::connect(path).is_ok()
  }

  /// The caller's own UID, needed to name the conventional per-user runtime
  /// location when the session advertised none. It reads no identity beyond this
  /// process's own and cannot fail.
  fn getuid() -> u32 {
    unsafe extern "C" {
      fn getuid() -> u32;
    }
    // SAFETY: getuid() reads this process's UID and nothing else, and cannot fail.
    unsafe { getuid() }
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::fs;
  use std::fs::File;
  use std::os::unix::net::UnixListener;
  use tempfile::TempDir;

  // Tests avoid mutating `XDG_RUNTIME_DIR`, because cargo runs tests on a thread
  // pool and env-var mutation would race. The tests target `detect_in` instead.
  // That function takes a path, so each test gets its own tempdir. Detection probes via
  // `UnixStream::connect`, so fixtures bind a real `UnixListener` and keep it
  // alive through `_listener` until the test completes.

  #[test]
  fn detect_in_alsa_only_when_no_sockets() {
    let tmp = TempDir::new().expect("tempdir");
    assert_eq!(AudioServer::detect_in(tmp.path()), AudioServer::AlsaOnly);
  }

  #[test]
  fn detect_in_pulseaudio_when_only_pulse_socket_listening() {
    let tmp = TempDir::new().expect("tempdir");
    fs::create_dir_all(tmp.path().join("pulse")).unwrap();
    let _listener = UnixListener::bind(tmp.path().join("pulse/native")).expect("bind pulse");
    assert_eq!(AudioServer::detect_in(tmp.path()), AudioServer::Pulseaudio);
  }

  #[test]
  fn detect_in_pipewire_when_only_pipewire_socket_listening() {
    let tmp = TempDir::new().expect("tempdir");
    let _listener = UnixListener::bind(tmp.path().join("pipewire-0")).expect("bind pipewire");
    assert_eq!(AudioServer::detect_in(tmp.path()), AudioServer::Pipewire);
  }

  #[test]
  fn detect_in_pipewire_priority_when_both_sockets_listening() {
    let tmp = TempDir::new().expect("tempdir");
    fs::create_dir_all(tmp.path().join("pulse")).unwrap();
    let _listener_pulse = UnixListener::bind(tmp.path().join("pulse/native")).expect("bind pulse");
    let _listener_pipewire = UnixListener::bind(tmp.path().join("pipewire-0")).expect("bind pipewire");
    assert_eq!(
      AudioServer::detect_in(tmp.path()),
      AudioServer::Pipewire,
      "pipewire-0 must win when both sockets are listening"
    );
  }

  #[test]
  fn detect_in_alsa_only_when_pulse_socket_is_stale_file() {
    // A stale leftover from a crashed daemon: the file sits at the socket path
    // but no listener holds it open. The connect probe must see through this and
    // fall back to AlsaOnly rather than misidentify.
    let tmp = TempDir::new().expect("tempdir");
    fs::create_dir_all(tmp.path().join("pulse")).unwrap();
    File::create(tmp.path().join("pulse/native")).expect("create stale file");
    assert_eq!(
      AudioServer::detect_in(tmp.path()),
      AudioServer::AlsaOnly,
      "regular file at socket path must NOT be treated as a live server"
    );
  }
}
