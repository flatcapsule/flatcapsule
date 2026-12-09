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

*[ABI]: application binary interface. The contract between a library and its callers covers symbol names and calling conventions, plus struct layouts and version tags. A newer ABI on a library exports everything an older one does plus more.
*[ABIs]: application binary interfaces.
*[absolute path]: a filesystem path starting with `/`, identifying a file relative to the root of the filesystem hierarchy irrespective of the process's current working directory.
*[absolute paths]: filesystem paths starting with `/`.
*[ALSA]: the Advanced Linux Sound Architecture, the kernel-level sound subsystem and its userspace client library (libasound). Applications can talk to ALSA directly for low-latency audio or go through a sound server for mixing and device sharing.
*[AppArmor]: a Linux Security Module (LSM) that enforces per-process file/network/syscall policies through profiles. Snap relies on it for confinement. Flatpak uses it as extra defence on hosts that have it.
*[AppImage]: a single-file Linux bundle format, a runtime stub ELF with a SquashFS image appended. You run it by double-clicking the file. It uses LD_LIBRARY_PATH manipulation rather than a sandbox.
*[AppRun]: the entry-point script (or executable) at the root of an AppImage's mounted filesystem. The runtime stub execs it after mounting the SquashFS.
*[architecture]: a CPU family and ABI convention (x86_64 plus i386 plus aarch64 plus armhf). FlatCapsule runs per-architecture closure walks and comparisons because 32-bit and 64-bit libraries cannot replace one another.
*[architectures]: CPU families and ABI conventions.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- B                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[base snap]: a snap providing the fundamental runtime libraries (glibc, basic utilities) that consumer snaps layer on top of. `core22`, `core24`.
*[basename]: the last component of a filesystem path, the filename after the final `/`. In `/usr/lib/x86_64-linux-gnu/libvulkan_intel.so` the basename reads `libvulkan_intel.so`.
*[BFS]: breadth-first search, a graph-traversal strategy that explores all nodes at distance N before any node at distance N+1. The walker uses BFS to make diagnostic output readable and to simplify cycle handling.
*[bind mount]: a kernel mechanism that exposes a file or directory at a second path, identical to the original. It works inside mount namespaces to construct sandbox filesystem views.
*[bind mounts]: kernel mechanisms exposing files or directories at second paths.
*[bubblewrap]: a small unprivileged sandbox tool using Linux user and mount namespaces. It acts as the Flatpak launcher and as FlatCapsule's reference consumer.
*[bundle]: a self-contained file holding everything an application needs at runtime, from executables and libraries to configs and resources. The AppImage/Flatpak/Snap/FlatImage formats all follow this model.
*[bundles]: self-contained Linux application files.
*[bundler]: a developer who packages an application as a bundle.
*[bwrap]: bubblewrap's CLI command. Constructs a sandbox from bind-mount and namespace flags.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- C                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[canonical path]: a filesystem path with all symlinks resolved and all `.`/`..` components collapsed to yield the one unambiguous real-file location.
*[canonicalise]: to resolve a path to its canonical form (the one unambiguous real-file location with all symlinks resolved).
*[canonicalising]: resolving a path to its canonical form.
*[CAP_SYS_ADMIN]: a Linux capability granting the right to perform mount and namespace operations plus similar administrative ones. User namespaces grant a "fake" CAP_SYS_ADMIN scoped to namespace-internal resources alone.
*[capabilities]: the Linux fine-grained privilege model. The kernel splits "root" into ~40 separate capabilities (CAP_NET_ADMIN/CAP_SYS_ADMIN/…) that a process can hold independently.
*[capture]: to select a host library for inclusion in the captured-libraries directory. The opposite action leaves the library alone and the rootfs's own copy takes its place.
*[captured]: selected for inclusion in the captured-libraries directory.
*[captured-libraries directory]: the per-architecture directory FlatCapsule writes under `<out>/lib/<tuple>/`. It holds one symlink per host-winning library. Its presence on LD_LIBRARY_PATH redirects the runtime linker to the host's copies.
*[cgroup]: a kernel mechanism for grouping processes and applying resource limits and accounting to the group as a unit. Snap and systemd use it for per-application isolation.
*[cgroups]: kernel mechanisms for process resource accounting and isolation.
*[CLONE_NEWNS]: the flag to `clone()`/`unshare()` requesting a fresh mount namespace.
*[CLONE_NEWUSER]: the flag to `clone()`/`unshare()` requesting a fresh user namespace.
*[closure]: the complete set of host shared libraries reachable from a set of entry-point sonames through transitive DT_NEEDED chains. The walker produces it and the comparator chain consumes it.
*[comparator]: one of three tests (Versions plus Symbols plus Filename) that decide whether the host or the rootfs has the newer copy of a library.
*[comparators]: the three tests that decide per-library which side has the newer copy of a library.
*[compositor]: a display server component that assembles application windows into a final screen image. Wayland compositors (Mutter plus KWin plus wlroots) perform this role. On X11 a separate compositing manager may do it.
*[consumer]: the component that reads FlatCapsule's manifest and applies the binds it describes and constructs the sandbox at application launch time. FlatCapsule produces the capsule and stops. The consumer runs as a separate program (in practice a sandbox launcher such as bubblewrap) and does not come with FlatCapsule.
*[container]: an isolated execution environment synonymous with sandbox in this documentation.
*[content snap]: a snap shared between consumer snaps for content (graphics drivers plus fonts plus codecs). The interface system mounts it into the consumer's view.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- D                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[daemon]: a long-running background process, often managed by systemd or another init system. snapd and pipewire and pulseaudio all run as daemons.
*[D-Bus]: the desktop IPC bus on Linux. Flatpak applications talk to host services through a filtered D-Bus proxy.
*[dlmopen]: a glibc extension (`dlmopen(LM_ID_NEWLM, …)`) loading a library plus its closure into a fresh linker namespace, isolated from the main namespace's symbol lookups.
*[dlopen]: the runtime function for loading a shared library by path or soname. It bypasses LD_LIBRARY_PATH when given an absolute path.
*[DRI]: the Direct Rendering Infrastructure (DRM) plus the userspace DRI drivers that Mesa provides. Historically the path read `/usr/lib/dri/`.
*[DRM]: the Direct Rendering Manager, the kernel subsystem that handles GPU access with modesetting and buffer allocation. `/dev/dri/cardN` devices give userspace its interface nodes.
*[DT_NEEDED]: an ELF section entry for run-time linking, naming a soname the binary references. The runtime linker resolves each DT_NEEDED at load time.
*[DT_RPATH]: an ELF section entry for run-time linking that embeds a runtime library search path inside the binary. Deprecated in favour of DT_RUNPATH but still honored.
*[DT_RUNPATH]: an ELF section entry for run-time linking that embeds a runtime library search path. The loader searches it after LD_LIBRARY_PATH (unlike DT_RPATH, which it searches before).
*[DT_SONAME]: an ELF section entry for run-time linking that declares the soname a shared library publishes for itself. The runtime linker records it at load time. DT_NEEDED references match against it.
*[DT_VERDEF]: an ELF section table for run-time linking that declares the version names a library publishes. It forms the basis for symbol versioning. The Versions comparator reads this table.
*[dynamic linker]: the userspace program (ld-linux on glibc systems) the kernel runs to load a binary's shared libraries before its own code starts.
*[dynamic TLS]: the Dynamic Thread-Local Storage model, where TLS blocks for shared libraries loaded at runtime (via dlopen) get allocated on demand. glibc's ld-linux manages this. The matched-pair invariant matters here because TLS layout stays private to the loader-libc pair.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- E                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[ELF]: the Executable and Linkable Format, Linux's standard binary format for executables with shared libraries and object files.
*[entry point]: a soname the walker starts from, one of the ~60 seeds in the seed list. Entry points sit at the top of the GPU or audio stack.
*[entry points]: sonames the walker starts from.
*[execve]: the Linux system call that replaces the current process image with a new program. The kernel reads PT_INTERP and runs the runtime linker before the new program's code.
*[extension]: a Flatpak add-on attached to a runtime or application. Such an add-on covers drivers for proprietary GPUs, language packs and debug symbols. The launch mounts it into the same filesystem view.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- F                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[fallback]: a path taken when the normal mechanism produces no result. When the ICD rewriter rewrites nothing, its empty-string signal tells the consumer to leave the rootfs's own ICD directory in place.
*[FHS]: the Filesystem Hierarchy Standard, the convention that places libraries under `/lib` and `/usr/lib` and so on. NixOS and OSTree-managed distributions step away from it.
*[Flathub]: the default Flatpak remote, hosting the bulk of public Flatpak applications and runtimes.
*[Flatpak]: a Linux bundle/distribution format combining shared runtimes (OSTree-stored) and per-application sandboxes (bubblewrap) plus an explicit permission model (portals).
*[FUSE]: the Filesystem in Userspace, a kernel interface letting userspace programs build filesystems without kernel-mode code. squashfuse uses it for AppImage's SquashFS mount.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- G                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[GBM]: the Generic Buffer Management layer, a kernel interface for allocating GPU buffers without tying to a specific display server. EGL and Vulkan WSI and Wayland compositors rely on it.
*[glibc family]: the set of libraries from the same glibc source release (libc.so.6 plus libpthread.so.0 plus libdl.so.2 plus libm.so.6 plus libnsl.so.1 plus libutil.so.1 plus librt.so.1 and the rest). Capture them together to preserve the matched-pair invariant. glibc loads the NSS modules (libnss_*) at runtime and its capture takes them alongside the family, though they form a separate set rather than members of it.
*[GLIBC_PRIVATE]: a version namespace glibc uses for symbols internal to its own runtime. ld-linux and libc.so.6 cooperate through this namespace. Mixing releases corrupts the channel.
*[GLVND]: GL Vendor-Neutral Dispatch, a layer providing libGL.so.1 and libGLX.so.0 and so on as dispatch libraries that delegate to the actual driver.
*[GPU]: the Graphics Processing Unit, the hardware that renders 3D graphics. The GPU stack split between a kernel-side driver and userspace libraries forms the core problem FlatCapsule addresses.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- H                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[host]: the user's machine, the source of GPU drivers in FlatCapsule's model.
*[host-prefix]: the sandbox-side path where the consumer bind-mounts the host filesystem. FlatCapsule emits symlink targets starting with this prefix. The consumer must arrange the bind so the symlinks resolve inside the sandbox.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- I                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[ICD]: the Installable Client Driver, a Vulkan loader's term for a vendor-specific driver. A JSON manifest names the ICD library. The loader dlopens it.
*[ICDs]: installable client drivers.
*[init system]: the first userspace process the kernel starts (PID 1). systemd runs as the modern Linux standard. It manages services, mounts and cgroups.
*[ioctl]: the Input/Output Control call, a system call for device-specific operations. Graphics drivers use ioctls on `/dev/dri/cardN` to send commands to the kernel-side driver.
*[IOCTL]: the Input/Output Control call, see ioctl.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- J                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[JACK]: JACK Audio Connection Kit, a low-latency pro-audio sound server and its client library (libjack). PipeWire provides the JACK protocol via pipewire-jack.
*[JSON]: JavaScript Object Notation, a lightweight data-interchange format. FlatCapsule's manifest uses JSON, which every consumer can parse with its standard library.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- K                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[kernel]: the Linux kernel, the privileged core of the operating system. It manages hardware and enforces security boundaries and exposes the system-call interface.
*[kernel module]: a piece of kernel code loaded at runtime to support specific hardware. The `amdgpu`/`i915`/`nvidia`/`nouveau` kernel modules provide the kernel-side GPU drivers.
*[KMS]: the Kernel Mode Setting layer, the kernel-side display-controller management. It forms part of DRM and sets display resolution and framebuffer properties.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- L                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[launcher]: a program that constructs a sandbox and starts an application inside it, such as Flatpak's bubblewrap or Snap's snap-confine. When such a launcher reads FlatCapsule's manifest to set up the binds then it acts as FlatCapsule's consumer.
*[ld-linux]: the runtime linker on glibc systems, such as `/lib64/ld-linux-x86-64.so.2` on x86_64. The kernel reads its path from a binary's PT_INTERP and runs it before the application's own code.
*[ld.so.cache]: a precomputed cache of every shared library `ldconfig` registered. The loader searches it after LD_LIBRARY_PATH and DT_RUNPATH.
*[ldconfig]: the tool that builds and maintains `/etc/ld.so.cache`.
*[LD_LIBRARY_PATH]: an environment variable the runtime linker reads at startup. It searches the directories listed in it before the system defaults, and AppImage manipulates the variable to redirect linker search.
*[libcapsule]: a Collabora project providing per-symbol proxy ELFs and a cross-namespace bridge for `dlmopen`-based isolation. It offers the namespace-isolation alternative to FlatCapsule's capture-and-bind approach, covered in the portability walkthrough as Approach 5.
*[loader]: short for the Vulkan loader (libvulkan.so.1), the library that discovers and loads vendor-specific Vulkan ICDs.
*[loop device]: a kernel feature that exposes a regular file as a block device. Snap mounts `.snap` files via loop devices.
*[LSM]: the Linux Security Module system, a kernel layer for mandatory access control. AppArmor and SELinux both count as LSMs.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- M                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[manifest]: a JSON file FlatCapsule emits, recording the bind metadata the consumer needs.
*[matched pair]: ld-linux and libc.so.6 come together from the same glibc release and use private symbols to talk to each other. Mixing one release's ld-linux with another's libc crashes the process at startup.
*[matched-pair invariant]: the constraint that ld-linux and every glibc-family library must come from the same glibc release. FlatCapsule's three-pass capture algorithm preserves this.
*[Mesa]: the open-source Linux GPU userspace stack, including libGL_mesa.so.0 and libvulkan_intel.so and libgallium-*.so.
*[mount namespace]: a kernel feature giving a process its own private mount table. Processes in that namespace see the mounts inside it and no other process does.
*[mount namespaces]: kernel features giving processes private mount tables.
*[multiarch]: the Debian filesystem convention of putting per-architecture libraries under /usr/lib/<tuple>/, such as /usr/lib/x86_64-linux-gnu/. The RHEL convention instead puts them all in /usr/lib64/.
*[multilib]: a host or rootfs with libraries for more than one CPU architecture installed (typically x86_64 + i386). FlatCapsule auto-detects this by checking for ld-linux files of each architecture.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- N                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[namespace]: a kernel feature giving a process a private view of some system resource, such as a mount table or a UID/GID mapping or network interfaces.
*[namespaces]: kernel features giving processes private views of system resources.
*[NSS]: the Name Service Switch, glibc's plugin system for resolving hostnames and user names and other naming-service lookups. libc loads NSS modules (libnss_files.so.2 plus libnss_dns.so.2 and so on) at runtime through dlopen.
*[NVIDIA]: NVIDIA's proprietary GPU driver stack. Userspace must match the loaded kernel module by exact release.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- O                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[OCI]: the Open Container Initiative, a standard for container images and runtimes. An OCI-runtime consumer would read FlatCapsule's manifest through its own bind mechanics.
*[OSTree]: a content-addressed deduplicated filesystem for distributing Linux trees. Flatpak uses it as its storage backend and it also forms the basis of Silverblue and Bazzite.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- P                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[path canonicalisation]: resolving a path to its canonical form by following every symlink and collapsing `.`/`..` components.
*[PCI]: the Peripheral Component Interconnect standard, the bus connecting GPUs and other peripherals to the CPU. Vendor and device IDs in `lspci` identify the GPU model.
*[PipeWire]: a Linux audio/video system. Flatpak uses it as the sandboxed access layer for audio and screen capture.
*[plug]: a Snap interface declaration on the consumer side ("I want this capability"). It pairs with a `slot` declaration on the providing side.
*[plugs]: consumer-side Snap interface declarations.
*[portal]: a Flatpak component running outside the sandbox that mediates host-resource access (file picker plus screen share plus printing) on behalf of sandboxed applications.
*[portals]: components that mediate host resources for Flatpak.
*[pressure-vessel]: a runtime sandbox from Valve for Steam games. It includes capsule-capture-libs as a subcomponent. FlatCapsule provides a Rust port of capsule-capture-libs's core algorithm.
*[PT_INTERP]: an ELF program-header entry naming the runtime linker the kernel should use to start the binary. The kernel reads this on execve and runs whatever the path resolves to before the binary's own code.
*[PulseAudio]: a sound server and its client library (libpulse). Historically the standard Linux sound server. PipeWire supports its protocol for backward compatibility.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- R                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[resolver]: the component that decides which libraries to capture. FlatCapsule's resolver runs the whole pipeline. It stands apart from the consumer.
*[rootfs]: the application's bundled root filesystem.
*[rootfs's]: belonging to the application's bundled root filesystem.
*[runtime]: a Flatpak shared base system, a complete library set that applications can build against (`org.freedesktop.Platform` plus `org.gnome.Platform` plus `org.kde.Platform`).

<!-- ────────────────────────────────────────────────────────────── -->
<!-- S                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[sandbox]: an isolated execution environment, typically created via bubblewrap or snap-confine. The application runs inside. The host filesystem appears through deliberate mounts alone.
*[seccomp]: a kernel mechanism for filtering the system calls a process can make. Snap uses it to narrow the syscall surface available to a sandboxed application.
*[seed list]: the hardcoded set of ~60 sonames that serve as the walker's entry points. It covers GLVND dispatchers and Vulkan ICDs and NVIDIA entry points and audio client libraries.
*[SELinux]: a Linux Security Module enforcing mandatory access control through type labels. It offers an alternative confinement backend on RHEL/Fedora. Snap supports it where AppArmor stays unavailable.
*[setuid]: a file permission bit causing a binary to run with its owner's effective UID rather than the caller's. This pre-user-namespace pattern lets unprivileged users run privileged code, and `snap-confine` uses it.
*[Snap]: a bundle/distribution format from Canonical. SquashFS images managed by snapd run inside an AppArmor + seccomp + mount-namespace sandbox.
*[snapd]: the system daemon managing Snap installations, mounts and updates.
*[snap-confine]: a setuid-root launcher from Snap that constructs the sandbox before exec'ing the application. It fills the same role as bwrap in Flatpak.
*[soname]: an ELF SONAME (the version-tagged name a library declares for itself) such as libssl.so.3 or libGL.so.1. The runtime linker matches DT_NEEDED references by soname.
*[sonames]: version-tagged names libraries declare for themselves.
*[SPA]: the Simple Plugin API, PipeWire's internal plugin system. SPA plugins handle Bluetooth codecs and ALSA device access and other hardware backends.
*[squashfuse]: a FUSE-based mount for a SquashFS image that allows reads but no writes. AppImage uses it because it works without root.
*[SquashFS]: a compressed filesystem format that allows reads but no writes. The image format inside AppImage and Snap files.
*[STT_FUNC]: an ELF symbol type tag identifying a function symbol. The Symbols comparator counts STT_FUNC and STT_OBJECT symbols alone.
*[STT_OBJECT]: an ELF symbol type tag identifying a data-object symbol.
*[symlink]: a filesystem symbolic link, an entry whose content names a path to another file.
*[symlinks]: filesystem symbolic links.
*[syscall]: short for system call, the mechanism by which userspace programs request services from the kernel.
*[system call]: the mechanism by which userspace programs request services from the kernel, such as opening files or allocating memory or creating processes or communicating with hardware.
*[system calls]: kernel service requests from userspace.
*[systemd]: the init system and service manager on most modern Linux distributions. snapd runs as a systemd service.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- T                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[TLS]: thread-local storage, per-thread variables that each thread sees its own copy of. glibc uses TLS for `errno` and other per-thread state. The runtime linker sets up TLS blocks at startup.
*[TOML]: a configuration-file format called Tom's Obvious Minimal Language. FlatCapsule does not use it for the manifest (which uses JSON) because JSON has a parser in every standard library.
*[tuple]: short for multiarch tuple, the architecture identifier such as `x86_64-linux-gnu` or `i386-linux-gnu`.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- U                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[unshare]: the Linux system call (and command) that creates fresh namespaces for the calling process.
*[user namespace]: a kernel feature added in Linux 3.8. It gives an unprivileged user namespace-scoped UID 0 and capabilities, with privilege over namespace-internal resources alone and never the host.
*[user namespaces]: kernel features granting unprivileged users namespace-scoped fake-root capabilities.
*[userspace]: the part of the operating system that runs outside the kernel, such as applications or libraries or daemons. The userspace GPU driver (Mesa plus NVIDIA proprietary) talks to the kernel-side driver.
*[userspace driver]: the library half of a GPU driver running in userspace, such as Mesa's radeonsi or NVIDIA's libGLX_nvidia.so.0. It pairs with a kernel-side driver.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- V                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[VA-API]: the Video Acceleration API, a library and driver system for hardware-accelerated video decode and encode. libva.so.2 provides the loader. Intel and AMD provide VA-API drivers.
*[vDSO]: the Virtual Dynamic Shared Object, a kernel-injected pseudo-library that exports fast versions of a handful of system calls (gettimeofday, clock_gettime). The walker filters it out because it has no on-disk file.
*[VDPAU]: the Video Decode and Presentation API for Unix, a library and driver system for hardware-accelerated video decode. It predates VA-API and NVIDIA proprietary supports it natively.
*[verdict]: the outcome of the comparator chain for one library, either KeepRootfs or UseHost.
*[verdicts]: outcomes of the comparator chain.
*[version filter]: the set of rules that controls which DT_VERDEF version names enter comparison. GLIBC_FILTER rejects GLIBC_PRIVATE. LIBCRYPT_FILTER accepts both XCRYPT_* and GLIBC_* namespaces.
*[Vulkan]: a low-overhead 3D graphics and compute API. The Vulkan loader (libvulkan.so.1) discovers vendor-specific ICDs and dispatches API calls to them.
*[Vulkan ICD]: a vendor-specific Vulkan driver that the Vulkan loader loads at runtime through dlopen of a path named in a JSON manifest.
*[Vulkan ICDs]: vendor-specific Vulkan drivers.
*[Vulkan loader]: the library (libvulkan.so.1) that discovers ICDs through JSON manifests and dispatches Vulkan API calls to them.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- W                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[walker]: the BFS traversal that turns the seed list's entry points into the complete closure of host library paths reachable through DT_NEEDED chains.
*[Wayland]: a display-server protocol replacing X11. Applications talk directly to a Wayland compositor, and libwayland-client.so.0 provides the client library.
*[WSI]: the Window System Integration extension set (VK_KHR_surface, VK_KHR_swapchain, …) that connects Vulkan rendering to platform-specific windows.

<!-- ────────────────────────────────────────────────────────────── -->
<!-- X                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[X11]: the X Window System, the traditional Linux display server. Applications talk to the X server through X11 client libraries (libX11.so.6 plus libxcb.so.1).

<!-- ────────────────────────────────────────────────────────────── -->
<!-- Y                                                                 -->
<!-- ────────────────────────────────────────────────────────────── -->

*[YAML]: YAML Ain't Markup Language, a human-readable data-serialisation format. Snap's snap.yaml uses it and FlatCapsule chose JSON for the manifest to avoid parser dependencies.
