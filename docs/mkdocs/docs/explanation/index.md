---
tags:
  - explanation
  - flatcapsule
---

# Overview

A self-contained Linux application bundles its own filesystem: binaries under `/usr/bin`, configuration under `/etc`, libraries under `/usr/lib`. This works for almost every library. It fails for GPU drivers, and the failure is not a bug in the bundling — it is a structural mismatch between how GPU drivers work and what bundling can provide.

These pages develop the mental model behind FlatCapsule. They do not describe the pipeline phase by phase (that is the [Architecture](../architecture/packages.md) section). They explain *why* the pipeline is shaped the way it is: what problem each piece solves, what alternatives were considered, and how the pieces fit together.

## The problem

A GPU driver has two halves that must match. The **kernel-side driver** ships with the user's distribution; the **userspace driver** — Mesa, the NVIDIA proprietary stack — links against it. An application bundle cannot ship a kernel driver (that requires root and a kernel rebuild), so it cannot ship a matching userspace driver either. The application *must* use the host's userspace driver.

But a userspace driver is not one library. `libEGL.so.1` depends on `libGLdispatch.so.0`, which depends on `libgallium-25.2.so`, which depends on `libLLVM.so.20.1`, which depends on `libstdc++.so.6`, which depends on `libc.so.6`. Each library in that chain was built against the host's copies of the libraries below it. The rootfs has its own copies — some older, some newer. Loading the host's GPU userspace against the rootfs's system libraries crashes the process with `version GLIBC_2.40 not defined` before it draws a frame.

Audio drivers have the same structure with an additional twist: the sound server's plugin layers are loaded by `dlopen` at runtime from paths that appear in no ELF dependency chain, so walking `DT_NEEDED` never finds them.

## The core insight

The question *"which side should we use?"* has four answers, not two. A global switch — "use host for everything" or "use rootfs for everything" — fails in both directions. The host's libraries are newer for some things (the GPU driver's own chain) and older for others (the application's tested dependencies). The rootfs's libraries have the reverse profile.

The correct answer is per-library: compare each library individually, pick whichever side has the newer public ABI. The result is a mixed-origin stack where the host's `libc.so.6` loads alongside the rootfs's `libwayland-client.so.0`, and every library finds its own dependencies at versions at least as new as what it was built against.

## How these pages are organized

The pipeline runs in seven phases: CLI parsing, seed assembly, closure walking, per-library comparison and capture, ICD rewriting, audio post-processing, and manifest emission. Each page develops the *why* behind one phase. They follow the pipeline order, though the per-library model — the central insight the whole pipeline is built around — is developed in the fourth phase and is the page to read first if you are new to FlatCapsule.

1. **[The seed list](seed-assembly.md)** — how FlatCapsule knows which libraries to consider. The three GPU groups and three audio groups, why dlopen-loaded libraries need explicit seeding, and why the silent-skip pattern makes the list additive across vendors.

2. **[Discovering the closure](discovering-the-closure.md)** — how the walker turns entry-point sonames into the full dependency set. The BFS traversal, the visited-set cycle break, and why breadth-first is the right discovery strategy.

3. **[The per-library model](per-library-model.md)** — why global switches fail, what a mixed-origin stack actually looks like, and why per-library comparison is the irreducible core of the algorithm.

4. **[The comparison pipeline](comparison-pipeline.md)** — how FlatCapsule decides which side wins for each library. The three comparator chain, the filter rules for glibc and libcrypt, and why no single signal works for every library.

5. **[The glibc constraint](glibc-constraint.md)** — the one place where per-library comparison must be suspended. The GLIBC_PRIVATE contract, why glibc is a matched set, how deferral preserves the invariant, and why NSS modules get special treatment.

6. **[The Vulkan ICD gap](vulkan-icd-gap.md)** — a class of libraries that LD_LIBRARY_PATH cannot reach. Why `dlopen` of absolute paths bypasses the search path, how ICD manifest rewriting closes the gap, and why basename rewriting is the consumer-agnostic solution.

7. **[The resolver-consumer contract](resolver-consumer-contract.md)** — what FlatCapsule produces and why it does not launch the application. The manifest as a decision record, the symlink directory as the authoritative capture list, and why splitting resolver from consumer enables build-time, install-time, and first-launch generation schedules.

--8<-- "_glossary.md"
