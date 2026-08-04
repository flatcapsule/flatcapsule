---
tags:
  - concepts
  - walkthrough
---

# Portability

A developer writes a Linux program. They want to ship it like a phone app: one file, one click, it runs. No package managers, no dependency sorrow, no troubleshooting docs. This page is about why that works for almost everything a program needs — and why it fails, spectacularly and unavoidably, for the one thing most modern programs can't do without.

## The bundle

The answer Linux arrived at is the **bundle**: a single self-contained file holding the executable, its libraries, its configs, its icons — a miniature filesystem representing the program's own private view of `/`. When the program asks for `/usr/lib/libsqlite3.so.0`, the operating system serves the bundle's copy. Never the user's. The developer ships the exact versions they tested against, and those versions run everywhere.

Three formats implement this idea. [AppImage](../appendix/bundle-formats/appimage.md) prepends the bundle's library directory to the [dynamic linker's search path](../appendix/linux-primitives/dynamic-linker.md). [Flatpak](../appendix/bundle-formats/flatpak.md) builds an isolated filesystem through [mount namespaces](../appendix/linux-primitives/mount-namespaces.md). [Snap](../appendix/bundle-formats/snap.md) does the same with AppArmor confinement. The mechanisms differ; the effect is identical. The application loads the bundled libraries.

For almost every library a program links — SQLite, libcurl, OpenSSL, libpng, FFmpeg — this works. The bundle pins a version; the pinned version runs; the host's distribution can ship whatever it wants because the program never asks it.

## Where the bundle stops working

Drawing a 3D scene goes through two halves of a driver. The **kernel half** lives inside the Linux kernel and talks to the GPU directly — it is whatever version the user's distribution shipped. The **userspace half** lives in `libGL.so.1`, `libvulkan.so.1`, and their kin, and translates the application's API calls into commands the kernel half understands.

The two halves communicate through an interface the kernel publishes. That interface changes between kernel releases. A userspace half compiled against one kernel's interface, running against an incompatible kernel, will crash, fall back silently to a sluggish software renderer, or report "no GPU detected." The bundle cannot ship a `libGL.so.1` that works everywhere because the kernel half — the thing it must match — was chosen by the user's distribution, not by the developer.

The bundle's ordinary strategy — ship the library you tested — fails here. Something else has to give.

## Five natural answers, one structural flaw

Each of the following is the obvious next thing to try. Each fails. The reason they fail — all five, for systematically different reasons — is the insight the working solution builds on.

### Ship it anyway

The simplest answer: bundle `libGL.so.1` alongside `libsqlite3.so.0` and treat them identically. Pin the graphics stack like everything else.

It works on the developer's machine. It works on a second machine with a similar kernel and the same GPU vendor. On most consumer machines, it fails — the kernel-side driver matches some narrow subset of userspace versions, and that subset rarely includes the developer's.

The failure modes form a spectrum. On a host with a newer kernel, the bundled userspace driver issues IOCTLs that don't exist yet and gets `-ENOTTY` back. On a host with an older kernel, the bundled driver calls functions the kernel half never published and crashes. On a host with the same kernel but a different GPU, the bundled driver looks for a kernel module that isn't loaded and reports "no GPU detected." Each user gets a different symptom for the same cause: the userspace half is paired to a kernel the developer controlled, and the user's kernel is different.

??? example "Walkthrough — bundling Mesa fails on the user's kernel"

    The developer builds the bundle on Arch Linux with kernel 6.10 and Mesa 24.2. The bundle ships `libGL.so.1` (Mesa 24.2), `radeonsi_dri.so` (Mesa 24.2), `libdrm.so.2` (libdrm 2.4.122), and `libdrm_amdgpu.so.1` (same version). The user runs it on Ubuntu 22.04 LTS with kernel 5.15. Their `amdgpu` kernel module exposes the DRM IOCTL surface as it existed in 2021. The bundle's `libdrm_amdgpu.so.1` from 2024 issues an IOCTL that didn't exist in 5.15:

    ```
    libGL error: amdgpu_query_info(dev, AMDGPU_INFO_GPUVM_FAULT, ...) failed: -ENOTTY
    libGL error: failed to load driver: radeonsi
    ```

    Mesa falls back to software rendering at 4 fps. The same bundle on Fedora 41 with kernel 6.11 works fine. On Debian 12 with kernel 6.1 and Mesa 22.3, it crashes immediately because the bundled `radeonsi_dri.so` calls a libdrm function that didn't exist in the older Mesa. **Each user gets a different failure mode for the same reason: the userspace driver and the kernel half are out of sync.**

