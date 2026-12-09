---
tags:
  - explanation
  - flatcapsule
---

# The per-library model

A sandboxed application sees two filesystems: the host's and the rootfs's. Both contain a `/usr/lib`. When the application calls `eglInitialize`, the runtime linker must resolve `libEGL.so.1` against one of them. The intuition says to pick a side (host or rootfs) and apply that choice to every library in the process. Both directions fail. This page develops the alternative: the per-library model where each shared object gets its own verdict.

## Global switches and failure modes

The "prefer host" switch appeals to a straightforward model of the world. The user's machine has working GPU drivers. Those drivers link against the user's system libraries. Replace every library the application loads with the host's copy, and the drivers get the same libraries they built against. The model holds for the GPU driver chain. It fails for the application's own dependencies.

`libwayland-client.so.0` falls outside the GPU stack. The application links against this client library to talk to the Wayland compositor. Testing covered version 0.22.0, while a conservative distribution might provide 0.21.5. The host's older `libwayland-client.so.0` does not export `wl_display_connect_v2`, which the application calls in its first frame. The crash does not come from a GPU driver mismatch. It comes from a host system library older than what the application built against.

The "prefer rootfs" switch has the mirror-image failure. The application's libraries stay internally consistent. But the host's `libgallium-25.2.so` (the Mesa driver that talks to the user's AMD GPU) links against `libLLVM.so.20.1`, which links against `libstdc++.so.6` from GCC 14, which needs a `libc.so.6` that declares `GLIBC_2.40`. If the rootfs provides glibc 2.36, the runtime linker loads the host's Mesa and follows its `DT_NEEDED` chain to `libc.so.6`. There it finds the rootfs's older copy and aborts with `version GLIBC_2.40 not defined` before `main()` runs.

The problem runs in a direction. Libraries the GPU driver depends on must match or exceed what the host built the driver against. Libraries the application depends on must match or exceed what the application's testing covered. On a real host, these two constraints pull in opposite directions. Some libraries run newer on the host and others run newer on the rootfs. No global switch satisfies both.

## Four outcomes

When the question comes per library, four answers emerge:

**Host, because the host's copy holds newer versions.** The host's `libc.so.6` from glibc 2.39 declares `GLIBC_2.38` and `GLIBC_2.39`. The rootfs's from glibc 2.36 stops at `GLIBC_2.36`. The GPU driver chain needs `GLIBC_2.38`. The host wins.

**Rootfs, because the rootfs's copy holds newer versions.** Testing covered `libwayland-client.so.0` version 0.22.0, while the host provides 0.21.5. The rootfs's copy exports a superset of the host's symbols. The rootfs wins.

**Host, because the rootfs lacks this library entirely.** The host has `libvulkan_radeon.so` for the user's AMD card. The rootfs provides no Vulkan ICDs, since they tie to specific hardware and never enter the bundle. The host remains the sole option.

**Host, because a tie goes to the host.** Both sides export the same symbols and declare the same versions. Both carry the same filename version, so the libraries work interchangeably. The user requested the comparison to bring in the host's stack, so a tie resolves in the host's favour rather than leaving an exact-match library on the host unused.

## What a mixed stack looks like

On a real Mesa-on-Ubuntu-24.04 host with a Debian bookworm rootfs, the comparator chain produces something like this:

| Library | Origin | Reason |
|---|---|---|
| `libc.so.6` | Host | Host glibc 2.39 > rootfs 2.36; GPU driver needs newer symbol versions |
| `libstdc++.so.6` | Host | Host GCC 14 > rootfs GCC 12; `libLLVM` needs newer C++ ABI |
| `libwayland-client.so.0` | Rootfs | Application tested against 0.22.0. Host provides 0.21.5 |
| `libssl.so.3` | Rootfs | Rootfs exports three more functions. Host exports fewer |
| `libvulkan_intel.so` | Host | Rootfs bundles no Vulkan ICDs |
| `libdrm_intel.so.1` | Host | Host kernel interface pulls in newer libdrm |
| `libm.so.6` | Host | Glibc family member, inherits libc's verdict |
| `libnss_files.so.2` | Host | NSS module captured when libc came from the host |

At runtime, the runtime linker loads the captured `libEGL.so.1` (host) first, because that file sits on `LD_LIBRARY_PATH`. The loader follows `DT_NEEDED` references through `LD_LIBRARY_PATH` to the captured libraries, falling back to the rootfs's standard search paths when the capture skipped a library. Every library finds its own dependencies at versions at least as new as what it built against.

<!-- vale off -->
--8<-- "_glossary.md"
<!-- vale on -->
