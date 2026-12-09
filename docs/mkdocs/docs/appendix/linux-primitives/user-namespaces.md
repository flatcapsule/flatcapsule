---
tags:
  - appendix
  - linux-primitives
---

# User namespaces

Linux once reserved privileged operations for root. These included mounting filesystems and manipulating mount tables. They also covered dropping specific capabilities and controlling network interfaces. Programs that needed these operations ran as root. Others carried the **setuid root** bit (the kernel grants them root privileges regardless of who runs them). The rest talked to a privileged helper daemon. Each approach carries security trade-offs. Running as root invites danger, and setuid binaries attract attackers. Helper daemons bring their own privilege management.

A **user namespace** (a kernel feature added to mainline Linux in 3.8, in 2013) gives an unprivileged user a way to perform these operations *without* actual privilege escalation. Inside a user namespace, the unprivileged user can hold UID 0 (root) and the full set of Linux capabilities, but that authority reaches resources *inside* the namespace alone. The kernel still treats the process as the original unprivileged user for any operation that affects the wider system.

## How a user namespace works

A process creates a user namespace through the `unshare(2)` or `clone(2)` system call with the `CLONE_NEWUSER` flag. Inside the new namespace, the process can establish a UID and GID mapping that translates between identities inside and outside:

```
host UID 1000  →  namespace UID 0
host GID 1000  →  namespace GID 0
```

After the process sets up the mapping, it sees itself as UID 0 inside the namespace. Commands like `id` or `whoami` return `root`. The kernel's permission checks for resources *inside* the namespace use the inside UID, so the process gains root powers there. It can create more namespaces and perform mount operations within them. It can also manage capabilities.

But the kernel stays alert. For any operation that affects something outside the namespace, the kernel checks against the *outside* UID (1000 in the example), not the inside UID. Such an operation could open a file the original unprivileged user couldn't open. It could also send a signal to a process owned by another user, or change global system state. The "root" inside the namespace stays a fiction limited to the namespace's own contained resources.

## Unprivileged sandboxing

The mount-namespace and bind-mount primitives that sandbox launchers rely on traditionally required `CAP_SYS_ADMIN`, a capability the kernel grants to root alone. Without user namespaces, the mount manipulations sandbox tools need required a setuid root binary (or a root-running daemon).

User namespaces remove this constraint. A regular user can:

1. Create a user namespace with `CLONE_NEWUSER`.
2. Map their host UID to UID 0 inside the namespace.
3. Take `CAP_SYS_ADMIN` inside the namespace.
4. Create a mount namespace (`CLONE_NEWNS`) inside that user namespace. Perform bind mounts and set up the sandbox's filesystem view.
5. Drop privileges (clear `CAP_SYS_ADMIN`). `execve` the target application.

From outside the namespace, none of this required actual root. The user's outer UID never held elevated privileges, and the kernel let the process act as root for namespace-internal operations alone. The setuid-root attack surface disappears.

**bubblewrap** (the sandbox tool Flatpak uses) builds on this design. `bwrap` does not carry the setuid bit, and the user runs it as themselves. It creates a user namespace and becomes "root" inside it. Then it sets up the sandbox's filesystem and other namespaces. It then drops privileges and runs the target application. FlatCapsule's reference consumer uses bubblewrap for the same reason.

## What user namespaces don't let you do

User namespaces grant controlled namespace-internal power. That grant stops short of general privilege escalation. These operations remain forbidden:

- Mounting block devices (`/dev/sda`): requires actual host `CAP_SYS_ADMIN`, not the namespace's fake one.
- Modifying network interfaces outside the namespace's network view (which carries its own separate namespace).
- Reading files outside the namespace that the user couldn't read before.
- Sending signals to other users' processes.

The kernel's permission checks use the outer UID for any operation crossing the namespace boundary. The inside-namespace "root" stays narrow on purpose.

## Why Snap takes a different approach

Snap's `snap-confine` runs as a setuid-root binary, the older, pre-user-namespace pattern. Setting up the snap's mount namespace and AppArmor profile relies on the binary's setuid root privileges rather than user-namespace mechanics. This trade-off suited Snap on purpose. Setuid root has a long history. It works on every Linux distribution including older ones without user-namespace support, and it integrates cleanly with the AppArmor LSM that Snap relies on for confinement.

This approach places `snap-confine` in the system's setuid attack surface. Bugs in it have historically enabled privilege escalation. Flatpak's user-namespace approach trades a recent kernel (3.8+, with unprivileged user namespaces enabled) for a stack without setuid binaries.

A tool launching a sandbox at install or first-run time can use either approach. The choice concerns security models, and both deliver portability.

## Linux man-page references

- `user_namespaces(7)`: the conceptual overview and kernel mechanism.
- `unshare(2)`: the system call for creating namespaces.
- `clone(2)`: the more general process-creation call with namespace flags.
- `capabilities(7)`: the Linux capabilities model that user namespaces interact with.
- `bwrap(1)`: bubblewrap, the canonical user-namespace-based unprivileged sandbox tool.

<!-- vale off -->
--8<-- "_glossary.md"
<!-- vale on -->