The lesson is not that bundling Mesa is fragile — it's that *the bundle cannot own the graphics driver at all*. The host must provide it.

### Bring the host's driver in

If the bundle can't ship `libGL.so.1`, use the host's. Make the host's `libGL.so.1` visible inside the bundle's filesystem view so the program loads it instead of a bundled one. A bind mount or a symlink does this.

The program loads the host's `libGL.so.1`. The library initializes. Then it reaches for `libstdc++.so.6` — it was built against a newer GCC than the bundle shipped. The bundle's `libstdc++.so.6` is older and missing a symbol version the host's libGL needs. The dynamic linker refuses the load. The program never reaches `main()`.

A library file is not self-contained. Inside every `.so` is a list of other libraries it needs at runtime. The host's `libGL.so.1` was built against the host's `libstdc++`, `libwayland`, `libxcb`, `libffi`, `libc`, and several dozen others. Bringing the host's `libGL.so.1` into the bundle brings its entire dependency closure with it — all of which want the host's versions, and most of which the bundle shipped older copies of.

The lesson: *the host's libGL is not a single library. It is the tip of a dependency tree, and every node in that tree comes from the host.*

??? example "Walkthrough — symlinking the host's libGL pulls in a closure"

    The bundle was built on Debian 11 (glibc 2.31, libstdc++ from GCC 10, libwayland 1.18). The user is on Ubuntu 24.04 (glibc 2.39, libstdc++ from GCC 13, libwayland 1.22). The consumer symlinks the host's libGL into the bundle at `/bundle/lib/libGL.so.1`. The host's libGL was compiled on Ubuntu 24.04; its DT_NEEDED entries trigger lookups for libstdc++ (needs GLIBCXX_3.4.32, added in GCC 12), libwayland-client (needs wl_proxy_marshal_flags, added in 1.20), and libc (needs GLIBC_2.34). The dynamic linker finds the bundle's older copies of all three and refuses the load with `version GLIBCXX_3.4.32 not found`. The program never reaches main().

### Bind the whole dependency tree

If the host's libGL pulls in libstdc++, bind libstdc++ from the host. Then libwayland. Then libxcb. Then libffi. Keep going until the program stops crashing.

The first crash after binding libc is inside the dynamic linker itself, before any application code runs. The error references `GLIBC_PRIVATE`.

The C library on Linux ships as a matched set from a single source release: `libc.so.6`, the dynamic linker (`ld-linux-x86-64.so.2`), `libpthread.so.0`, `libdl.so.2`, `libm.so.6`, `libresolv.so.2`, and the `libnss_*.so.2` name-service modules. They cooperate through a private internal channel marked `GLIBC_PRIVATE`. Mixing a `libc.so.6` from one glibc release with a dynamic linker from another corrupts that channel and crashes the process before `main()`.

So the binding must be atomic. When libc is taken from the host, the entire glibc family — dynamic linker, pthread, libm, libdl, NSS modules — must come from the host too.

Even after that is done, the cascade continues. libstdc++. libwayland. libxcb. libffi. libgcc_s. libgmp (a transitive dependency of libgnutls, which Mesa pulls in on some platforms). Each library has its own version-skew profile. The only way to know which one to bind next is to run the program and read the next crash.

The lesson is not just that glibc has a private channel. It's that *treating each library as "part of libGL's dependency tree — therefore bind it from the host" is a one-at-a-time escalation with no bound*. The question "which side should this library come from" needs an answer that isn't "run the program and see."

