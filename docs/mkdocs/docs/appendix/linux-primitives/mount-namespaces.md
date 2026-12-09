---
tags:
  - appendix
  - linux-primitives
---

# Mount namespaces

A standard Linux process sees a single global filesystem layout. Every other process on the system sees the same `/`, `/usr`, and `/home`. Mounting a filesystem in one place makes it visible everywhere. Unmounting it removes it from everyone's view. The kernel maintains one mount table for the whole running system.

A **mount namespace** breaks this assumption. Inside its own mount namespace, a process carries its own private mount table. Mounts created inside the namespace stay visible to processes in that namespace alone, and mounts in the host's namespace may or may not appear inside, depending on its setup. Processes on the same running kernel can see entirely different filesystem layouts, each with its own `/`, `/usr`, `/home` populated by whatever each namespace's setup arranged.

The mount-namespace primitive makes sandbox-style filesystem isolation possible on Linux. A sandbox launcher can enter a fresh mount namespace and set up the mounts the sandboxed application should see. It then runs the application inside, with the host's filesystem layout invisible to it. Flatpak's bubblewrap and Snap's snap-confine both use this mechanism to give a bundled application a custom view where its runtime libraries appear at standard paths regardless of where they live on the host.

## Bind mounts

A complementary kernel primitive, the **bind mount**, exposes a file or directory at another path. When you bind-mount `/host/some/dir` at `/sandbox/usr`, both paths reference the same underlying directory. Reads through either path return the same contents. Writes through either path change the same files. Each path works interchangeably from the kernel's view, but each remains a separate mount entry.

Bind mounts work with or without a mount namespace. Without one, every process on the system sees the bind mount. Inside a fresh mount namespace, a bind mount appears to processes in that namespace alone, which matches what a sandbox launcher wants.

Combined, the two primitives let a launcher construct a custom filesystem view from scratch. The launcher enters a fresh mount namespace and bind-mounts specific host directories at the paths the application expects. It then `execve`s the application. From the application's perspective, the constructed view functions as the filesystem. From the host's perspective, the application works as a process whose private mount table looks unusual.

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

The real code uses syscalls (`unshare(CLONE_NEWNS)`, `mount(MS_BIND)`, `pivot_root`) but the conceptual sequence follows the one above. After the setup, the application's filesystem view reflects what the bind mounts arranged. `/usr` holds the runtime and `/app` holds the application's own files. `/run/host` exposes selected host paths. The host's actual `/usr` and `/home` stay absent from the sandboxed filesystem unless the launcher bind-mounted them.

FlatCapsule's reference consumer uses this primitive directly via `bwrap` (bubblewrap). It binds the captured-libraries directory at a chosen path inside the sandbox. It binds the host filesystem at the consumer's chosen host-prefix (the same value passed to `flatcapsule generate --host-prefix`, conventionally `/run/host`), so the captured symlinks resolve through it. The rootfs sits at `/`. The application sees the constructed view, and the bind mounts hide the host's actual filesystem layout.

## Portable library paths

Bundle formats use mount namespaces and bind mounts to solve one portability sub-problem. The application's binary expects libraries at specific paths (`/usr/lib/x86_64-linux-gnu/libssl.so.3`), but those paths belong to the host. The host's libraries may carry wrong versions or disappear entirely.

Inside a mount namespace, the launcher can guarantee that the expected paths *do* point at the right libraries. It bind-mounts the bundle's libraries at those paths. The application's loader searches `/usr/lib/...` and finds the bundled library file (which the launcher bound there). It then loads that file. The namespace hides the host's actual `/usr/lib/...`.

This differs structurally from the AppImage approach, which manipulates `LD_LIBRARY_PATH` to redirect the loader's search instead of constructing an alternate filesystem view. The LD_LIBRARY_PATH approach leaves the host's filesystem visible. The mount-namespace approach replaces it. The trade-off pairs simple code (LD_LIBRARY_PATH holds a single environment variable) against stronger isolation (the mount-namespace approach hides everything on the host except what the setup exposes).

## Linux man-page references

Detailed authoritative documentation:

- `mount_namespaces(7)`: the namespace concept and the kernel mechanism.
- `mount(2)` and `mount(8)`: the system call and command for creating mounts. The `MS_BIND` flag creates bind mounts.
- `unshare(1)` and `unshare(2)`: the command and system call for creating a fresh namespace.
- `pivot_root(2)`: the system call for replacing the running process's root with a new mount.
- `bwrap(1)`: bubblewrap, the user-namespace-based sandbox tool that combines the above into a single command.

<!-- vale off -->
--8<-- "_glossary.md"
<!-- vale on -->
