---
tags:
  - explanation
  - flatcapsule
---

# The Vulkan ICD gap

The captured-libraries directory sits on disk. `libvulkan.so.1` sits there, captured from the host, and `LD_LIBRARY_PATH` points at the directory. The application calls `vkCreateInstance`. The runtime linker resolves `libvulkan.so.1` through `LD_LIBRARY_PATH` and the host's Vulkan loader runs.

The loader's first job comes down to finding a vendor-specific driver (an ICD) and calling `dlopen` on it. The ICDs sit in the captured-libraries directory too: `libvulkan_intel.so`, `libvulkan_radeon.so`, the NVIDIA ICD. The captured symlinks point at the host's real files via `/run/host`. Everything needed sits in place, except the loader does not find ICDs through `LD_LIBRARY_PATH`.

This page explains the gap, why it exists, and how FlatCapsule closes it.

## How the Vulkan loader finds drivers

The Vulkan loader discovers ICDs through JSON manifest files under `/etc/vulkan/icd.d/` and `/usr/share/vulkan/icd.d/`. Each manifest declares the path to the ICD library:

```json
{
  "ICD": {
    "library_path": "/usr/lib/x86_64-linux-gnu/libvulkan_intel.so",
    "api_version": "1.3.275"
  }
}
```

`library_path` holds an absolute path. The loader extracts it from the JSON and passes it directly to `dlopen`. `dlopen` of an absolute path does not consult `LD_LIBRARY_PATH`, `RPATH`, `RUNPATH`, or `ld.so.cache`. It opens the file itself. The captured symlink at the same basename in the captured-libraries directory never enters the lookup.

Inside the sandbox, the absolute path `/usr/lib/x86_64-linux-gnu/libvulkan_intel.so` points at the rootfs's copy of that file, which most rootfs images lack. ICDs tie to specific hardware and seldom enter a bundle. The loader fails to find any ICD, and the application reports zero Vulkan physical devices.

This pattern extends beyond Vulkan. Any library loaded by `dlopen` with an absolute path bypasses the runtime linker's search path. Vulkan ICDs matter because every Vulkan-capable host has at least one ICD manifest, and Vulkan needs that gap closed to work at all.

## Rewriting the manifest

The fix replaces `library_path` with the bare basename of the target library:

```json
{
  "ICD": {
    "library_path": "libvulkan_intel.so",
    "api_version": "1.3.275"
  }
}
```

A relative path carries no leading slash. When the loader passes `"libvulkan_intel.so"` to `dlopen`, the runtime linker treats it as a relative lookup. It consults the caller's `RPATH`/`RUNPATH`, then `LD_LIBRARY_PATH`, then `ld.so.cache`, then the standard directories. `LD_LIBRARY_PATH` includes the captured-libraries directory, so the captured symlink at `libvulkan_intel.so` turns up. The symlink target resolves through `/run/host`, and the host's real ICD loads.

The other fields in the manifest (`api_version`, platform metadata, layer interface declarations) come through unchanged. The rewriter transforms a single field because that field alone encodes an assumption about the filesystem layout that the sandbox violates.

## When the rewriter skips a manifest

A rewritten manifest helps when the relative `dlopen("libvulkan_X.so")` it produces finds the driver on `LD_LIBRARY_PATH`, and the captured-libraries directory contains that file when the driver came from the host, meaning the host's copy won its comparison. The rewriter reissues a manifest when a captured symlink with its basename exists, and emits nothing for the rest. A driver can go uncaptured for two reasons. Both cases call for skipping the rewrite, though the reason differs.

First, the driver appears on both sides, and the rootfs's copy won. The host's copy never entered the capture, so no symlink for it sits in the captured-libraries directory. Rewriting the host's manifest would change nothing, because the relative lookup moves straight past the missing captured copy to the rootfs's own:

```
captured-libs/   no libvulkan_X.so          (host's copy wasn't captured)
rootfs           /usr/lib/…/libvulkan_X.so  (present)

if rewritten:  dlopen("libvulkan_X.so")  →  LD_LIBRARY_PATH: miss  →  standard dirs: rootfs's copy
if skipped:    rootfs's own manifest      →  dlopen("/usr/lib/…/libvulkan_X.so"): rootfs's copy
```

Both paths reach the same rootfs file, because the rootfs already provides a manifest naming its own driver. The rewrite adds pure redundancy, so the rewriter skips it.

Second, the host lacks the driver entirely. A manifest lingers under `/etc/vulkan/icd.d/` while its library has disappeared, so a host running NVIDIA drivers alone still carries a Mesa manifest from a package it no longer has installed. Nothing enters the capture, and the rootfs bundles no ICDs of its own, so the basename resolves on neither side:

```
captured-libs/   no libvulkan_X.so
rootfs           no libvulkan_X.so          (no ICDs bundled)

if rewritten:  dlopen("libvulkan_X.so")  →  LD_LIBRARY_PATH: miss  →  standard dirs: miss  →  dlopen fails
if skipped:    no manifest emitted        →  the loader never looks for this driver
```

Rewriting here does more harm than good. It would hand the loader a basename that resolves nowhere. It would also turn a harmless leftover file into a hard `dlopen` failure that FlatCapsule itself introduced. Skipping leaves the stale manifest with no effect inside the sandbox, the same as outside. The result improves.

<!-- vale off -->
--8<-- "_glossary.md"
<!-- vale on -->