??? example "Walkthrough — binding libc alone, then everything else"

    Continuing the Debian-11-on-Ubuntu-24.04 scenario from above. The consumer now also binds the host's libc. But the bundle still has its glibc-2.31 dynamic linker at `/bundle/lib64/ld-linux-x86-64.so.2`. The kernel runs that linker. The linker tries to relocate the freshly-loaded host libc (2.39) and looks up internal symbols through GLIBC_PRIVATE — symbols the 2.31 ld-linux doesn't have:

    ```
    /bundle/lib/libc.so.6: symbol lookup error:
        /bundle/lib/libc.so.6: undefined symbol: _dl_audit_preinit, version GLIBC_PRIVATE
    ```

    The consumer fixes this by binding ld-linux too, plus libpthread, libdl, libm, libresolv, and the libnss family — all atomically, all from glibc 2.39. The program now starts. libGL initializes. Then libstdc++ fails with `GLIBCXX_3.4.32 not found`. Bind libstdc++ from the host. Run again — libwayland fails with `wl_proxy_marshal_flags`. Bind libwayland. Run again — libxkbcommon fails. Bind it. Then libxcb. Then libffi. Then libgcc_s. Then libgmp. Each library has its own version-skew profile, and the only signal is the next crash.

### Declare a global ordering

Stop deciding per library. Pick a rule: when both the bundle and the host have a copy of some library, one side always wins. There are two natural choices.

**Host always wins.** Bind the host's entire `/usr/lib/` over the bundle's. Every library lookup resolves to the host's copy. Graphics works — the host's libGL and all its dependencies are consistently visible. But the bundle's pinning is destroyed.

??? example "Walkthrough — host-wins erases the bundle's pinned libssl"

    Take a chat application that ships `libssl.so.3` (OpenSSL 3.2.1, patched for a specific CVE) and `libcrypto.so.3` (matched version). The developer tested exactly these. The user is on Debian 12, which ships OpenSSL 3.0.11 — older, missing the CVE patch. Host-wins replaces every library: the host's `libssl.so.3` (3.0.11) loads, the CVE the developer patched is exploitable in the running process, and the application has no way to know. Every library the bundle carefully selected is silently replaced. The bundle becomes a suggestion.

**Bundle wins, host as fallback.** Tell the dynamic linker to search the bundle's directory first, fall through to the host only when the bundle has no copy. This is what AppImage does. It preserves the bundle's pinning — `libssl` loads from the bundle, untouched — but creates two failure modes for graphics.

The first: if the bundle ships *any* library the host's libGL pulls in at runtime — libwayland, libxcb, libstdc++, libffi — the dynamic linker finds the bundle's older copy first. The host's libGL was compiled against newer versions and calls functions that exist only there. The load fails.

??? example "Walkthrough — Trap 1: a RetroArch AppImage that bundled libwayland"

    The RetroArch project hit this exactly. Their AppImage, built on Ubuntu 22.04 (libwayland 1.20), bundled `libwayland-client.so.0` (1.20). On a KDE Neon host (Ubuntu 24.04 base, libwayland 1.22), the host's `libEGL_mesa.so.0` was built against libwayland 1.22 and called `wl_proxy_marshal_flags` — a function the bundle's 1.20 copy doesn't have. The dynamic linker found the bundle's older libwayland first (LD_LIBRARY_PATH priority) and refused the load:

    ```
    symbol lookup error: /lib/x86_64-linux-gnu/libEGL_mesa.so.0:
        undefined symbol: wl_proxy_marshal_flags
    ```

    The fix users discovered: delete `libwayland-client.so.0` from the AppImage. Once deleted, the linker falls through to the host's copy, and the host's libEGL gets the host's libwayland — the version it was built against. This is what the AppImage excludelist enforces by convention, but the bundler had to know to exclude it, and the failure only surfaces on hosts with newer libwayland than the bundle.

Wine + DXVK hits a steeper version of the same trap.

