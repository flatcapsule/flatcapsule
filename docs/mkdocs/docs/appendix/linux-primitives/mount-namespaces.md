---
tags:
  - appendix
  - linux-primitives
---

# Mount namespaces

A standard Linux process sees a single global filesystem layout: the same `/`, the same `/usr`, the same `/home` that every other process on the system sees. Mounting a filesystem in one place makes it visible everywhere; unmounting it removes it from everyone's view. The kernel maintains one mount table for the whole running system.

A **mount namespace** is a kernel feature that breaks this assumption. A process inside its own mount namespace has its own private mount table; mounts created inside the namespace are visible only to processes in that namespace, and mounts in the host's namespace may or may not be visible inside, depending on how the namespace was constructed. Two processes on the same running kernel can see entirely different filesystem layouts, each with its own `/`, `/usr`, `/home` populated by whatever each namespace's setup arranged.

The mount-namespace primitive is what makes sandbox-style filesystem isolation possible on Linux. A sandbox launcher can enter a fresh mount namespace, set up exactly the mounts the sandboxed application should see, and run the application inside — with the host's filesystem layout invisible to it. This is the mechanism Flatpak's bubblewrap and Snap's snap-confine both use to give a bundled application a custom view where its runtime libraries appear at standard paths regardless of where they live on the host.

## Bind mounts

A complementary kernel primitive is the **bind mount**, which exposes a file or directory at another path. When you bind-mount `/host/some/dir` at `/sandbox/usr`, both paths reference the same underlying directory; reads through either path return the same contents; writes through either path modify the same files. The two paths are interchangeable from the kernel's view, but each is a separate mount entry.

Bind mounts work with or without a mount namespace. Without one, the bind mount is visible to every process on the system. Inside a fresh mount namespace, however, a bind mount is visible *only* to processes in that namespace — which is exactly what a sandbox launcher wants.

Combined, the two primitives let a launcher construct a custom filesystem view from scratch: enter a fresh mount namespace, bind-mount specific host directories at the paths the application expects to find them at, then `execve` the application. From the application's perspective, the constructed view *is* the filesystem; from the host's perspective, the application is just a process whose private mount table looks unusual.

## How sandbox launchers use this

A typical sandbox-launcher invocation, expressed in shell:

```sh
unshare --mount \
    --pivot-root /path/to/new-root \
    bind-mount /host/runtime /usr \
    bind-mount /host/app /app \
    bind-mount /run/host-paths /run/host \
    exec /app/bin/myapp
```

The actual implementation uses syscalls (`unshare(CLONE_NEWNS)`, `mount(MS_BIND)`, `pivot_root`) but the conceptual sequence is the one above. After the setup, the application's filesystem view is what the bind mounts arranged: `/usr` is the runtime, `/app` is the application's own files, `/run/host` exposes selected host paths. The host's actual `/usr` and `/home` are not on the sandboxed filesystem at all unless the launcher deliberately bind-mounted them.

FlatCapsule's reference consumer uses this primitive directly via `bwrap` (bubblewrap). The captured-libraries directory is bound at a chosen path inside the sandbox; the host filesystem is bound at the consumer's chosen host-prefix (the same value passed to `flatcapsule generate --host-prefix`, conventionally `/run/host`) so the captured symlinks resolve through it; the rootfs is at `/`. The application sees the constructed view; the host's actual filesystem layout is hidden behind the bind mounts.

## Why this matters for portability

Bundle formats use mount namespaces and bind mounts to solve a specific portability sub-problem: the application's binary was built expecting libraries at specific paths (`/usr/lib/x86_64-linux-gnu/libssl.so.3`), but those paths are the host's, and the host's libraries may be the wrong versions or absent entirely.

Inside a mount namespace, the launcher can guarantee that the expected paths *do* point at the right libraries — by bind-mounting the bundle's libraries at exactly those paths. The application's dynamic linker searches `/usr/lib/...`, finds the bundled library file (which the launcher bound there), loads it. The host's actual `/usr/lib/...` is invisible inside the namespace.

This is structurally different from the AppImage approach, which manipulates `LD_LIBRARY_PATH` to redirect the dynamic linker's search rather than constructing an alternate filesystem view. The LD_LIBRARY_PATH approach leaves the host's filesystem visible; the mount-namespace approach replaces it. The trade-off is between implementation simplicity (LD_LIBRARY_PATH is a single environment variable) and isolation strength (the mount-namespace approach hides everything on the host except what's been deliberately exposed).

## Linux man-page references

Detailed authoritative documentation:

- `mount_namespaces(7)` — the namespace concept and the kernel mechanism.
- `mount(2)` and `mount(8)` — the system call and command for creating mounts; the `MS_BIND` flag creates bind mounts.
- `unshare(1)` and `unshare(2)` — the command and system call for creating a fresh namespace.
- `pivot_root(2)` — the system call for replacing the running process's root with a new mount.
- `bwrap(1)` — bubblewrap, the user-namespace-based sandbox tool that combines all of the above into a single command.

--8<-- "_glossary.md"
