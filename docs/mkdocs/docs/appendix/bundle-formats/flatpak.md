---
tags:
  - appendix
  - bundle-formats
---

# Flatpak

**Flatpak** provides a Linux application distribution and sandboxing system built around two principles. It packages applications and shared runtime libraries separately, then distributes each on its own. Each application runs inside a sandbox that restricts access to the host filesystem and to the system unless the user grants permission. The combination produces an ecosystem where applications share a small set of base runtimes (deduplicating storage and download size), and the sandbox protects the host from the application's misbehaviour.

## Runtimes, applications, and extensions

Flatpak's storage and distribution model centers on three kinds of packaged units, each tracked independently and combined at runtime.

A **runtime** provides a shared base system: a complete set of libraries and basic utilities that applications can build against. Common runtimes include `org.freedesktop.Platform//24.08` (the basic Freedesktop runtime), `org.gnome.Platform//47` (GNOME applications), `org.kde.Platform//6.7` (KDE applications). A runtime contains glibc, GTK or Qt, Mesa, OpenSSL, basic command-line tools, and hundreds of other shared libraries the applications that target the runtime can rely on.

An **application** holds the application's own files: the executable, application-specific libraries the runtime doesn't provide, resources (icons, sounds, translations), and a manifest declaring which runtime the application targets and what permissions the application needs. The application package stays small because it doesn't include the runtime's libraries.

An **extension** provides an optional add-on for specific scenarios, including proprietary GPU drivers, language packs, codec collections, and debugging symbols. Extensions attach to runtimes or applications, and the runtime mounts them into the same filesystem view at launch time.

**OSTree** stores all three on the user's machine as a content-addressed filesystem, where each file's content hash determines its storage path. Runtimes that share a file (say, the same `libssl.so.3`) store one copy and hardlink it to both runtime checkouts. Applications that target the same runtime share that runtime entirely. The deduplication makes a hundred installed applications cost about as much disk space as a handful of unique runtimes plus a hundred small application packages.

## What happens when the user installs an application

The user runs `flatpak install com.example.Foo`. Flatpak resolves the application against the configured remote (typically Flathub) and downloads the application's OSTree commit. It also notes which runtime the application requires. If the user's machine does not hold that runtime yet, Flatpak downloads it as well. OSTree unpacks both into its content-addressed store under `/var/lib/flatpak/` (system-wide installation) or `~/.local/share/flatpak/` (per-user installation).

Flatpak parses the application's manifest and records the permissions it requested. It creates an entry so the application appears in the user's application menu.

## What happens when the application runs

The user runs `flatpak run com.example.Foo`. Flatpak invokes **bubblewrap**, a small unprivileged sandboxing tool, with a specific set of arguments that construct the sandbox view:

- The sandbox mounts the runtime's `/files` at `/usr`.
- The sandbox mounts the application's `/files` at `/app`.
- The sandbox mounts specific user directories at the same paths when the application holds those filesystem permissions (`--filesystem=home` makes `~/` available, `--filesystem=xdg-documents` makes the documents folder available, and so on).
- The sandbox exposes `/proc`, `/sys`, `/dev`, and `/tmp` in part.
- A proxy filters D-Bus access.
- The application cannot see anything else from the host.

The sandbox then executes the application binary at `/app/bin/foo` inside this view. From the application's perspective, it runs on a system whose `/usr` holds the runtime's libraries and whose `/app` holds the application's own files.

## Dependency resolution

The application binary's `DT_NEEDED` references resolve against the search path inside the sandbox: `/app/lib`, then `/usr/lib`. The runtime's `/usr/lib` covers most dependencies, and a small number of application-specific libraries live in `/app/lib`. Anything not in those two locations has no resolution, because the host's `/usr/lib` does not appear on the search path inside the sandbox.

Such sandboxing differs from plain LD_LIBRARY_PATH manipulation. If the runtime includes OpenSSL 3.0.0 and the host has 3.2.4, the application always sees 3.0.0, regardless of what the host has installed. The runtime gives the application its view of "the system", and that view stays the same on every host.

## What Flatpak does about GPU drivers

Flatpak's runtime includes **Mesa** userspace built against a kernel-interface revision the runtime's authors chose. On typical Linux distributions the runtime's Mesa proves recent enough to communicate with the host's kernel-side DRM driver, and the graphics stack works through the runtime alone.

For NVIDIA proprietary drivers, the structure differs. NVIDIA's userspace half must match the kernel module by release. A single Mesa-style version included in the runtime cannot serve the whole population of NVIDIA users running different driver versions. Flatpak packages each NVIDIA driver release as a separate *extension*: `org.freedesktop.Platform.GL.nvidia-535-183-01`, `org.freedesktop.Platform.GL.nvidia-545-29-06`, and so on, with one extension per supported driver version. Flatpak's tooling detects the host's installed NVIDIA driver version at install time and downloads the matching extension automatically. The extension contains a complete userspace GL stack built against that kernel module's interface. At runtime, the sandbox mounts the extension at a path the runtime's GLVND dispatcher consults, and the application's `libGL.so.1` requests resolve to the extension's libGL, which talks to the matching NVIDIA kernel module.

This approach answers the kernel-userspace matching problem at the *distribution* layer rather than at the runtime resolver layer: instead of comparing libraries on the user's machine to decide which side wins, Flatpak's infrastructure builds and publishes one matched-userspace package per supported kernel module version, and the user gets the right one through normal package installation.

For Mesa-using hosts, the runtime's bundled Mesa works without any extension, because Mesa-side userspace tolerates more variation across kernel revisions than NVIDIA-side userspace.

## Linux primitives Flatpak relies on

- **bubblewrap**: user-namespace-based sandboxing without setuid privileges. FlatCapsule's reference consumer also uses Bubblewrap.
- **OSTree**: content-addressed, deduplicated filesystem storage.
- **D-Bus and portals**: the explicit user-mediated permission model for host access. A sandboxed application that wants to open a file outside its `--filesystem` permissions calls a portal (e.g., `org.freedesktop.portal.FileChooser`). The portal shows a file dialog *outside* the sandbox. The user picks a file, and that file becomes available to the sandboxed application through a virtual filesystem attached to the sandbox. Most applications now go through portals for almost all host interaction.
- **AppArmor or SELinux**: extra confinement on hosts that have it.
- **PipeWire**: for sandboxed access to audio and video devices.

The combination gives Flatpak applications a strong sandbox (untrusted applications cannot read the user's home directory unless granted permission), while dedicated mechanisms rather than blanket access handle common operations (file dialogs, network access, and 3D rendering).

<!-- vale off -->
--8<-- "_glossary.md"
<!-- vale on -->