??? example "Walkthrough — Trap 1 again: Wine + DXVK and the libstdc++ closure"

    DXVK is C++, compiled against a specific libstdc++. In 2021, Momentum Mod shipped DXVK 1.9.x compiled against GCC 11, needing `GLIBCXX_3.4.26`. Steam Runtime soldier (Debian 10-based) shipped libstdc++ with versions only up to `GLIBCXX_3.4.21`. The error at launch:

    ```
    err:module:import_dll Library libdxvk_d3d11.dll.so not found
    ```

    Underneath, the dynamic linker reported `version GLIBCXX_3.4.26 not found` in the runtime's bundled libstdc++. Valve's eventual fix was to update soldier's libstdc++, but an AppImage has no equivalent ability to update the host — every Wine AppImage is one DXVK release away from this exact failure on every host older than the developer's build machine.

AppImage works around both traps with a documented exclude-list of libraries the bundler must leave out — a list built from past crashes.

The second: even when the bundler follows the exclude-list perfectly, the libraries the bundle *does* ship were compiled against the bundler's libc. They reference symbol versions specific to whichever glibc was current on the build machine. On a host with an older libc — RHEL 7 on glibc 2.17, an enterprise distribution on glibc 2.12 — those symbols don't exist.

??? example "Walkthrough — Trap 2: bundle built on Ubuntu 22.04, run on RHEL 7"

    A bundle built on Ubuntu 22.04 (glibc 2.35) ships `libcurl.so.4`, `libsqlite3.so.0`, and `libssl.so.3` — compiled on that machine, no glibc shipped. The bundler followed the AppImage excludelist perfectly. The user is on RHEL 7 (glibc 2.17, released 2012). Before the bundle's own code runs, before libGL initializes, the dynamic linker hits the first bundled library:

    ```
    /lib64/libc.so.6: version `GLIBC_2.34' not found
        (required by /bundle/lib/libcurl.so.4)
    ```

    libcurl was built on Ubuntu 22.04, where the compiler emitted references to glibc-2.34-tagged symbols. RHEL 7's glibc 2.17 only has versions up to GLIBC_2.17. The symbols literally don't exist. The bundler can't fix this by shipping their own libc — that would re-introduce the matched-pair problem (the bundled libc would clash with the host's ld-linux). The only fix is to maintain a separate build pipeline on the oldest distribution the bundle targets, which is what major AppImage projects do, at significant ongoing cost.

The lesson of both variants: *no global ordering can satisfy every library simultaneously*. The C library carries the matched-pair invariant. The host's libGL needs its own matched closure. The bundle's libssl needs the bundle's pinned version. A single rule applied uniformly will break at least one of these cases on some host somewhere.

### Isolate the host's stack in a separate linker namespace

Keep the bundle's library tree untouched, and load the host's graphics stack into a *separate* dynamic-linker namespace inside the same process. The two coexist; neither sees the other's libraries. Linux's dynamic linker supports this through `dlmopen(LM_ID_NEWLM, ...)`.

The host's libGL and its entire closure load into the new namespace — including a private copy of libc. The bundle's main namespace, with its pinned libssl and libsqlite3, is not touched. This is the approach behind Valve's pressure-vessel and Collabora's libcapsule.

But each namespace gets its own copy of every library, including its own malloc arena. Pointers allocated in one namespace and freed in the other corrupt the heap. File descriptors, thread-local storage, dlopen tables — each piece of state crosses the namespace boundary in ways that must be explicitly handled. Per-library proxy shims must be generated to expose the host's graphics API in the application's namespace, with each function trampolining across.

There is also a fundamental ceiling: libffi callbacks — the mechanism libwayland uses for every event dispatch — don't survive crossing a `dlmopen` boundary. A Wayland-using application that closes its display segfaults inside `wl_closure_invoke`. No clean fix has emerged.

The approach works for specific cases — Steam games that only call `wl_display_disconnect` at exit can leak the display safely — but it is not general.

??? example "Walkthrough — cross-namespace pointer corruption"

    The bundle uses libcapsule to load the host's libGL into a separate namespace via `dlmopen(LM_ID_NEWLM, ...)`. The host's libGL loads, pulling in a private copy of libc, libstdc++, libwayland, and libffi — about forty libraries, each duplicated. The bundle's main namespace also has its own copies. Same process, two disjoint library trees. Two malloc implementations active simultaneously, each with its own heap arena.

    When the application calls `wl_display_connect()`, the returned `wl_display` struct was allocated by the GL-namespace's malloc. When it later calls `wl_display_disconnect()`, libwayland internally dispatches cleanup through libffi callbacks — and the closure was created in one namespace while the callback target lives in the other. Pointer state crosses, allocators clash, and the process segfaults inside `wl_closure_invoke`. No clean fix exists.

The lesson: *namespace isolation solves the library-visibility problem but creates a state-isolation problem that is just as hard*. The two namespaces eventually need to exchange data, and the boundary corrupts it.

## The structural insight

Every approach so far made the same mistake. Each picked one rule — *ship it*, *use the host's*, *bind everything*, *host wins*, *bundle wins*, *isolate* — and applied it to every library in the closure. All five failed because the libraries don't share a single right answer.

But each library, examined on its own, usually has an obvious answer. The C library wants its matched family. The host's libGL wants the host's libstdc++. The bundle's libssl wants the bundle's pinned copy. These answers are different — and they can all be honoured simultaneously — if the decision is made per library rather than globally.

The final piece: ELF files carry the information needed to make that decision. Every shared library publishes a list of named symbol versions in a section called `DT_VERDEF`. Two copies of the same library — one on the host, one in the bundle — each declare which versions they provide. The copy that declares the strict superset of version names is the one that any consumer of either copy can load successfully. If the host's copy publishes `GLIBCXX_3.4.32` and the bundle's stops at `GLIBCXX_3.4.29`, the host's copy is the superset. Load the host's. If the bundle's `libxcb.so.1` publishes `XCB_1.15` and the host's stops at `XCB_1.13`, the bundle's copy is the superset. Leave it alone.

The answer for every library is already in the library. The problem reduces to: walk the closure, read the metadata, ask each library.

## Putting the insight to work

FlatCapsule's pipeline turns the insight into a concrete output. Each phase answers one question that follows from the previous one.

**Whose libraries matter?** A fixed seed list — `libGL.so.1`, `libvulkan.so.1`, the Mesa Vulkan ICDs, the NVIDIA public surface, libdrm, the VA-API and VDPAU loaders — names the entry points of the host's graphics stack. A breadth-first walk follows `DT_NEEDED` from each seed, collecting every library the host's stack might load. The walk skips sonames that don't resolve on the host (a Mesa-only host won't have NVIDIA libraries; the walker silently moves on) and deduplicates by canonical path, so symlink chains don't create phantom duplicates.

**Which side of each library wins?** For every library in the closure, the pipeline resolves the bundle's copy of the same soname and runs a three-step comparator chain. `Versions` compares the `DT_VERDEF` tables through a version-name filter — for most libraries this is the accept-all default, but `libc.so.6` gets a filter that excludes `GLIBC_PRIVATE` (which churns across minor releases for reasons unrelated to the public ABI). `Symbols` compares exported symbol sets. `Filename` falls back to parsing the numeric version component in the filename. The first step that produces a definitive answer wins; a tie at the bottom defaults to the host. The output is a verdict: *use the host's copy* or *leave the bundle's alone*.

**What about libc?** If the verdict on `libc.so.6` is "use host," the decision is deferred to every member of the glibc family — `libpthread.so.0`, `libm.so.6`, `libdl.so.2`, `libresolv.so.2`, and the rest — all inheriting libc's verdict uniformly. The host's dynamic linker path and the bundle's canonical `PT_INTERP` destination are resolved, and the manifest records both so the consumer can bind the host's loader over the bundle's. A third pass captures the NSS modules (`libnss_dns.so.2`, `libnss_files.so.2`, `libidn2.so.0`) that libc loads dynamically and that never appear in any `DT_NEEDED` chain.

**What does the output look like?** For every "use host" verdict, a symlink is created under `<out>/lib/<arch-tuple>/<soname>` pointing at `<host-prefix>/host/real/path`. The host-prefix is whatever sandbox-side path the consumer will bind the host filesystem at — conventionally `/run/host`. Host Vulkan ICD manifests whose target library was captured are rewritten with the `library_path` reduced to a bare basename, so the Vulkan loader's `dlopen` falls through to the captured-libs directory. A `manifest.json` records every architecture's captured-libs directory path, the ld-linux override (when libc was captured), and the rewritten ICD directory.

**What does the consumer do?** A separate consumer reads the manifest at launch time. It bind-mounts the host filesystem at the host-prefix path so the captured symlinks resolve. It bind-mounts the captured-libs directory into the sandbox and prepends it to the dynamic linker's search path. When the manifest carries an ld-linux override, it binds the host's dynamic linker over the bundle's `PT_INTERP` target. The dynamic linker, at process start, finds the captured libraries first — host's copies for the host-winning verdicts — and the bundle's libraries through the standard search path for everything else. Each library loads from the side that won its individual comparison.

The bundle's `libssl.so.3` and `libsqlite3.so.0` are never visited by the pipeline because they are not in the graphics closure. They stay in the bundle, load through the standard search path, and run at the exact versions the developer tested.

??? example "Concrete walkthrough — the same scenario, resolved per-library"

    Revisiting the scenario that broke Approach 4b — the Ubuntu 22.04 bundle on an Ubuntu 24.04 host, with the bundle shipping `libstdc++.so.6` (GCC 11, max GLIBCXX_3.4.29), `libwayland-client.so.0` (1.20), `libxcb.so.1` (1.15), and `libc.so.6` (glibc 2.35). FlatCapsule walks the graphics closure and runs the comparator per library:

    | Library | Host version | Bundle version | Verdict |
    |---|---|---|---|
    | `libstdc++.so.6` | up to GLIBCXX_3.4.32 | up to 3.4.29 | use host |
    | `libwayland-client.so.0` | WAYLAND_CLIENT_1.22 | up to 1.20 | use host |
    | `libc.so.6` | up to GLIBC_2.39 | up to GLIBC_2.35 | use host (triggers matched-pair) |
    | `libdrm.so.2` | newer kernel-paired symbols | older | use host |
    | `libxcb.so.1` | up to XCB_1.13 | up to XCB_1.15 | **use bundle** |

    The libxcb row is the interesting one — it's inside the graphics closure, but the bundle's copy is newer than the host's. AppImage's blanket excludelist would force the host's older xcb here. FlatCapsule asks per library and gets it right.

    The captured directory contains symlinks only for the host-winning entries: `libGL.so.1`, `libstdc++.so.6`, `libwayland-client.so.0`, `libdrm.so.2`, `libc.so.6` (plus the glibc family). `libxcb.so.1` is absent — the bundle's copy stays. `libssl.so.3` and `libsqlite3.so.0` were never visited. At launch, the dynamic linker resolves each lookup:

    | Need | Found in | Result |
    |---|---|---|
    | `libGL.so.1` | captured dir | host's, talks to host kernel |
    | `libstdc++.so.6` | captured dir | host's GCC 13, has GLIBCXX_3.4.32 |
    | `libwayland-client.so.0` | captured dir | host's 1.22, has wl_proxy_marshal_flags |
    | `libxcb.so.1` | bundle (fallthrough) | bundle's 1.15 |
    | `libc.so.6` | captured dir | host's glibc 2.39, paired with bound ld-linux |
    | `libssl.so.3` | bundle (fallthrough) | bundle's pinned 3.2.1, CVE patched |
    | `libsqlite3.so.0` | bundle (fallthrough) | bundle's tested 3.45.0 |

    Compare against Approach 4b: there, LD_LIBRARY_PATH priority made the bundle's `libstdc++.so.6` shadow the host's, and the host's libGL crashed looking for GLIBCXX_3.4.32. Here, the captured directory wins for the libraries the host's libGL actually needs — and falls through to the bundle for everything else.

## Where the model strains

Per-library comparison is not bulletproof. It is a model — the best one available — and like every model, it has edges where the simplified picture meets the messy reality.

**The comparator can mis-pick.** `DT_VERDEF` superset comparison assumes version names are reliably monotonic. They mostly are; they aren't always. Some libraries change which symbol version is the "default" between releases. Some use non-standard versioning with multiple independent ladders. The fallback chain — symbols, then filename — catches most of these, but not all. pressure-vessel maintains a per-library knowledge file with manual overrides for libraries the heuristic gets wrong; FlatCapsule will likely need the same.

**NVIDIA's proprietary stack ships version-suffixed internals.** `libnvidia-glcore.so.535.183.01` and its ~14 siblings must all match the loaded kernel module exactly. The version-suffixed sonames make the filename-based comparator fallback unreliable. The closure walk discovers them as a group because the public NVIDIA libraries declare them as dependencies, but the per-library verdict on the internals is constrained: the group must move together.

**Vulkan ICD manifests name absolute paths.** The Vulkan loader discovers drivers by reading JSON manifests under `/usr/share/vulkan/icd.d/` and `/etc/vulkan/icd.d/`. Each manifest has a `library_path` field that is an absolute host path. FlatCapsule rewrites these to bare basenames, trusting the dynamic linker's search path to resolve them. This works for the captured ICDs. Implicit Vulkan layers — MangoHud, GameMode, Mesa device-select — have their own manifests and their own capture-policy questions.

**Mesa's DRI drivers live outside the standard search path.** `radeonsi_dri.so` and friends are in `/usr/lib/dri` (or `/usr/lib64/dri`, depending on the distribution), loaded by libGL via `dlopen` with a compile-time hardcoded path. The consumer must set `LIBGL_DRIVERS_PATH` explicitly; otherwise libGL finds nothing and falls back to software rendering.

**Bundle binaries with hardcoded RPATH override `LD_LIBRARY_PATH`.** A binary built with `RPATH=$ORIGIN/../lib` searches its own directory before any `LD_LIBRARY_PATH` entries. The consumer must either patchelf the bundle binaries or invoke the dynamic linker with `--inhibit-rpath`.

**The host can be inconsistent with itself.** On Ubuntu 24.04, NVIDIA's `libnvidia-pkcs11.so` needs `libcrypto.so.1.1`, but Ubuntu 24.04 ships only `libcrypto.so.3`. The host's own driver has a broken dependency. FlatCapsule cannot synthesize the missing library; the right behaviour is to detect, warn, and continue without that feature.

**Immutable-host distributions place files outside the FHS.** NixOS, Silverblue, and Bazzite store libraries under `/nix/store` or OSTree-managed paths. The closure walker must follow symlinks into these directories and emit captures that resolve correctly inside the sandbox view.

**32-bit support is a parallel pipeline.** Wine, 32-bit emulators, and 32-bit Steam games need 32-bit graphics libraries captured the same way. Distributions are increasingly slow to ship 32-bit Mesa. FlatCapsule's failure mode when the host has no 32-bit graphics stack — warn and continue, rather than pretending the capture succeeded — needs an explicit story.

Each of these constraints is addressed in the explanation pages: the [comparator chain](../explanation/comparison-pipeline.md) develops the three-step fallback and the filter rules, the [glibc constraint](../explanation/glibc-constraint.md) details the matched-pair invariant and the deferral algorithm, the [Vulkan ICD gap](../explanation/vulkan-icd-gap.md) walks through manifest rewriting, and the [resolver-consumer contract](../explanation/resolver-consumer-contract.md) specifies exactly what the consumer must do with the manifest FlatCapsule emits.

--8<-- "_glossary.md"
