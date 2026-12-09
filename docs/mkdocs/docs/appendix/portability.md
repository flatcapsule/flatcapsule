---
tags:
  - concepts
  - walkthrough
---

# Portability

A developer writes a Linux program and wants phone-app delivery. One file and one click start it. Package managers, dependency trouble, and troubleshooting docs all stay away. This page explains why that approach works for almost everything a program needs, and why it fails for the one thing most modern programs cannot do without, a failure that proves unavoidable.

## The bundle

Linux settles on the **bundle**, a single self-contained file that holds the executable, the libraries, the configuration, and the icons, plus a miniature filesystem representing the program's own private view of `/`. When the program asks for `/usr/lib/libsqlite3.so.0`, the operating system serves the bundle's copy, never the user's. The developer provides the exact versions they tested against, and those versions run everywhere.

This idea takes three forms. [AppImage](../appendix/bundle-formats/appimage.md) prepends the bundle's library directory to the [linker's search path](../appendix/linux-primitives/dynamic-linker.md). [Flatpak](../appendix/bundle-formats/flatpak.md) builds an isolated filesystem through [mount namespaces](../appendix/linux-primitives/mount-namespaces.md). [Snap](../appendix/bundle-formats/snap.md) does the same with AppArmor confinement. The mechanisms differ, but the effect stays the same. The application loads the bundled libraries.

For almost every library a program links (SQLite, libcurl, OpenSSL, libpng, FFmpeg), this works. The bundle pins a version. The pinned version runs. The host's distribution can provide whatever it wants, because the program never asks it.

## Where the bundle stops working

A 3D scene draws through two halves of a driver. The **kernel half** lives inside the Linux kernel and talks to the GPU directly. It uses whatever version the user's distribution provided. The **userspace half** lives in `libGL.so.1`, `libvulkan.so.1`, and their kin, and translates the application's API calls into commands the kernel half understands.

Both halves communicate through an interface the kernel publishes. That interface changes between kernel releases. A userspace half compiled against one kernel's interface, running against an incompatible kernel, crashes. It may fall back to a sluggish software renderer or report "no GPU detected." The bundle cannot provide a `libGL.so.1` that works everywhere, because the user's distribution chooses the kernel half that library must match.

The bundle's usual strategy, providing the library you tested, fails here. Something else must change.

## Natural answers and a shared flaw

Start with the obvious next step. Every approach below fails, each for a systematically different reason, and that pattern of failure gives the working solution its key insight.

### Bundle it anyway

Bundle `libGL.so.1` alongside `libsqlite3.so.0` and treat both the same way. Pin the graphics stack like everything else.

It works on the developer's machine, and on a second machine with a similar kernel and the same GPU vendor. On most consumer machines it fails, because the kernel-side driver matches a narrow subset of userspace versions, and that subset seldom includes the developer's.

The failure modes form a spectrum. On a host with a newer kernel, the bundled userspace driver issues IOCTLs that do not exist yet and gets `-ENOTTY` back. On a host with an older kernel, the bundled driver calls functions that the kernel half never published and crashes. On a host with the same kernel but a different GPU, the bundled driver looks for a kernel module that never loaded and reports "no GPU detected." Each user gets a different symptom, and all share one cause: the developer paired the userspace half to a kernel they controlled, while the user runs a different kernel.

??? example "Walkthrough, bundling Mesa fails on the user's kernel"

    The developer builds the bundle on Arch Linux with kernel 6.10 and Mesa 24.2. The bundle provides `libGL.so.1` (Mesa 24.2), `radeonsi_dri.so` (Mesa 24.2), `libdrm.so.2` (libdrm 2.4.122), and `libdrm_amdgpu.so.1` (same version). The user runs it on Ubuntu 22.04 LTS with kernel 5.15. Their `amdgpu` kernel module exposes the DRM IOCTL surface as it existed in 2021. The bundle's `libdrm_amdgpu.so.1` from 2024 issues an IOCTL that never existed in 5.15:

    ```
    libGL error: amdgpu_query_info(dev, AMDGPU_INFO_GPUVM_FAULT, ...) failed: -ENOTTY
    libGL error: failed to load driver: radeonsi
    ```

    Mesa falls back to software rendering at 4 fps. The same bundle on Fedora 41 with kernel 6.11 runs without trouble. On Debian 12 with kernel 6.1 and Mesa 22.3, it crashes at once, because the bundled `radeonsi_dri.so` calls a libdrm function that never existed in the older Mesa. **Each user gets a different failure mode from one source: the userspace driver and the kernel half drift out of sync.**

