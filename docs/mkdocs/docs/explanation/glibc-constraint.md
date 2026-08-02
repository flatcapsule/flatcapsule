---
tags:
  - explanation
  - flatcapsule
---

# The glibc constraint

The per-library model gives every shared object an independent verdict. For most libraries, this is correct — `libwayland-client.so.0` and `libvulkan_intel.so` have no runtime relationship, and capturing one from the host while leaving the other on the rootfs works because the dynamic linker loads them independently.

Glibc is not one library. It is a matched set of about fifteen shared objects — `libc.so.6`, `libpthread.so.0`, `libdl.so.2`, `libm.so.6`, `libresolv.so.2`, `librt.so.1`, `libutil.so.1`, and others — that ship from the same source release and cooperate through private symbols. The per-library model, applied naively to glibc-family members, produces a configuration that crashes the process before `main()` runs. This page explains why, and how FlatCapsule's capture phase suspends per-library comparison for these fifteen libraries to preserve the invariant.

## The GLIBC_PRIVATE contract

ld-linux and `libc.so.6` are compiled together from the same source tree. They communicate through symbols versioned as `GLIBC_PRIVATE`: `__libc_dlopen_mode`, `__libc_stack_end`, the thread-local-storage machinery that underpins `errno` and `pthread_getspecific`. These symbols are not part of glibc's public ABI. Their signatures, semantics, and even existence change between glibc releases.

The other libraries in the glibc family — `libpthread.so.0`, `libdl.so.2`, `libm.so.6`, `libresolv.so.2`, and the rest — are compiled from the same source tree and also call into `libc.so.6` through `GLIBC_PRIVATE` symbols. The full family is one matched set: every release of glibc ships all of them together, built against the same internal interfaces.

The consequence for FlatCapsule is direct. If the comparator chain gives `libc.so.6` and `libpthread.so.0` independent verdicts — host's libc from glibc 2.39, rootfs's libpthread from glibc 2.36 — then at startup the host's libc calls `__libc_pthread_init@GLIBC_PRIVATE` in libpthread, expecting the signature from glibc 2.39. The rootfs's libpthread either does not export the symbol at all or exports it with a different signature. The dynamic linker resolves the reference and crashes with an undefined-symbol error — before any application code runs, before any GPU driver loads, before anything the user could debug with normal tools.

## Deferral: inheriting libc's verdict

FlatCapsule's capture phase runs in three passes. The first pass classifies every library in the closure, but when it encounters a glibc-family member that is not `libc.so.6` itself, it defers the entry. `libc.so.6` is classified normally — the comparator chain runs, the verdict is recorded. The deferred entries sit in a separate list.

The second pass drains the deferred list and applies `libc.so.6`'s verdict to every deferred member uniformly. If libc was captured from the host, every glibc-family library is captured from the host. If libc stayed on the rootfs, every glibc-family library stays. There is no per-member comparison; the verdict is inherited.

This preserves the matched-set invariant in both directions. The host's libc and the host's libpthread come from the same glibc release, so their `GLIBC_PRIVATE` interfaces match. The rootfs's libc and the rootfs's libpthread come from the rootfs's glibc release and match in the same way. The combination that would crash — host libc with rootfs libpthread — never occurs.

The family list is hardcoded to match the set of shared objects glibc's build system produces: `libc.so.6`, `libBrokenLocale.so.1`, `libanl.so.1`, `libcidn.so.1`, `libdl.so.2`, `libm.so.6`, `libmemusage.so`, `libmvec.so.1`, `libnsl.so.1`, `libpcprofile.so`, `libpthread.so.0`, `libresolv.so.2`, `librt.so.1`, `libthread_db.so.1`, `libutil.so.1`. This is the same list pressure-vessel's `capsule-capture-libs` uses. Since glibc 2.34, several of these have been merged into `libc.so.6` itself for new binaries, but they remain as separate files for backward compatibility with older binaries that still reference them by `DT_NEEDED`.

## The ld-linux pairing

ld-linux and `libc.so.6` form the tightest pair in the family. The kernel reads ld-linux's path from the application binary's `PT_INTERP` header and runs it before any user-mode code. ld-linux then calls into `libc.so.6` through `GLIBC_PRIVATE` symbols for early startup: setting up the thread pointer, initializing the dynamic TLS block, registering the vDSO.

If `libc.so.6` was captured from the host, ld-linux must also come from the host. The matched-pair invariant applies to the loader-libc pair exactly as it applies to libc and libpthread. The host's ld-linux knows the host's libc's private interfaces; the rootfs's ld-linux knows the rootfs's libc's interfaces. Pairing the host's libc with the rootfs's ld-linux produces the same undefined-symbol crash at startup.

FlatCapsule handles the ld-linux override through the manifest rather than the captured-libraries directory, because ld-linux is not loaded through `LD_LIBRARY_PATH` — the kernel reads it through `PT_INTERP` before `LD_LIBRARY_PATH` is consulted. When libc was captured, the per-architecture manifest entry carries a non-null `path_file_ld_linux_override` containing the host's real ld-linux path. The consumer bind-mounts this file over the rootfs's PT_INTERP destination before `execve`. The kernel reads `PT_INTERP`, follows the rootfs's symlink chain, opens what it believes is the rootfs's ld-linux, and gets the host's instead. ld-linux runs, finds the host's libc through `LD_LIBRARY_PATH`, and the private interfaces match.

When libc was not captured, `path_file_ld_linux_override` is null. The consumer emits no override bind; the rootfs's own ld-linux runs, paired with the rootfs's own libc, and the matched set is preserved in the other direction.

## NSS modules: the third pass

After the glibc-family verdicts are settled, one more class of libraries needs handling. The Name Service Switch modules — `libnss_files.so.2`, `libnss_dns.so.2`, `libnss_compat.so.2`, `libnss_systemd.so.2`, `libidn2.so.0` — are loaded by libc at runtime through `dlopen`, configured by `/etc/nsswitch.conf`. They do not appear in any `DT_NEEDED` chain, so the walker never reaches them.

These modules call `__nss_*` functions in libc that use `GLIBC_PRIVATE` interfaces. When libc was captured from the host, the host's NSS modules must be captured alongside it, or the host's libc will `dlopen` the rootfs's NSS modules and crash on the private-symbol mismatch.

The third capture pass handles this. It resolves each NSS-module SONAME on the host filesystem and emits a symlink. No comparison is run — NSS modules carry no meaningful versioning metadata, and the capture decision is binary: if libc was captured, capture them unconditionally. If libc stayed on the rootfs, leave them; the rootfs's NSS modules match the rootfs's libc.

--8<-- "_glossary.md"
