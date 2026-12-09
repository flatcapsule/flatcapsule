---
tags:
  - appendix
  - bundle-formats
---

# Snap

A **snap** provides a SquashFS filesystem image containing an application, its libraries, and a metadata file that declares the application's entry points and required permissions. The Snap Store distributes snaps (or users sideload them from local `.snap` files), and a system daemon called **snapd** manages them on the user's machine. Snap originated at Canonical and remains the default application format on Ubuntu, but the tooling runs on most major Linux distributions through snapd packages.

## Inside a snap file

A `.snap` file contains a SquashFS image with a fixed layout. Its root contains the directories that will become the application's filesystem view: `bin/`, `usr/`, `lib/`, `etc/`, plus a `meta/` directory containing the snap's metadata. The key metadata file, `meta/snap.yaml`, declares the snap's name, version, base (which "core" snap to layer on top of), applications, and required permissions:

```yaml
name: myapp
version: '1.2.3'
base: core24
apps:
  myapp:
    command: bin/myapp
    plugs:
      - network
      - home
      - opengl
```

The `command` field names the entry point inside the snap. The `plugs` field declares permissions the application requests.

## How snapd installs and stores a snap

When the user runs `snap install myapp`, snapd downloads the .snap file and stores it at `/var/lib/snapd/snaps/myapp_<revision>.snap`. snapd then mounts the file as a loop device at `/snap/myapp/<revision>/` and exposes its contents there with no write access.

A symbolic link `/snap/myapp/current` points to the active revision. When the snap updates, snapd downloads the new revision, mounts it at `/snap/myapp/<new-revision>/`, then atomically swings the `current` symlink to the new revision. The old revision stays mounted for rollback availability until snapd cleans it up (after a configured retention window).

The mount allows read access with no writes, and a snap's contents never change at runtime. The system provides per-application writable storage separately through `~/snap/myapp/` (per-user) and `/var/snap/myapp/` (system-wide).

## What happens when an application runs

Each snap declares apps in its metadata. The user runs `snap run myapp`, which invokes snapd's launcher binary, **`snap-confine`**. `snap-confine` runs setuid root and constructs the sandboxed environment in which the application will execute.

The setup involves:

1. **Mount namespace creation**. The sandbox creates a private mount namespace and builds the snap's filesystem layout there. The layout places the snap's contents at `/snap/<name>/current/`, the user's home (if the `home` interface connects), the user's writable per-snap directory, and a small set of system files. The host's filesystem stays invisible inside this namespace apart from those entries.
2. **AppArmor profile loading**. snapd generates an AppArmor profile for the application from its declared interfaces and loads it before execution. The profile restricts the files the application may read or write. It also restricts its system calls, D-Bus services, and network operations.
3. **Seccomp filter installation**. A seccomp filter restricts the system call set further, blocking calls the application has no plausible reason to use.
4. **cgroup placement**. The sandbox places the application's process in a cgroup for resource accounting and isolation.

Once all four steps complete, `snap-confine` drops privileges and execs the entry-point binary inside the namespace. From the application's perspective, it runs on a system whose filesystem holds the snap's contents, with limited access to the host through the connected interfaces.

## The base snap

Every snap declares a `base`, itself another snap providing the fundamental runtime libraries (glibc, basic system utilities, common shared libraries). Common bases include `core22` (Ubuntu 22.04-derived) and `core24` (Ubuntu 24.04-derived).

When the user installs a snap with `base: core24`, snapd also installs the `core24` snap. At launch, the sandbox constructs the consumer snap's view by mounting the consumer snap's own files at the root and the base's files where the consumer snap doesn't override them. The result gives a complete filesystem hierarchy: glibc and basic libraries from the base, application libraries from the consumer snap.

The design parallels Flatpak's runtime mechanism and achieves the same purpose. A small number of large bases serve a large collection of small applications, with deduplication and predictable system characteristics.

## Dependency resolution

The application binary at `/snap/myapp/current/bin/myapp` has `DT_NEEDED` references that resolve through the snap's view. The runtime linker searches `/snap/myapp/current/usr/lib/` and the base's `/usr/lib/` (visible through the layered mount). Anything the application needs that neither path holds has no resolution.

The host's `/usr/lib` does not appear on the search path inside the snap's view. As with Flatpak, such sandboxing differs from search-path manipulation, because the snap sees what the snap and its base contain, regardless of what the host has installed.

## What Snap does about GPU drivers

Snap uses dedicated **content snaps** for GPU driver sharing. The Snap Store hosts graphics-core snaps that provide userspace GPU stacks built against specific kernel-interface revisions:

- `gpu-2404` provides Mesa userspace built against Ubuntu 24.04's kernel ABI. It works for Intel, AMD, and other Mesa-supported GPUs.
- NVIDIA-specific content snaps, one per driver release (`nvidia-driver-535-183-01`, `nvidia-driver-545-29-06`, and so on), each containing the userspace half matched to the corresponding NVIDIA kernel module.

A consumer snap declares `plugs: [opengl]`. snapd's interface system, on connection of the `opengl` plug, mounts the appropriate graphics-core snap into the consumer snap's filesystem view at `/var/lib/snapd/lib/gl/`, where the consumer snap's runtime expects to find graphics libraries. The consumer's `libGL.so.1` reference resolves to the graphics-core snap's library, which talks to the matching kernel module.

For NVIDIA hosts, snapd detects the host's installed driver version at interface connection time and selects the matching content snap automatically. Flatpak takes the same approach with extensions. The distribution layer solves the kernel-userspace matching problem, with one packaged userspace per supported kernel module version, rather than runtime library comparison.

For Mesa-using hosts, `gpu-2404` (or its successors) provides a Mesa userspace recent enough to talk to most current kernel DRM drivers, and the consumer snap gets working graphics through that.

## Linux primitives Snap relies on

- **SquashFS**: the snap image format and mounted filesystem layout.
- **Loop devices**: for mounting .snap files as block devices the kernel can address.
- **AppArmor**: primary confinement mechanism on Ubuntu and other AppArmor-enabled distributions. Some distributions offer SELinux as an alternative.
- **Seccomp**: system call filtering.
- **Mount namespaces**: for the per-application filesystem view.
- **cgroups**: for resource accounting and extra isolation.
- **systemd**: snapd runs as a systemd service. Some snaps register as systemd services themselves.

Compared to Flatpak's user-namespace-based approach, Snap relies more on classical kernel security mechanisms (AppArmor, seccomp, setuid) and less on user-namespace primitives. The trade-off shows in deployment. Snap requires a setuid-root helper (`snap-confine`) which has implications for hardened systems, while Flatpak's bubblewrap can run as an unprivileged user.

<!-- vale off -->
--8<-- "_glossary.md"
<!-- vale on -->