Bundling Mesa fails for a deeper reason: *the bundle cannot own the graphics driver at all*. The host must provide it.

### Bring the host's driver in

If the bundle cannot provide `libGL.so.1`, use the host's copy. Make the host's `libGL.so.1` visible inside the bundle's filesystem view, so the program loads that copy instead of a bundled one. A bind mount or a symlink does this.

The program loads the host's `libGL.so.1`, and the library initializes. Then it reaches for `libstdc++.so.6`, because that library needs a newer GCC than the bundle provided. The bundle's `libstdc++.so.6` predates that GCC and lacks a symbol version the host's libGL needs. The linker refuses the load, and the program never reaches `main()`.

A library file never stands alone. Every `.so` records a list of other libraries it needs at runtime. The host's `libGL.so.1` links against the host's `libstdc++`, `libwayland`, `libxcb`, `libffi`, `libc`, and dozens of others. Bringing the host's `libGL.so.1` into the bundle brings its entire dependency closure along. Every node of that closure wants the host's version, and the bundle provided older copies of most.

*The host's libGL never stands alone. It forms the tip of a dependency tree, and every node in that tree comes from the host.*

??? example "Walkthrough, symlinking the host's libGL pulls in a closure"

    The developer built the bundle on Debian 11 (glibc 2.31, libstdc++ from GCC 10, libwayland 1.18). The user runs Ubuntu 24.04 (glibc 2.39, libstdc++ from GCC 13, libwayland 1.22). The consumer symlinks the host's libGL into the bundle at `/bundle/lib/libGL.so.1`. The host's libGL comes from Ubuntu 24.04, and its DT_NEEDED entries trigger lookups for libstdc++ (needs GLIBCXX_3.4.32, added in GCC 12), libwayland-client (needs wl_proxy_marshal_flags, added in 1.20), and libc (needs GLIBC_2.34). The linker finds the bundle's older copies of all three and refuses the load with `version GLIBCXX_3.4.32 not found`. The program never reaches main().

### Bind the whole dependency tree

If the host's libGL pulls in libstdc++, bind libstdc++ from the host. Then work through libwayland, libxcb, and libffi. Keep going until the program stops crashing.

The first crash after binding libc happens inside the linker itself, before any application code runs. The error references `GLIBC_PRIVATE`.

The C library on Linux arrives as a matched set from a single source release: `libc.so.6`, the linker (`ld-linux-x86-64.so.2`), `libpthread.so.0`, `libdl.so.2`, `libm.so.6`, `libresolv.so.2`, and the `libnss_*.so.2` name-service modules. They cooperate through a private internal channel marked `GLIBC_PRIVATE`. Mixing a `libc.so.6` from one glibc release with a linker from another corrupts that channel and crashes the process before `main()`.

The binding must then happen atomically. When libc comes from the host, the entire glibc family (linker, pthread, libm, libdl, NSS modules) must also come from the host.

Even after that step, the cascade continues through libstdc++, libwayland, libxcb, libffi, libgcc_s, and libgmp (a transitive dependency of libgnutls, which Mesa pulls in on some platforms). Each library has its own version-skew profile. Finding the next one to bind means running the program and reading the next crash.

Beyond the private channel lies a deeper problem: *treating each library as "part of libGL's dependency tree, so bind it from the host" turns into a one-at-a-time escalation with no end*. The question "which side should this library come from" needs an answer other than "run the program and see."

