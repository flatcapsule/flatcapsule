---
tags:
  - appendix
  - bundle-formats
---

# Flatpak

**Flatpak** is a Linux application distribution and sandboxing system designed around two principles: applications and shared runtime libraries are packaged separately and distributed independently, and applications run inside a sandbox that restricts their access to the host filesystem and to the system unless explicitly permitted. The combination produces an ecosystem where many applications share a small set of base runtimes (deduplicating storage and download size) and the host is protected from the application's misbehaviour.

## The three layered components

Flatpak's storage and distribution model centers on three kinds of packaged units, each tracked independently and combined at runtime.

A **runtime** is a shared base system: a complete set of libraries and basic utilities that many applications can build against. Common runtimes include `org.freedesktop.Platform//24.08` (the basic Freedesktop runtime), `org.gnome.Platform//47` (GNOME applications), `org.kde.Platform//6.7` (KDE applications). A runtime contains glibc, GTK or Qt, Mesa, OpenSSL, basic command-line tools, and several hundred other shared libraries the applications that target the runtime can rely on.

An **application** is the application's own files: the executable, application-specific libraries the runtime doesn't provide, resources (icons, sounds, translations), and a manifest declaring which runtime the application targets and what permissions the application needs. The application package is small because it doesn't ship the runtime's libraries.

An **extension** is an optional add-on for specific scenarios: proprietary GPU drivers, language packs, specific codec collections, debugging symbols. Extensions attach to runtimes or applications and are mounted into the same filesystem view at launch time.

All three are stored on the user's machine through **OSTree**, a content-addressed filesystem where each file's storage path is derived from its content hash. Two runtimes that share a file (say, the same `libssl.so.3`) store one copy and hardlink it to both runtime checkouts. Two applications that target the same runtime share that runtime entirely. The deduplication makes a hundred installed applications cost roughly as much disk space as a few unique runtimes plus a hundred small application packages.

## What happens when the user installs an application

The user runs `flatpak install com.example.Foo`. Flatpak resolves the application against the configured remote (typically Flathub), downloads the application's OSTree commit, and notes which runtime the application requires. If that runtime is not already installed, Flatpak downloads it as well. Both are unpacked into OSTree's content-addressed store under `/var/lib/flatpak/` (system-wide installation) or `~/.local/share/flatpak/` (per-user installation).

The application's manifest is parsed; permissions it requested are recorded; an entry is created so the application appears in the user's application menu.

## What happens when the application runs

The user runs `flatpak run com.example.Foo`. Flatpak invokes **bubblewrap**, a small unprivileged sandboxing tool, with a specific set of arguments that construct the sandbox view:

- The runtime's `/files` is mounted at `/usr` inside the sandbox.
- The application's `/files` is mounted at `/app` inside the sandbox.
- Specific user directories are mounted at the same paths inside the sandbox if the application has those filesystem permissions (`--filesystem=home` makes `~/` available; `--filesystem=xdg-documents` makes the documents folder available; and so on).
- `/proc`, `/sys`, `/dev`, and `/tmp` are partially exposed.
- D-Bus access is filtered through a proxy.
- Everything else from the host is invisible to the application.

The application binary at `/app/bin/foo` is then executed inside this view. From the application's perspective, it is running on a system whose `/usr` is the runtime's libraries and whose `/app` is the application's own files.

## How dependencies are resolved

The application binary's `DT_NEEDED` references resolve against the search path inside the sandbox: `/app/lib`, then `/usr/lib`. Most dependencies are satisfied by the runtime's `/usr/lib`; a small number of application-specific libraries live in `/app/lib`. Anything not in those two locations is unresolvable — the host's `/usr/lib` is not on the search path inside the sandbox.

This is genuine sandboxing, not just LD_LIBRARY_PATH manipulation. If the runtime ships OpenSSL 3.0.0 and the host has 3.2.4, the application sees 3.0.0 — deterministically, regardless of what the host has installed. The runtime is the application's view of "the system", and it is the same view on every host.

## What Flatpak does about GPU drivers

Flatpak's runtime ships **Mesa** userspace built against a kernel-interface revision the runtime's authors chose. For typical Linux distributions the runtime's Mesa is recent enough to communicate with the host's kernel-side DRM driver, and the graphics stack works through the runtime alone.

For NVIDIA proprietary drivers, the situation is structurally different. NVIDIA's userspace half must match the kernel module by exact release; a single Mesa-style version included in the runtime cannot satisfy this requirement across the population of NVIDIA users running different driver versions. Flatpak's solution is to package each NVIDIA driver release as a separate *extension*: `org.freedesktop.Platform.GL.nvidia-535-183-01`, `org.freedesktop.Platform.GL.nvidia-545-29-06`, and so on, with one extension per supported driver version. Flatpak's tooling detects the host's installed NVIDIA driver version at install time and downloads the matching extension automatically. The extension contains a complete userspace GL implementation built against that specific kernel module's interface. At runtime, the extension is mounted into the sandbox at a path the runtime's GLVND dispatcher consults; the application's `libGL.so.1` requests resolve to the extension's libGL, which talks to the matching NVIDIA kernel module.

This approach answers the kernel-userspace matching problem at the *distribution* layer rather than at the runtime resolver layer: instead of comparing libraries on the user's machine to decide which side wins, Flatpak's infrastructure builds and publishes one matched-userspace package per supported kernel module version, and the user gets the right one through normal package installation.

For Mesa-using hosts, the runtime's bundled Mesa works without any extension, because Mesa-side userspace is more permissive across kernel revisions than NVIDIA-side.

## Linux primitives Flatpak relies on

- **bubblewrap** — user-namespace-based sandboxing without setuid privileges. Bubblewrap is also what FlatCapsule's reference consumer uses.
- **OSTree** — content-addressed deduplicated filesystem storage.
- **D-Bus and portals** — the explicit user-mediated permission model for host access. A sandboxed application that wants to open a file outside its `--filesystem` permissions calls a portal (e.g., `org.freedesktop.portal.FileChooser`); the portal shows a file dialog *outside* the sandbox; the user picks a file; the file becomes available to the sandboxed application through a virtual filesystem attached to the sandbox. Many applications now go through portals for almost all host interaction.
- **AppArmor or SELinux** — additional confinement on hosts that have it.
- **PipeWire** — for sandboxed access to audio and video devices.

The combination gives Flatpak applications a sandbox that is genuinely strong (untrusted applications cannot read the user's home directory unless granted permission) while making most common operations (opening files through dialogs, talking to the network, rendering 3D) work through dedicated mechanisms rather than blanket access.

--8<-- "_glossary.md"
