//! Detects which sound server owns the host session.
//!
//! On Linux desktop, audio reaches one of a few sound servers — the modern one,
//! the legacy one it replaced, or, when neither runs, the bare kernel interface.
//! Which owns the session isn't static: it depends on what daemon is listening
//! right now. Reporting on the host's audio side hinges on the answer, since each
//! server wants a different client stack. What lives here is naming the three
//! cases and finding which one is true, by looking for a sound server accepting
//! connections in the session's runtime area.

use std::env;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

/// Which of the three audio worlds the host runs. A closed set because these
/// three cases are exhaustive: the modern server, the legacy server it replaced,
/// and the bare kernel interface when neither is present.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioServer {
  /// The modern sound server is live, so its client stack is the one that
  /// reaches the session's audio.
  Pipewire,
  /// The legacy sound server is live and the modern one isn't. Chosen only after
  /// the modern server is ruled out, since the two can coexist and the modern one
  /// is preferred.
  Pulseaudio,
  /// Neither sound server is reachable, so audio goes to the kernel directly —
  /// there is no daemon to bridge to.
  AlsaOnly,
}

impl AudioServer {
  /// The stable, human-readable name of the sound server. The diagnostic report
  /// shows this text and takes it from here, so every place naming a server
  /// spells it the same way.
  pub fn label(&self) -> &'static str {
    match self {
      Self::Pipewire => "pipewire",
      Self::Pulseaudio => "pulseaudio",
      Self::AlsaOnly => "alsa-only",
    }
  }

  /// Detects which sound server the current session talks to. The session
  /// advertises where its per-user sockets live; when that's missing, the
  /// conventional per-user location from the caller's UID stands in, so detection
  /// still has somewhere to look on a bare login. Never fails — every host is one
  /// of the three cases, worst case the fallback to the kernel. The inspection
  /// report asks it to tell the user.
  pub fn detect() -> AudioServer {
    let path_dir_runtime = env::var_os("XDG_RUNTIME_DIR")
      .map(PathBuf::from)
      .unwrap_or_else(|| PathBuf::from(format!("/run/user/{}", Self::getuid())));
    Self::detect_in(&path_dir_runtime)
  }

  /// Decides which sound server is live within one runtime directory, without
  /// consulting the session environment. The two real servers can coexist, so the
  /// modern one is checked first and chosen whenever it answers; only when it's
  /// silent is the legacy one considered, and only when both are silent does
  /// detection conclude there's no daemon and audio must reach the kernel
  /// directly. Taking the directory as an argument makes the preference order
  /// testable against a constructed environment rather than the machine's session.
  pub fn detect_in(path_dir_runtime: &Path) -> AudioServer {
    if Self::socket_live(&path_dir_runtime.join("pipewire-0")) {
      return AudioServer::Pipewire;
    }
    if Self::socket_live(&path_dir_runtime.join("pulse").join("native")) {
      return AudioServer::Pulseaudio;
    }
    AudioServer::AlsaOnly
  }

  /// Whether something is actually listening at a socket path, not just a leftover
  /// file. A crashed daemon often leaves its socket file behind, and its existence
  /// alone would falsely announce a live server; the only trustworthy signal is
  /// whether a connection succeeds — a stale file refuses, a listening daemon
  /// answers.
  fn socket_live(path: &Path) -> bool {
    UnixStream::connect(path).is_ok()
  }

  /// The caller's own UID, needed to name the conventional per-user runtime
  /// location when the session advertised none. Reads only this process's identity
  /// and can't fail.
  fn getuid() -> u32 {
    unsafe extern "C" {
      fn getuid() -> u32;
    }
    // SAFETY: getuid() reads only this process's UID and cannot fail.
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

  // Tests do not mutate `XDG_RUNTIME_DIR` — cargo runs tests on a thread pool
  // and env-var mutation would race. They target `detect_in`, which takes a
  // path, so each test gets its own tempdir. Detection probes via
  // `UnixStream::connect`, so fixtures bind a real `UnixListener` held alive
  // (via `_listener`) until the test completes.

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
    // A stale leftover from a crashed daemon: the file exists at the socket
    // path but no listener is bound. The connect probe must see through this
    // and fall back to AlsaOnly rather than misidentify.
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
