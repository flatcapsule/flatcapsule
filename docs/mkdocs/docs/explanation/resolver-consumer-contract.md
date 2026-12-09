---
tags:
  - explanation
  - flatcapsule
---

# The resolver-consumer contract

FlatCapsule exits after writing its output directory. That directory holds a per-architecture directory of symlinks pointing at host libraries through a sandbox-side prefix (`/run/host`), a rewritten Vulkan ICD directory, and a `manifest.json`. A program must read the manifest and construct a sandbox before applying binds and running `execve` on the application.

The consumer provides that program. FlatCapsule does not include one. This page explains the contract between the two: what FlatCapsule produces, what the consumer must do with it.

## The output as decision record

FlatCapsule's output stays declarative. It records each decision (which libraries to capture, which ld-linux to use, which ICD directory to bind) but says nothing about how to apply those decisions. The symlink directory provides the authoritative record of what went into the capture: each symlink's basename names a captured SONAME, and its target points at the host file the consumer must make visible inside the sandbox.

The manifest carries everything the consumer needs that the symlinks do not already encode. Per-architecture metadata covers the tuple identifying the architecture, the relative path to the captured-libraries directory, the ld-linux override path (non-null when libc came from the host), the PT_INTERP path and its aliases, and the canonical real-file destination the consumer must bind over. The Vulkan ICD directory path (or an empty string) signals that no host ICD pointed at a captured driver, so the consumer leaves the rootfs's own ICD directory in place. Audio fields appear when the audio pipeline ran.

## What the consumer does

The consumer performs three bind operations, each addressing a separate dependency in FlatCapsule's output.

**Bind the host filesystem at `/run/host`.** Every captured symlink's target starts with this prefix. Without the bind, each symlink dangles. The bind allows no writes, so nothing writes through `/run/host`. One bind covers any number of captured libraries: the host filesystem appears at `/run/host` once, and every captured symlink resolves through it.

**Bind the captured-libraries directory and set `LD_LIBRARY_PATH`.** The consumer binds the captured-libraries directory at a sandbox-side path of its choosing. The manifest gives `path_dir_lib`, the relative source, while the destination falls to consumer policy. The consumer then prepends that path to `LD_LIBRARY_PATH`. The application's runtime linker finds captured libraries first, falling back to the rootfs's standard paths for libraries outside the capture.

**Bind ld-linux when libc came from the host.** If `path_file_ld_linux_override` holds a non-null value, the consumer bind-mounts the host's ld-linux over the rootfs's PT_INTERP destination. The bind source takes an outer-namespace path with no `/run/host` prefix, because sandbox tools resolve bind sources before any other binds take effect. The bind destination holds the canonical real-file path the rootfs's PT_INTERP symlink chain resolves to, because bwrap cannot bind onto a destination whose parent resolves as a symlink.

If the manifest carries Vulkan ICD or audio fields, the consumer adds the corresponding binds, including the rewritten ICD directory at `/etc/vulkan/icd.d/`, the alsa.conf.d redirect, the plugin directories, and the mirrored data trees.

<!-- vale off -->
--8<-- "_glossary.md"
<!-- vale on -->
