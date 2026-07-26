<!--
  Maintainer note: each term is repeated for every grammatical inflection
  it appears in (singular/plural, sometimes adjective forms) because the
  mkdocs `*[term]:` abbreviation extension matches exact strings, not
  lemmas. Adding a new term means adding every form that appears in the
  prose. Removing a duplicate "for cleanup" silently breaks the tooltip
  for that form.

  This is the single unified glossary for the entire FlatCapsule
  documentation. Every page includes it via `--8<-- "_glossary.md"`.
-->

<!-- ────────────────────────────────────────────────────────────── -->
<!-- A                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[ABI]: Application Binary Interface — the contract between a library and its callers covering symbol names, calling conventions, struct layouts, and version tags. A library with a newer ABI exports everything an older one does plus more.
*[ABIs]: Application Binary Interfaces.
*[absolute path]: A filesystem path starting with `/`, identifying a file relative to the root of the filesystem hierarchy irrespective of the process's current working directory.
*[absolute paths]: Filesystem paths starting with `/`.
*[ALSA]: Advanced Linux Sound Architecture — the kernel-level sound subsystem and its userspace client library (libasound). Applications can talk to ALSA directly for low-latency audio or go through a sound server for mixing and device sharing.
*[AppArmor]: A Linux Security Module (LSM) that enforces per-process file/network/syscall policies through profiles. Snap relies on it for confinement; Flatpak uses it as additional defence on hosts that have it.
*[AppImage]: A single-file Linux bundle format — a runtime stub ELF with a SquashFS image appended. Run by double-clicking the file; uses LD_LIBRARY_PATH manipulation rather than a sandbox.
*[AppRun]: The entry-point script (or executable) at the root of an AppImage's mounted filesystem. The runtime stub execs it after mounting the SquashFS.
*[architecture]: A CPU family and ABI convention (x86_64, i386, aarch64, armhf). FlatCapsule runs per-architecture closure walks and comparisons because 32-bit and 64-bit libraries cannot be substituted for each other.
*[architectures]: CPU families and ABI conventions.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- B                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[base snap]: A snap providing the fundamental runtime libraries (glibc, basic utilities) that consumer snaps layer on top of. `core22`, `core24`.
*[basename]: The last component of a filesystem path — the filename after the final `/`. `libvulkan_intel.so` is the basename of `/usr/lib/x86_64-linux-gnu/libvulkan_intel.so`.
*[BFS]: Breadth-First Search — a graph-traversal strategy that explores all nodes at distance N before any node at distance N+1. The walker uses BFS to make diagnostic output readable and to simplify cycle handling.
*[bind mount]: A kernel mechanism that exposes a file or directory at a second path, identical to the original. Used inside mount namespaces to construct sandbox filesystem views.
*[bind mounts]: Kernel mechanisms exposing files or directories at second paths.
*[bubblewrap]: A small unprivileged sandbox tool using Linux user and mount namespaces. Flatpak's launcher; FlatCapsule's reference consumer.
*[bundle]: A self-contained file holding everything an application needs at runtime — executable, libraries, configs, resources. AppImage, Flatpak, Snap, FlatImage are all bundle formats.
*[bundles]: Self-contained Linux application files.
*[bundler]: A developer who packages an application as a bundle.
*[bwrap]: bubblewrap's CLI command. Constructs a sandbox from bind-mount and namespace flags.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- C                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[canonical path]: A filesystem path with all symlinks resolved and all `.`/`..` components collapsed, yielding the one unambiguous real-file location.
*[canonicalise]: To resolve a path to its canonical form — the one unambiguous real-file location with all symlinks resolved.
*[canonicalising]: Resolving a path to its canonical form.
*[CAP_SYS_ADMIN]: A Linux capability granting the right to perform mount, namespace, and similar administrative operations. User namespaces grant a "fake" CAP_SYS_ADMIN scoped to namespace-internal resources only.
*[capabilities]: Linux's fine-grained privilege model — the kernel splits "root" into ~40 separate capabilities (CAP_NET_ADMIN, CAP_SYS_ADMIN, …) that can be granted independently.
*[capture]: To select a host library for inclusion in the captured-libraries directory. The opposite is to leave the library as-is so the rootfs's own copy is used.
*[captured]: Selected for inclusion in the captured-libraries directory.
*[captured-libraries directory]: The per-architecture directory FlatCapsule writes under `<out>/lib/<tuple>/`. Contains one symlink per host-winning library; its presence on LD_LIBRARY_PATH redirects the dynamic linker to the host's copies.
*[cgroup]: A kernel mechanism for grouping processes and applying resource limits and accounting to the group as a unit. Used by Snap and systemd for per-application isolation.
*[cgroups]: Kernel mechanisms for process resource accounting and isolation.
*[CLONE_NEWNS]: The flag to `clone()`/`unshare()` requesting a fresh mount namespace.
*[CLONE_NEWUSER]: The flag to `clone()`/`unshare()` requesting a fresh user namespace.
*[closure]: The complete set of host shared libraries reachable from a set of entry-point sonames through transitive DT_NEEDED chains. The walker produces it; the comparator chain consumes it.
*[comparator]: One of the three tests (Versions, Symbols, Filename) that decide whether the host or the rootfs has the newer copy of a library.
*[comparators]: The three tests that decide per-library which side is newer.
*[compositor]: A display server component that assembles application windows into a final screen image. Wayland compositors (Mutter, KWin, wlroots) perform this role; on X11 a separate compositing manager may do it.
*[consumer]: The component that reads FlatCapsule's manifest and applies the binds it describes, constructing the sandbox at application launch time. FlatCapsule produces the capsule and stops; the consumer is a separate program (in practice a sandbox launcher such as bubblewrap) and is not shipped with it.
*[container]: An isolated execution environment, synonymous with sandbox in this documentation.
*[content snap]: A snap shared between consumer snaps for content (graphics drivers, fonts, codecs). Mounted into the consumer's view through the interface system.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- D                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[daemon]: A long-running background process, often managed by systemd or another init system. snapd, pipewire, and pulseaudio are daemons.
*[D-Bus]: The desktop IPC bus on Linux. Flatpak applications talk to host services through a filtered D-Bus proxy.
*[dlmopen]: A glibc extension (`dlmopen(LM_ID_NEWLM, …)`) loading a library plus its closure into a fresh linker namespace, isolated from the main namespace's symbol lookups.
*[dlopen]: The runtime function for loading a shared library by path or soname. Bypasses LD_LIBRARY_PATH when given an absolute path.
*[DRI]: Direct Rendering Infrastructure — the kernel-side framework (DRM) plus the userspace DRI drivers Mesa ships. Historically the path was `/usr/lib/dri/`.
*[DRM]: Direct Rendering Manager — the kernel subsystem that manages GPU access, modesetting, and buffer allocation. `/dev/dri/cardN` devices are the userspace-facing nodes.
*[DT_NEEDED]: An ELF dynamic-section entry naming a soname the binary references. The dynamic linker resolves each DT_NEEDED at load time.
*[DT_RPATH]: An ELF dynamic-section entry embedding a runtime library search path inside the binary. Deprecated in favour of DT_RUNPATH but still honored.
*[DT_RUNPATH]: An ELF dynamic-section entry embedding a runtime library search path. Searched after LD_LIBRARY_PATH (unlike DT_RPATH, which is searched before).
*[DT_SONAME]: An ELF dynamic-section entry declaring the soname a shared library publishes for itself. The dynamic linker records it at load time; DT_NEEDED references match against it.
*[DT_VERDEF]: An ELF dynamic-section table declaring the version names a library publishes. The basis for symbol versioning; the Versions comparator reads this table.
*[dynamic linker]: The userspace program (ld-linux on glibc systems) the kernel runs to load a dynamically-linked binary's libraries before its own code starts.
*[dynamic TLS]: Dynamic Thread-Local Storage — a model where TLS blocks for shared libraries loaded at runtime (via dlopen) are allocated lazily. glibc's ld-linux manages this; the matched-pair invariant matters here because TLS layout is private to the loader-libc pair.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- E                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[ELF]: Executable and Linkable Format — Linux's standard binary format for executables, shared libraries, and object files.
*[entry point]: A soname the walker starts from — one of the ~60 seeds in the seed list. Entry points sit at the top of the GPU or audio stack.
*[entry points]: Sonames the walker starts from.
*[execve]: The Linux system call that replaces the current process image with a new program. The kernel reads PT_INTERP and runs the dynamic linker before the new program's code.
*[extension]: A Flatpak add-on attached to a runtime or application — proprietary GPU drivers, language packs, debug symbols. Mounted into the same filesystem view at launch.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- F                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[fallback]: A path taken when the normal mechanism produces no result. When the ICD rewriter rewrites nothing, its empty-string signal tells the consumer to leave the rootfs's own ICD directory in place.
*[FHS]: Filesystem Hierarchy Standard — the convention placing libraries under `/lib`, `/usr/lib`, etc. NixOS and OSTree-managed distributions deliberately depart from it.
*[Flathub]: The default Flatpak remote, hosting the bulk of public Flatpak applications and runtimes.
*[Flatpak]: A Linux bundle/distribution format combining shared runtimes (OSTree-stored), per-application sandboxes (bubblewrap), and an explicit permission model (portals).
*[FUSE]: Filesystem in Userspace — a kernel interface letting userspace programs implement filesystems without kernel-mode code. squashfuse uses it for AppImage's SquashFS mount.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- G                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[GBM]: Generic Buffer Management — a kernel interface for allocating GPU buffers without tying to a specific display server. Used by EGL, Vulkan WSI, and Wayland compositors.
*[glibc family]: The set of libraries shipped from the same glibc source release — libc.so.6, libpthread.so.0, libdl.so.2, libm.so.6, libnsl.so.1, libutil.so.1, librt.so.1, and the rest. They have to be captured together to preserve the matched-pair invariant. The NSS modules (libnss_*) glibc loads at runtime are captured alongside the family when it is taken, but are a separate set, not members of it.
*[GLIBC_PRIVATE]: A version namespace glibc uses for symbols internal to its own runtime. ld-linux and libc.so.6 cooperate through this namespace; mixing releases corrupts the channel.
*[GLVND]: GL Vendor-Neutral Dispatch — a layer providing libGL.so.1, libGLX.so.0, etc. as dispatch libraries that delegate to the actual driver.
*[GPU]: Graphics Processing Unit — the hardware that renders 3D graphics. The GPU stack split between a kernel-side driver and userspace libraries is the core problem FlatCapsule addresses.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- H                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[host]: The user's machine — the source of GPU drivers in FlatCapsule's model.
*[host-prefix]: The sandbox-side path where the consumer bind-mounts the host filesystem. FlatCapsule emits symlink targets starting with this prefix; the consumer must arrange the bind so the symlinks resolve inside the sandbox.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- I                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[ICD]: Installable Client Driver — a Vulkan loader's term for a vendor-specific driver implementation. A JSON manifest names the ICD library; the loader dlopens it.
*[ICDs]: Installable Client Drivers.
*[init system]: The first userspace process the kernel starts (PID 1). systemd is the modern Linux standard; it manages services, mounts, and cgroups.
*[ioctl]: Input/Output Control — a system call for device-specific operations. Graphics drivers use ioctls on `/dev/dri/cardN` to send commands to the kernel-side driver.
*[IOCTL]: Input/Output Control — see ioctl.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- J                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[JACK]: JACK Audio Connection Kit — a low-latency pro-audio sound server and its client library (libjack). PipeWire implements the JACK protocol via pipewire-jack.
*[JSON]: JavaScript Object Notation — a lightweight data-interchange format. FlatCapsule's manifest is JSON; every consumer can parse it with its standard library.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- K                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[kernel]: The Linux kernel — the privileged core of the operating system that manages hardware, enforces security boundaries, and exposes the system-call interface.
*[kernel module]: A piece of kernel code loaded at runtime to support specific hardware. The `amdgpu`, `i915`, `nvidia`, and `nouveau` kernel modules are the kernel-side GPU drivers.
*[KMS]: Kernel Mode Setting — the kernel-side display-controller management. Part of DRM; sets display resolution and framebuffer properties.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- L                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[launcher]: A program that constructs a sandbox and starts an application inside it — Flatpak's bubblewrap, Snap's snap-confine. When such a launcher reads FlatCapsule's manifest to set up the binds, it is acting as FlatCapsule's consumer.
*[ld-linux]: The dynamic linker on glibc systems — `/lib64/ld-linux-x86-64.so.2` on x86_64. The kernel reads its path from a binary's PT_INTERP and runs it before the application's own code.
*[ld.so.cache]: A precomputed cache of every shared library `ldconfig` registered. Searched after LD_LIBRARY_PATH and DT_RUNPATH.
*[ldconfig]: The tool that builds and maintains `/etc/ld.so.cache`.
*[LD_LIBRARY_PATH]: An environment variable the dynamic linker reads at startup. Directories listed in it are searched before the system defaults — the variable AppImage manipulates to redirect dynamic-linker search.
*[libcapsule]: A Collabora project providing per-symbol proxy ELFs and a cross-namespace bridge for `dlmopen`-based isolation. The namespace-isolation alternative to FlatCapsule's capture-and-bind approach; covered in the portability walkthrough as Approach 5.
*[loader]: Short for the Vulkan loader (libvulkan.so.1), the library that discovers and loads vendor-specific Vulkan ICDs.
*[loop device]: A kernel feature that exposes a regular file as a block device. Snap mounts `.snap` files via loop devices.
*[LSM]: Linux Security Module — a kernel framework for mandatory access control. AppArmor and SELinux are LSMs.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- M                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[manifest]: A JSON file FlatCapsule emits, recording the bind metadata the consumer needs.
*[matched pair]: ld-linux and libc.so.6 ship together from the same glibc release and use private symbols to talk to each other. Mixing one release's ld-linux with another's libc crashes the process at startup.
*[matched-pair invariant]: The constraint that ld-linux and every glibc-family library must come from the same glibc release. FlatCapsule's three-pass capture algorithm preserves this.
*[Mesa]: The open-source Linux GPU userspace stack. libGL_mesa.so.0, libvulkan_intel.so, libgallium-*.so, etc.
*[mount namespace]: A kernel feature giving a process its own private mount table. Mounts inside the namespace are visible only to processes in that namespace.
*[mount namespaces]: Kernel features giving processes private mount tables.
*[multiarch]: Debian's filesystem convention putting per-architecture libraries under /usr/lib/<tuple>/ — for example /usr/lib/x86_64-linux-gnu/. Distinct from the RHEL convention of putting them all in /usr/lib64/.
*[multilib]: A host or rootfs with libraries for more than one CPU architecture installed (typically x86_64 + i386). FlatCapsule auto-detects this by checking for ld-linux files of each architecture.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- N                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[namespace]: A kernel feature giving a process a private view of some system resource — mount table, UID/GID mapping, network interfaces, etc.
*[namespaces]: Kernel features giving processes private views of system resources.
*[NSS]: Name Service Switch — glibc's plugin system for resolving hostnames, user names, and other naming-service lookups. NSS modules (libnss_files.so.2, libnss_dns.so.2, …) are loaded by libc at runtime through dlopen.
*[NVIDIA]: NVIDIA's proprietary GPU driver stack. Userspace must match the loaded kernel module by exact release.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- O                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[OCI]: Open Container Initiative — a standard for container images and runtimes. An OCI-runtime consumer would read FlatCapsule's manifest through its own bind mechanics.
*[OSTree]: A content-addressed deduplicated filesystem for distributing Linux trees. Flatpak's storage backend; also the basis of Silverblue and Bazzite.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- P                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[path canonicalisation]: Resolving a path to its canonical form by following every symlink and collapsing `.`/`..` components.
*[PCI]: Peripheral Component Interconnect — the bus standard connecting GPUs and other peripherals to the CPU. Vendor and device IDs in `lspci` identify the GPU model.
*[PipeWire]: A Linux audio/video framework. Used by Flatpak as the sandboxed access layer for audio and screen capture.
*[plug]: A Snap interface declaration on the consumer side ("I want this capability"). Pairs with a `slot` declaration on the providing side.
*[plugs]: Consumer-side Snap interface declarations.
*[portal]: A Flatpak component running outside the sandbox that mediates host-resource access (file picker, screen share, printing) on behalf of sandboxed applications.
*[portals]: Flatpak host-resource mediation components.
*[pressure-vessel]: Valve's runtime sandbox for Steam games. Includes capsule-capture-libs as a subcomponent. FlatCapsule is a Rust port of capsule-capture-libs's core algorithm.
*[PT_INTERP]: An ELF program-header entry naming the dynamic linker the kernel should use to start the binary. The kernel reads this on execve and runs whatever the path resolves to before the binary's own code.
*[PulseAudio]: A sound server and its client library (libpulse). Historically the standard Linux sound server; PipeWire implements its protocol for backward compatibility.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- R                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[resolver]: The component that decides which libraries to capture. FlatCapsule's resolver runs the whole pipeline; it is separate from the consumer.
*[rootfs]: The application's bundled root filesystem.
*[rootfs's]: Belonging to the application's bundled root filesystem.
*[runtime]: A Flatpak shared base system — a complete library set many applications can build against (`org.freedesktop.Platform`, `org.gnome.Platform`, `org.kde.Platform`).

<!-- ────────────────────────────────────────────────────────────── -->
<!-- S                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[sandbox]: An isolated execution environment, typically created via bubblewrap or snap-confine. The application runs inside; the host filesystem is exposed only through deliberate mounts.
*[seccomp]: A kernel mechanism for filtering the system call set a process is allowed to make. Snap uses it to narrow the syscall surface available to a sandboxed application.
*[seed list]: The hardcoded set of ~60 sonames that are the walker's entry points. Covers GLVND dispatchers, Vulkan ICDs, NVIDIA entry points, and audio client libraries.
*[SELinux]: A Linux Security Module enforcing mandatory access control through type labels. Alternative confinement backend on RHEL/Fedora; Snap supports it where AppArmor isn't available.
*[setuid]: A file permission bit causing a binary to run with its owner's effective UID rather than the caller's. Pre-user-namespace pattern for letting unprivileged users run privileged code; `snap-confine` uses it.
*[Snap]: Canonical's bundle/distribution format. SquashFS images managed by snapd, executed inside an AppArmor + seccomp + mount-namespace sandbox.
*[snapd]: The system daemon managing Snap installations, mounts, and updates.
*[snap-confine]: Snap's setuid-root launcher that constructs the sandbox before exec'ing the application. Equivalent role to bwrap in Flatpak.
*[soname]: An ELF SONAME — the version-tagged name a library declares for itself, like libssl.so.3 or libGL.so.1. The dynamic linker matches DT_NEEDED references by soname.
*[sonames]: Version-tagged names libraries declare for themselves.
*[SPA]: Simple Plugin API — PipeWire's internal plugin framework. SPA plugins handle Bluetooth codecs, ALSA device access, and other hardware backends.
*[squashfuse]: A FUSE-based read-only mount of a SquashFS image. AppImage uses it because it works without root.
*[SquashFS]: A compressed read-only filesystem format. The image format inside AppImage and Snap files.
*[STT_FUNC]: An ELF symbol type tag identifying a function symbol. The Symbols comparator only counts STT_FUNC and STT_OBJECT symbols.
*[STT_OBJECT]: An ELF symbol type tag identifying a data-object symbol.
*[symlink]: A filesystem symbolic link — an entry whose content is a path to another file.
*[symlinks]: Filesystem symbolic links.
*[syscall]: Short for system call — the mechanism by which userspace programs request services from the kernel.
*[system call]: The mechanism by which userspace programs request services from the kernel — opening files, allocating memory, creating processes, communicating with hardware.
*[system calls]: Kernel service requests from userspace.
*[systemd]: The init system and service manager on most modern Linux distributions. snapd runs as a systemd service.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- T                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[TLS]: Thread-Local Storage — per-thread variables that each thread sees its own copy of. glibc uses TLS for `errno` and other per-thread state; the dynamic linker sets up TLS blocks at startup.
*[TOML]: Tom's Obvious Minimal Language — a configuration-file format. Not used for FlatCapsule's manifest (which is JSON) because JSON has a parser in every standard library.
*[tuple]: Short for multiarch tuple — the architecture identifier like `x86_64-linux-gnu` or `i386-linux-gnu`.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- U                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[unshare]: The Linux system call (and command) that creates fresh namespaces for the calling process.
*[user namespace]: A kernel feature, added in Linux 3.8, that gives an unprivileged user namespace-scoped UID 0 and capabilities — privilege only with respect to namespace-internal resources, never the host.
*[user namespaces]: Kernel features granting unprivileged users namespace-scoped fake-root capabilities.
*[userspace]: The part of the operating system that runs outside the kernel — applications, libraries, daemons. The userspace GPU driver (Mesa, NVIDIA proprietary) talks to the kernel-side driver.
*[userspace driver]: The library half of a GPU driver running in userspace — Mesa's radeonsi, NVIDIA's libGLX_nvidia.so.0. Pairs with a kernel-side driver.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- V                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[VA-API]: Video Acceleration API — a library and driver framework for hardware-accelerated video decode and encode. libva.so.2 is the loader; Intel and AMD ship VA-API drivers.
*[vDSO]: Virtual Dynamic Shared Object — a kernel-injected pseudo-library that exports fast implementations of a few system calls (gettimeofday, clock_gettime). The walker filters it out because it has no on-disk file.
*[VDPAU]: Video Decode and Presentation API for Unix — a library and driver framework for hardware-accelerated video decode. Predates VA-API; NVIDIA proprietary supports it natively.
*[verdict]: The outcome of the comparator chain for one library: KeepRootfs or UseHost.
*[verdicts]: Outcomes of the comparator chain.
*[version filter]: The set of rules that controls which DT_VERDEF version names participate in comparison. GLIBC_FILTER rejects GLIBC_PRIVATE; LIBCRYPT_FILTER accepts both XCRYPT_* and GLIBC_* namespaces.
*[Vulkan]: A low-overhead 3D graphics and compute API. The Vulkan loader (libvulkan.so.1) discovers vendor-specific ICDs and dispatches API calls to them.
*[Vulkan ICD]: A vendor-specific Vulkan driver implementation loaded by the Vulkan loader at runtime through dlopen of a path named in a JSON manifest.
*[Vulkan ICDs]: Vendor-specific Vulkan driver implementations.
*[Vulkan loader]: The library (libvulkan.so.1) that discovers ICDs through JSON manifests and dispatches Vulkan API calls to them.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- W                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[walker]: The BFS traversal that turns the seed list's entry points into the complete closure of host library paths reachable through DT_NEEDED chains.
*[Wayland]: A display-server protocol replacing X11. Applications talk directly to a Wayland compositor; libwayland-client.so.0 is the client library.
*[WSI]: Window System Integration — the Vulkan extension set (VK_KHR_surface, VK_KHR_swapchain, …) connecting Vulkan rendering to platform-specific windows.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- X                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[X11]: The X Window System — the traditional Linux display server. Applications talk to the X server through X11 client libraries (libX11.so.6, libxcb.so.1).

<!-- ────────────────────────────────────────────────────────────── -->
<!-- Y                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[YAML]: YAML Ain't Markup Language — a human-readable data-serialisation format. Snap's snap.yaml uses it; FlatCapsule chose JSON for the manifest to avoid parser dependencies.