??? example "Walkthrough, binding libc alone, then everything else"

    We continue the Debian-11-on-Ubuntu-24.04 scenario from above. The consumer now also binds the host's libc, but the bundle still carries its glibc-2.31 linker at `/bundle/lib64/ld-linux-x86-64.so.2`. The kernel runs that linker. The linker tries to relocate the freshly loaded host libc (2.39) and looks up internal symbols through GLIBC_PRIVATE, symbols that the 2.31 ld-linux lacks:

    ```
    /bundle/lib/libc.so.6: symbol lookup error:
        /bundle/lib/libc.so.6: undefined symbol: _dl_audit_preinit, version GLIBC_PRIVATE
    ```

    The consumer fixes this by binding ld-linux too, plus libpthread, libdl, libm, libresolv, and the libnss family. The binding happens atomically, and everything comes from glibc 2.39. The program now starts, and libGL initializes. Then libstdc++ fails with `GLIBCXX_3.4.32 not found`, so the consumer binds libstdc++ from the host. Run it again, and libwayland fails with `wl_proxy_marshal_flags`, so binding libwayland follows. A further run finds libxkbcommon failing, then libxcb, then libffi, then libgcc_s, then libgmp. Each library has its own version-skew profile, and the next crash supplies the signal.

### Declare a global ordering

Stop deciding per library. Pick a rule: when both the bundle and the host have a copy of some library, one side always wins. The choice narrows to two rules.

**Host always wins.** Bind the host's entire `/usr/lib/` over the bundle's. Every library lookup resolves to the host's copy. Graphics works, because the host's libGL and its dependencies stay consistently visible. The bundle's pinning disappears.

??? example "Walkthrough, host-wins erases the bundle's pinned libssl"

    Take a chat application that bundles `libssl.so.3` (OpenSSL 3.2.1, patched for a specific CVE) and `libcrypto.so.3` (matched version). The developer tested those exact versions. The user runs Debian 12, which provides OpenSSL 3.0.11, an older build without the CVE patch. Host-wins replaces every library: the host's `libssl.so.3` (3.0.11) loads, the CVE the developer patched stays exploitable in the running process, and the application has no way to know. The host stack then replaces every library the bundle selected with care. The bundle becomes a suggestion.

**Bundle wins, host as fallback.** Tell the linker to search the bundle's directory first, then fall back to the host when the bundle has no copy. AppImage follows this rule. It preserves the bundle's pinning, so `libssl` loads from the bundle untouched, but it creates two failure modes for graphics.

Consider the first failure mode. If the bundle provides *any* library the host's libGL pulls in at runtime (libwayland, libxcb, libstdc++, libffi), the linker finds the bundle's older copy first. The host's libGL relies on newer versions and calls functions that exist in those newer builds alone. The load fails.

??? example "Walkthrough, Trap 1, a RetroArch AppImage that bundled libwayland"

    The RetroArch project hit this same trap. Their AppImage, built on Ubuntu 22.04 (libwayland 1.20), bundled `libwayland-client.so.0` (1.20). On a KDE Neon host (Ubuntu 24.04 base, libwayland 1.22), the host's `libEGL_mesa.so.0` relied on libwayland 1.22 and called `wl_proxy_marshal_flags`, a function that the bundle's 1.20 copy lacks. The linker found the bundle's older libwayland first (LD_LIBRARY_PATH priority) and refused the load:

    ```
    symbol lookup error: /lib/x86_64-linux-gnu/libEGL_mesa.so.0:
        undefined symbol: wl_proxy_marshal_flags
    ```

    The fix users discovered: delete `libwayland-client.so.0` from the AppImage. Once deleted, the linker falls back to the host's copy, and the host's libEGL gets the host's libwayland, the version it needs. The AppImage excludelist enforces this rule by convention, but the bundler had to know to exclude the library, and the failure surfaces solely on hosts with newer libwayland than the bundle.

