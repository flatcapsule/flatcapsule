---
tags:
  - explanation
  - flatcapsule
---

# The resolver-consumer contract

FlatCapsule exits after writing its output directory. On disk sit three artefacts: a per-architecture directory of symlinks pointing at host libraries through a sandbox-side prefix (`/run/host`), a rewritten Vulkan ICD directory, and a `manifest.json`. A program must read the manifest, construct a sandbox, apply binds, and `execve` the application.

That program is the consumer. FlatCapsule does not include one. This page explains the contract between the two: what FlatCapsule produces, what the consumer must do with it.

## The output as decision record

FlatCapsule's output is declarative. It records what was decided — which libraries to capture, which ld-linux to use, which ICD directory to bind — but says nothing about how to apply those decisions. The symlink directory is the authoritative record of what was captured: each symlink's basename is a captured SONAME, and its target is the host file the consumer must make visible inside the sandbox.

The manifest carries everything the consumer needs that is not already encoded in the symlinks. Per-architecture metadata: the tuple identifying the architecture, the relative path to the captured-libraries directory, the ld-linux override path (non-null exactly when libc was captured), the PT_INTERP path and its aliases, the canonical real-file destination the consumer must bind over. The Vulkan ICD directory path, or empty string — signalling that no host ICD pointed at a captured driver, so the consumer leaves the rootfs's own ICD directory in place. Audio fields, populated only when the audio pipeline ran.

## What the consumer does

The consumer performs three bind operations, each addressing a separate dependency in FlatCapsule's output.

**Bind the host filesystem at `/run/host`.** Every captured symlink's target starts with this prefix. Without the bind, every symlink is dangling. The bind is read-only; nothing writes through `/run/host`. One bind, regardless of how many libraries were captured — the host filesystem appears at `/run/host` once, and every captured symlink resolves through it.

**Bind the captured-libraries directory and set `LD_LIBRARY_PATH`.** The consumer binds the captured-libraries directory at a sandbox-side path of its choosing (the manifest gives `path_dir_lib`, the relative source; the destination is consumer policy) and prepends that path to `LD_LIBRARY_PATH`. The application's dynamic linker finds captured libraries first, falling back to the rootfs's standard paths for libraries that were not captured.

**Bind ld-linux when libc was captured.** If `path_file_ld_linux_override` is non-null, the consumer bind-mounts the host's ld-linux over the rootfs's PT_INTERP destination. The bind source is an outer-namespace path — no `/run/host` prefix — because sandbox tools resolve bind sources before any other binds take effect. The bind destination is the canonical real-file path the rootfs's PT_INTERP symlink chain resolves to, because bwrap cannot bind onto a destination whose parent is itself a symlink.

If the manifest carries Vulkan ICD or audio fields, the consumer adds the corresponding binds — the rewritten ICD directory at `/etc/vulkan/icd.d/`, the alsa.conf.d redirect, the plugin directories, the mirrored data trees.

--8<-- "_glossary.md"
