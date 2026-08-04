---
tags:
  - appendix
  - linux-primitives
---

# User namespaces

Many Linux operations historically required root privileges: mounting filesystems, manipulating mount tables, dropping specific capabilities, controlling network interfaces. Programs that needed these operations either ran as root, were installed as **setuid root** (the kernel grants them root privileges regardless of who runs them), or interacted with a privileged helper daemon. All three approaches have security trade-offs: running as root is dangerous, setuid binaries are common attack vectors, and helper daemons have their own privilege management to get right.

A **user namespace** is a kernel feature, added to mainline Linux in 3.8 (2013), that gives an unprivileged user a way to perform many of these operations *without* actual privilege escalation. Inside a user namespace, the unprivileged user can have UID 0 (root) and the full set of Linux capabilities — but only with respect to resources *inside* the namespace. The kernel still treats the process as the original unprivileged user for any operation that affects the wider system.

## How a user namespace works

A process creates a user namespace through the `unshare(2)` or `clone(2)` system call with the `CLONE_NEWUSER` flag. Inside the new namespace, the process can establish a UID and GID mapping that translates between identities inside and outside:

```
host UID 1000  →  namespace UID 0
host GID 1000  →  namespace GID 0
```

After the mapping is set up, the process inside the namespace sees itself as UID 0. Operations like `id` or `whoami` return `root`. The kernel's permission checks for resources *inside* the namespace use the inside UID, so the process can do things that require root inside the namespace: create more namespaces, perform mount operations within those namespaces, manage capabilities.

But the kernel is not fooled. For any operation that affects something outside the namespace — opening a file the original unprivileged user couldn't open, sending a signal to a process owned by another user, modifying global system state — the kernel checks against the *outside* UID (1000 in the example), not the inside UID. The "root" inside the namespace is a fiction limited to the namespace's own contained resources.

## Why this matters for unprivileged sandboxing

The mount-namespace and bind-mount primitives that sandbox launchers rely on traditionally required `CAP_SYS_ADMIN`, which is granted only to root. Without user namespaces, only setuid root binaries (or root-running daemons) could create the mount manipulations sandbox tools need.

User namespaces remove this constraint. A regular user can:

1. Create a user namespace with `CLONE_NEWUSER`.
2. Map their host UID to UID 0 inside the namespace.
3. Acquire `CAP_SYS_ADMIN` inside the namespace.
4. Create a mount namespace (`CLONE_NEWNS`) inside that user namespace; perform bind mounts; set up the sandbox's filesystem view.
5. Drop privileges (clear `CAP_SYS_ADMIN`); `execve` the target application.

From outside the namespace, none of this required actual root. The user's outer UID never had elevated privileges; the kernel let the process pretend to be root for namespace-internal operations only. The setuid-root attack surface is gone.

This is the design **bubblewrap** (the sandbox tool Flatpak uses) relies on. `bwrap` is not setuid; the user runs it as themselves; it creates a user namespace, becomes "root" inside it, sets up the sandbox's filesystem and other namespaces, drops privileges, and runs the target application. FlatCapsule's reference consumer uses bubblewrap for the same reason.

## What user namespaces don't let you do

User namespaces are a controlled grant of namespace-internal power, not a general privilege escalation. Many operations remain forbidden:

- Mounting block devices (`/dev/sda`) — requires actual host `CAP_SYS_ADMIN`, not the namespace's fake one.
- Modifying network interfaces outside the namespace's network view (which is its own separate namespace).
- Reading files outside the namespace that the user couldn't read before.
- Sending signals to other users' processes.

The kernel's permission checks use the outer UID for any operation crossing the namespace boundary. The inside-namespace "root" is narrow on purpose.

## Why Snap takes a different approach

Snap's `snap-confine` is a setuid-root binary — the older, pre-user-namespace pattern. Setting up the snap's mount namespace and AppArmor profile uses the binary's setuid root privileges rather than user-namespace mechanics. This trade-off was deliberate on Snap's part: setuid root is well-understood, works on every Linux distribution including older ones without user-namespace support, and integrates cleanly with the AppArmor LSM that Snap relies on for confinement.

The cost is that `snap-confine` is part of the system's setuid attack surface. Bugs in it have historically been privilege-escalation vulnerabilities. Flatpak's user-namespace approach trades the requirement for a recent kernel (3.8+, with unprivileged user namespaces enabled) for the avoidance of any setuid binaries in its stack.

For a tool launching a sandbox at install or first-run time, either approach works; the choice is between two security models, not between two portability mechanisms.

## Linux man-page references

- `user_namespaces(7)` — the conceptual overview and kernel mechanism.
- `unshare(2)` — the system call for creating namespaces.
- `clone(2)` — the more general process-creation call with namespace flags.
- `capabilities(7)` — the Linux capabilities model that user namespaces interact with.
- `bwrap(1)` — bubblewrap, the canonical user-namespace-based unprivileged sandbox tool.

--8<-- "_glossary.md"