Wine + DXVK hits a steeper version of the same trap.

??? example "Walkthrough, Trap 1 again, with Wine + DXVK and the libstdc++ closure"

    DXVK arrives as C++ compiled against a specific libstdc++. In 2021, Momentum Mod bundled DXVK 1.9.x compiled against GCC 11, needing `GLIBCXX_3.4.26`. Steam Runtime soldier (Debian 10-based) provided libstdc++ with versions that stopped at `GLIBCXX_3.4.21`. The error at launch:

    ```
    err:module:import_dll Library libdxvk_d3d11.dll.so not found
    ```

    Underneath, the linker reported `version GLIBCXX_3.4.26 not found` in the runtime's bundled libstdc++. Valve's eventual fix updated soldier's libstdc++, but an AppImage cannot update the host in the same way. Every Wine AppImage stays one DXVK release away from this same failure on every host older than the developer's build machine.

AppImage works around both traps with a documented exclude-list of libraries the bundler must leave out, a list built from past crashes.

Consider the second failure mode. Even when the bundler follows the exclude-list to the letter, the libraries the bundle *does* provide came from the bundler's libc. Those libraries reference symbol versions specific to whichever glibc the build machine used. On a host with an older libc (RHEL 7 on glibc 2.17, an enterprise distribution on glibc 2.12), those symbols do not exist.

