---
tags:
  - explanation
  - flatcapsule
---

# The Vulkan ICD gap

The captured-libraries directory is on disk. `libvulkan.so.1` is there, captured from the host, and `LD_LIBRARY_PATH` points at the directory. The application calls `vkCreateInstance`. The dynamic linker resolves `libvulkan.so.1` through `LD_LIBRARY_PATH` and the host's Vulkan loader runs.

The loader's first job is to find a vendor-specific driver — an ICD — and `dlopen` it. The ICDs are in the captured-libraries directory too: `libvulkan_intel.so`, `libvulkan_radeon.so`, the NVIDIA ICD. The captured symlinks point at the host's real files via `/run/host`. Everything needed is in place — except the loader does not find ICDs through `LD_LIBRARY_PATH`.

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

`library_path` is absolute. The loader extracts it from the JSON and passes it directly to `dlopen`. `dlopen` of an absolute path does not consult `LD_LIBRARY_PATH`, `RPATH`, `RUNPATH`, or `ld.so.cache` — it opens exactly the named file. The captured symlink at the same basename in the captured-libraries directory is bypassed entirely.

Inside the sandbox, the absolute path `/usr/lib/x86_64-linux-gnu/libvulkan_intel.so` points at the rootfs's copy of that file — which, on most rootfs images, does not exist. ICDs are hardware-specific and not normally bundled. The loader fails to find any ICD, and the application reports zero Vulkan physical devices.

This pattern is not unique to Vulkan. Any library loaded by `dlopen` with an absolute path bypasses the dynamic linker's search path. What makes Vulkan ICDs load-bearing is that every Vulkan-capable host has at least one ICD manifest, and the gap must be closed for Vulkan to work at all.

## Rewriting the manifest

The fix is to replace `library_path` with the bare basename of the target library:

```json
{
  "ICD": {
    "library_path": "libvulkan_intel.so",
    "api_version": "1.3.275"
  }
}
```

A relative path — no leading slash. When the loader passes `"libvulkan_intel.so"` to `dlopen`, the dynamic linker treats it as a relative lookup: it consults the caller's `RPATH`/`RUNPATH`, then `LD_LIBRARY_PATH`, then `ld.so.cache`, then the standard directories. `LD_LIBRARY_PATH` includes the captured-libraries directory; the captured symlink at `libvulkan_intel.so` is found; the symlink target resolves through `/run/host`; the host's real ICD loads.

The other fields in the manifest — `api_version`, platform metadata, layer interface declarations — are copied unchanged. The rewriter transforms a single field because only that field encodes an assumption about the filesystem layout that the sandbox violates.

## When rewriting is skipped

A rewritten manifest only helps if the relative `dlopen("libvulkan_X.so")` it produces finds the driver on `LD_LIBRARY_PATH`, and the captured-libraries directory holds that file only when the driver was captured — that is, when the host's copy won its comparison. So the rewriter reissues a manifest only when a captured symlink with its basename exists, and emits nothing for the rest. A driver can go uncaptured for two reasons, and skipping the rewrite is right for both — but the reason differs.

The first: the driver is present on both sides and the rootfs's copy won, so the host's copy was never captured and no symlink for it sits in the captured-libraries directory. Rewriting the host's manifest would change nothing, because the relative lookup falls straight past the missing captured copy to the rootfs's own:

```
captured-libs/   no libvulkan_X.so          (host's copy wasn't captured)
rootfs           /usr/lib/…/libvulkan_X.so  (present)

if rewritten:  dlopen("libvulkan_X.so")  →  LD_LIBRARY_PATH: miss  →  standard dirs: rootfs's copy
if skipped:    rootfs's own manifest      →  dlopen("/usr/lib/…/libvulkan_X.so"): rootfs's copy
```

Both paths reach the same rootfs file — the rootfs already ships a manifest naming its own driver — so the rewrite is pure redundancy and is skipped.

The second: the host does not have the driver at all. A manifest lingers under `/etc/vulkan/icd.d/` while its library is gone — an NVIDIA-only host still carrying a Mesa manifest from a package it no longer has installed. Nothing is captured, and the rootfs bundles no ICDs of its own, so the basename resolves on neither side:

```
captured-libs/   no libvulkan_X.so
rootfs           no libvulkan_X.so          (no ICDs bundled)

if rewritten:  dlopen("libvulkan_X.so")  →  LD_LIBRARY_PATH: miss  →  standard dirs: miss  →  dlopen fails
if skipped:    no manifest emitted        →  the loader never looks for this driver
```

Here rewriting is not merely useless but harmful: it would hand the loader a basename that resolves nowhere, turning a harmless leftover file into a hard `dlopen` failure that FlatCapsule itself introduced. Skipping leaves the stale manifest with no effect inside the sandbox, exactly as it had none outside — a strict improvement.

--8<-- "_glossary.md"
