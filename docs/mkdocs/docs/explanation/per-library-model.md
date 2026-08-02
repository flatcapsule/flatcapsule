---
tags:
  - explanation
  - flatcapsule
---

# The per-library model

A sandboxed application sees two filesystems: the host's and the rootfs's. Both contain a `/usr/lib`. When the application calls `eglInitialize`, the dynamic linker must resolve `libEGL.so.1` against one of them. The intuition is to pick a side — host or rootfs — and apply that choice to every library in the process. Both directions fail. This page develops the alternative: the per-library model, where each shared object gets its own verdict.

## Two global switches, two failure modes

The "prefer host" switch appeals to a straightforward model of the world. The user's machine has working GPU drivers. Those drivers link against the user's system libraries. Replace every library the application loads with the host's copy, and the drivers get exactly the libraries they were built against. The model is correct for the GPU driver chain. It is incorrect for the application's own dependencies.

`libwayland-client.so.0` is not part of the GPU stack. It is a client library the application links against to talk to the Wayland compositor. The application was tested against version 0.22.0; a conservative distribution might ship 0.21.5. The host's older `libwayland-client.so.0` does not export `wl_display_connect_v2`, which the application calls in its first frame. The crash is not a GPU driver mismatch — it is a host system library being older than what the application was built against.

The "prefer rootfs" switch has the mirror-image failure. The application's libraries are internally consistent. But the host's `libgallium-25.2.so` — the Mesa driver that talks to the user's AMD GPU — was linked against `libLLVM.so.20.1`, which was linked against `libstdc++.so.6` from GCC 14, which needs a `libc.so.6` that declares `GLIBC_2.40`. If the rootfs ships glibc 2.36, the dynamic linker loads the host's Mesa, follows its `DT_NEEDED` chain to `libc.so.6`, finds the rootfs's older copy, and aborts with `version GLIBC_2.40 not defined` before `main()` runs.

The problem is directional. Libraries the GPU driver depends on must be at least as new as what the host built the driver against. Libraries the application depends on must be at least as new as what the application was tested against. On a real host, these two constraints pull in opposite directions: the host is newer for some libraries, the rootfs is newer for others, and no global switch satisfies both.

## Four outcomes

When the question is asked per library, four answers emerge:

**Host, because the host's copy is newer.** The host's `libc.so.6` from glibc 2.39 declares `GLIBC_2.38` and `GLIBC_2.39`; the rootfs's from glibc 2.36 stops at `GLIBC_2.36`. The GPU driver chain needs `GLIBC_2.38`. The host wins.

**Rootfs, because the rootfs's copy is newer.** The application was tested against `libwayland-client.so.0` version 0.22.0; the host ships 0.21.5. The rootfs's copy exports a superset of the host's symbols. The rootfs wins.

**Host, because the rootfs doesn't ship this library at all.** The host has `libvulkan_radeon.so` for the user's AMD card. The rootfs ships no Vulkan ICDs — they are hardware-specific and not bundled. The host is the only option.

**Host, because a tie defaults to the host.** Both sides export the same symbols, declare the same versions, and carry the same filename version — the libraries are functionally interchangeable. The comparison was requested precisely to bring in the host's stack, so a tie resolves in the host's favour rather than leaving an exact-match library on the host unused.

## What a mixed stack looks like

On a real Mesa-on-Ubuntu-24.04 host with a Debian bookworm rootfs, the comparator chain produces something like this:

| Library | Origin | Reason |
|---|---|---|
| `libc.so.6` | Host | Host glibc 2.39 > rootfs 2.36; GPU driver needs newer symbol versions |
| `libstdc++.so.6` | Host | Host GCC 14 > rootfs GCC 12; `libLLVM` needs newer C++ ABI |
| `libwayland-client.so.0` | Rootfs | Application tested against 0.22.0; host ships 0.21.5 |
| `libssl.so.3` | Rootfs | Rootfs exports three more functions; host copy is a subset |
| `libvulkan_intel.so` | Host | Rootfs doesn't ship Vulkan ICDs |
| `libdrm_intel.so.1` | Host | Host kernel interface pulls in newer libdrm |
| `libm.so.6` | Host | Glibc family member — inherits libc's verdict |
| `libnss_files.so.2` | Host | NSS module captured when libc was captured |

At runtime, the dynamic linker loads the captured `libEGL.so.1` (host) first — it sits on `LD_LIBRARY_PATH`. The loader follows `DT_NEEDED` references through `LD_LIBRARY_PATH` to the captured libraries, falling back to the rootfs's standard search paths when a library was not captured. Every library finds its own dependencies at versions at least as new as what it was built against.

--8<-- "_glossary.md"