??? example "Walkthrough, Trap 2, bundle built on Ubuntu 22.04, run on RHEL 7"

    A bundle built on Ubuntu 22.04 (glibc 2.35) provides `libcurl.so.4`, `libsqlite3.so.0`, and `libssl.so.3`, compiled on that machine with no glibc included. The bundler followed the AppImage excludelist to the letter. The user runs RHEL 7 (glibc 2.17, released 2012). Before the bundle's own code runs, before libGL initializes, the linker hits the first bundled library:

    ```
    /lib64/libc.so.6: version `GLIBC_2.34' not found
        (required by /bundle/lib/libcurl.so.4)
    ```

    The developer built libcurl on Ubuntu 22.04, and its compiler emitted references to glibc-2.34-tagged symbols. RHEL 7's glibc 2.17 offers versions that stop at GLIBC_2.17. The symbols do not exist there at all. The bundler cannot fix this by providing their own libc, because that step would re-introduce the matched-pair problem (the bundled libc would clash with the host's ld-linux). The one fix requires a separate build pipeline on the oldest distribution the bundle targets, which major AppImage projects do, at high ongoing cost.

Both variants share one conclusion: *no global ordering can serve every library at once*. The C library needs the matched-pair invariant. The host's libGL needs its own matched closure. The bundle's libssl needs the bundle's pinned version. A single rule applied everywhere will break at least one case on some host somewhere.

### Isolate the host's stack in a separate linker namespace

Keep the bundle's library tree untouched, and load the host's graphics stack into a *separate* linker namespace inside the same process. Both namespaces coexist, and neither sees the other's libraries. Linux's linker supports this through `dlmopen(LM_ID_NEWLM, ...)`.

The host's libGL and its entire closure load into the new namespace, including a private copy of libc. Nothing touches the bundle's main namespace, with its pinned libssl and libsqlite3. Valve's pressure-vessel and Collabora's libcapsule follow this approach.

But each namespace gets its own copy of every library, including its own malloc arena. Pointers allocated in one namespace and freed in the other corrupt the heap. File descriptors, thread-local storage, and dlopen tables each keep state that crosses the namespace boundary, and that state needs explicit handling. Per-library proxy shims must expose the host's graphics API in the application's namespace, with each function trampolining across.

The same ceiling applies to libffi callbacks, the mechanism libwayland uses for every event dispatch. They do not survive crossing a `dlmopen` boundary. A Wayland-using application that closes its display segfaults inside `wl_closure_invoke`. No clean fix has emerged.

The approach works for specific cases (Steam games that call `wl_display_disconnect` at exit can leak the display without harm), but it does not generalize.

??? example "Walkthrough, cross-namespace pointer corruption"

    The bundle uses libcapsule to load the host's libGL into a separate namespace via `dlmopen(LM_ID_NEWLM, ...)`. The host's libGL loads, pulling in a private copy of libc, libstdc++, libwayland, and libffi, about forty libraries with each one duplicated. The bundle's main namespace also has its own copies. The same process now runs disjoint library trees and two malloc implementations at once, each with its own heap arena.

    When the application calls `wl_display_connect()`, the GL namespace's malloc allocates the returned `wl_display` struct. When it later calls `wl_display_disconnect()`, libwayland internally dispatches cleanup through libffi callbacks, and the closure came from one namespace while the callback target lives in the other. Pointer state crosses the boundary. The allocators clash, and the process segfaults inside `wl_closure_invoke`. No clean fix exists.

*Namespace isolation solves the library-visibility problem but creates a state-isolation problem that proves as hard*. Both namespaces need to exchange data at some point, and the boundary corrupts it.

## The structural insight

Every approach so far made the same mistake. Each picked one rule (*bundle it*, *use the host's*, *bind everything*, *host wins*, *bundle wins*, *isolate*) and applied it to every library in the closure. All five failed, because the libraries do not share a single right answer.

But each library, examined on its own, has an obvious answer. The C library wants its matched family. The host's libGL wants the host's libstdc++. The bundle's libssl wants the bundle's pinned copy. Those answers differ, and a per-library decision honours them all at once, rather than a global one.

ELF files record the information needed for that decision. Every shared library lists its symbol versions in a section called `DT_VERDEF`. Consider the host's copy and the bundle's copy of the same library. Each declares the versions it provides. The copy that declares the strict superset of version names serves any consumer of either copy. If the host's copy publishes `GLIBCXX_3.4.32` and the bundle's stops at `GLIBCXX_3.4.29`, load the host's. If the bundle's `libxcb.so.1` publishes `XCB_1.15` and the host's stops at `XCB_1.13`, leave the bundle's alone.

Every library already contains its own answer. The problem reduces to walking the closure while reading each library's metadata, then asking that library.

## Putting the insight to work

FlatCapsule's pipeline turns the insight into a concrete output. Each phase answers one question that follows from the previous one.

**Which libraries matter?** A fixed seed list (`libGL.so.1`, `libvulkan.so.1`, the Mesa Vulkan ICDs, the NVIDIA public surface, libdrm, the VA-API and VDPAU loaders) names the entry points of the host's graphics stack. A breadth-first walk follows `DT_NEEDED` from each seed and collects every library the host's stack might load. The walk skips sonames that do not resolve on the host (a host with Mesa alone lacks NVIDIA libraries, and the walker moves on without comment) and deduplicates by canonical path, so symlink chains do not create phantom duplicates.

**Which side of each library wins?** For every library in the closure, the pipeline resolves the bundle's copy of the same soname and runs a three-step comparator chain. `Versions` compares the `DT_VERDEF` tables through a version-name filter. For most libraries the filter accepts all names, but `libc.so.6` gets a filter that excludes `GLIBC_PRIVATE`, which churns across minor releases for reasons unrelated to the public ABI. `Symbols` compares exported symbol sets. `Filename` falls back to parsing the numeric version component in the filename. The first step that produces a definitive answer wins, and a tie at the bottom defaults to the host. The pipeline emits one verdict, either *use the host's copy* or *leave the bundle's alone*.

**What about libc?** If the verdict on `libc.so.6` says "use host," the decision passes to every member of the glibc family (`libpthread.so.0`, `libm.so.6`, `libdl.so.2`, `libresolv.so.2`, and the rest), and all inherit libc's verdict. The pipeline resolves the host's linker path and the bundle's canonical `PT_INTERP` destination, and the manifest records both so the consumer can bind the host's loader over the bundle's. A third pass captures the NSS modules (`libnss_dns.so.2`, `libnss_files.so.2`, `libidn2.so.0`) that libc loads at runtime and that never appear in any `DT_NEEDED` chain.

**What does the output look like?** For every "use host" verdict, the pipeline creates a symlink under `<out>/lib/<arch-tuple>/<soname>` pointing at `<host-prefix>/host/real/path`. The host-prefix names the sandbox-side path where the consumer binds the host filesystem, conventionally `/run/host`. The pipeline also rewrites Host Vulkan ICD manifests whose target library it captured. It reduces the `library_path` to a bare basename, so the Vulkan loader's `dlopen` falls back to the captured-libs directory. A `manifest.json` records every architecture's captured-libs directory path. It also records the ld-linux override (when the pipeline captured libc) and the rewritten ICD directory.

**What does the consumer do?** A separate consumer reads the manifest at launch time. It bind-mounts the host filesystem at the host-prefix path so the captured symlinks resolve. It bind-mounts the captured-libs directory into the sandbox and prepends it to the linker's search path. When the manifest includes an ld-linux override, it binds the host's linker over the bundle's `PT_INTERP` target. At process start, the linker finds the captured libraries first (host copies for the host-winning verdicts) and the bundle's libraries through the standard search path for everything else. Each library loads from the side that won its individual comparison.

The pipeline never visits the bundle's `libssl.so.3` and `libsqlite3.so.0`, because the graphics closure never includes them. They stay in the bundle and load through the standard search path at the exact versions the developer tested.

??? example "Concrete walkthrough, the same scenario, resolved per-library"

    We revisit the scenario that broke Approach 4b: the Ubuntu 22.04 bundle on an Ubuntu 24.04 host, with the bundle providing `libstdc++.so.6` (GCC 11, max GLIBCXX_3.4.29), `libwayland-client.so.0` (1.20), `libxcb.so.1` (1.15), and `libc.so.6` (glibc 2.35). FlatCapsule walks the graphics closure and runs the comparator per library:

    | Library | Host version | Bundle version | Verdict |
    |---|---|---|---|
    | `libstdc++.so.6` | up to GLIBCXX_3.4.32 | up to 3.4.29 | use host |
    | `libwayland-client.so.0` | WAYLAND_CLIENT_1.22 | up to 1.20 | use host |
    | `libc.so.6` | up to GLIBC_2.39 | up to GLIBC_2.35 | use host (triggers matched-pair) |
    | `libdrm.so.2` | newer kernel-paired symbols | older | use host |
    | `libxcb.so.1` | up to XCB_1.13 | up to XCB_1.15 | **use bundle** |

    The libxcb row proves the interesting one: it belongs to the graphics closure, but the bundle's copy comes later than the host's. AppImage's blanket excludelist would force the host's older xcb here. FlatCapsule asks per library and gets it right.

    The captured directory contains symlinks for the host-winning entries alone: `libGL.so.1`, `libstdc++.so.6`, `libwayland-client.so.0`, `libdrm.so.2`, `libc.so.6` (plus the glibc family). `libxcb.so.1` stays out because the bundle's copy wins. The pipeline never visits `libssl.so.3` and `libsqlite3.so.0`. At launch, the linker resolves each lookup:

    | Need | Found in | Result |
    |---|---|---|
    | `libGL.so.1` | captured dir | host's, talks to host kernel |
    | `libstdc++.so.6` | captured dir | host's GCC 13, has GLIBCXX_3.4.32 |
    | `libwayland-client.so.0` | captured dir | host's 1.22, has wl_proxy_marshal_flags |
    | `libxcb.so.1` | bundle (fallthrough) | bundle's 1.15 |
    | `libc.so.6` | captured dir | host's glibc 2.39, paired with bound ld-linux |
    | `libssl.so.3` | bundle (fallthrough) | bundle's pinned 3.2.1, CVE patched |
    | `libsqlite3.so.0` | bundle (fallthrough) | bundle's tested 3.45.0 |

    Compare against Approach 4b: there, LD_LIBRARY_PATH priority made the bundle's `libstdc++.so.6` shadow the host's, and the host's libGL crashed looking for GLIBCXX_3.4.32. Here, the captured directory wins for the libraries the host's libGL needs, and falls back to the bundle for everything else.

## Where the model strains

Per-library comparison cannot do everything. It offers a model, the best one available, and like every model, it has edges where the simplified picture meets the messy reality.

**The comparator can mis-pick.** `DT_VERDEF` superset comparison assumes version names stay reliably monotonic. In most cases they do, but not always. Some libraries change which symbol version counts as the "default" between releases. Some use non-standard versioning with independent ladders. The fallback chain (symbols, then filename) catches most of these, but not all. pressure-vessel maintains a per-library knowledge file with manual overrides for libraries the heuristic gets wrong, and FlatCapsule will need the same.

**NVIDIA's proprietary stack provides version-suffixed internals.** `libnvidia-glcore.so.535.183.01` and its ~14 siblings must all match the loaded kernel module without exception. The version-suffixed sonames make the filename-based comparator fallback unreliable. The closure walk discovers them as a group because the public NVIDIA libraries declare them as dependencies, but the per-library verdict on the internals has a constraint: the group must move together.

**Vulkan ICD manifests name absolute paths.** The Vulkan loader discovers drivers by reading JSON manifests under `/usr/share/vulkan/icd.d/` and `/etc/vulkan/icd.d/`. Each manifest has a `library_path` field holding an absolute host path. FlatCapsule rewrites these to bare basenames, trusting the linker's search path to resolve them. This works for the captured ICDs. Implicit Vulkan layers (MangoHud, GameMode, Mesa device-select) have their own manifests and their own capture-policy questions.

**Mesa's DRI drivers live outside the standard search path.** `radeonsi_dri.so` and friends live in `/usr/lib/dri` (or `/usr/lib64/dri`, depending on the distribution), loaded by libGL via `dlopen` with a compile-time hardcoded path. The consumer must set `LIBGL_DRIVERS_PATH` by hand, or libGL finds nothing and falls back to software rendering.

**Bundle binaries with hardcoded RPATH override `LD_LIBRARY_PATH`.** A binary built with `RPATH=$ORIGIN/../lib` searches its own directory before any `LD_LIBRARY_PATH` entries. The consumer must either patchelf the bundle binaries or invoke the linker with `--inhibit-rpath`.

**The host can contradict itself.** On Ubuntu 24.04, NVIDIA's `libnvidia-pkcs11.so` needs `libcrypto.so.1.1`, but Ubuntu 24.04 provides `libcrypto.so.3` alone. The host's own driver has a broken dependency. FlatCapsule cannot synthesize the missing library. The right behaviour detects the problem, warns, and continues without that feature.

**Immutable-host distributions place files outside the FHS.** NixOS, Silverblue, and Bazzite store libraries under `/nix/store` or OSTree-managed paths. The closure walker must follow symlinks into these directories and emit captures that resolve inside the sandbox view.

**32-bit support needs a parallel pipeline.** Wine, 32-bit emulators, and 32-bit Steam games need 32-bit graphics libraries captured the same way. Distributions grow slower to provide 32-bit Mesa. FlatCapsule's failure mode when the host has no 32-bit graphics stack (warn and continue, rather than pretend the capture succeeded) needs an explicit story.

The explanation pages cover each of these constraints. The [comparator chain](../explanation/comparison-pipeline.md) develops the three-step fallback and the filter rules. The [glibc constraint](../explanation/glibc-constraint.md) details the matched-pair invariant and the deferral algorithm. The [Vulkan ICD gap](../explanation/vulkan-icd-gap.md) walks through manifest rewriting. The [resolver-consumer contract](../explanation/resolver-consumer-contract.md) specifies what the consumer must do with the manifest FlatCapsule emits.

<!-- vale off -->
--8<-- "_glossary.md"
<!-- vale on -->
