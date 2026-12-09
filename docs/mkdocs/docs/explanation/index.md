---
tags:
  - explanation
  - flatcapsule
---

# Overview

A self-contained Linux application bundles its own filesystem, with binaries under `/usr/bin`, configuration under `/etc`, and libraries under `/usr/lib`. This works for almost every library. It fails for GPU drivers, and the failure does not come from a bug in the bundling. It comes from a structural mismatch between how GPU drivers work and what bundling can provide.

These pages develop the mental model behind FlatCapsule. They do not describe the pipeline phase by phase (the [Architecture](../architecture/packages.md) section does that). Instead they explain *why* the pipeline takes this shape. Each page covers the problem its piece solves and the alternatives it weighed. It then shows how the pieces fit together.

## The problem

A GPU driver has two halves that must match. The **kernel-side driver** arrives with the user's distribution, while the **userspace driver** (Mesa, the NVIDIA proprietary stack) links against it. An application bundle cannot carry a kernel driver (that requires root and a kernel rebuild), so it cannot carry a matching userspace driver either. The application *must* use the host's userspace driver.

But a userspace driver does not form one library. `libEGL.so.1` depends on `libGLdispatch.so.0`, which depends on `libgallium-25.2.so`, which depends on `libLLVM.so.20.1`, which depends on `libstdc++.so.6`, which depends on `libc.so.6`. Each library in that chain links against the host's copies of the libraries below it. The rootfs has its own copies, some older and some newer. Loading the host's GPU userspace against the rootfs's system libraries crashes the process with `version GLIBC_2.40 not defined` before it draws a frame.

Audio drivers share the same structure, with one more twist: `dlopen` loads the sound server's plugin layers at runtime from paths that appear in no ELF dependency chain, so walking `DT_NEEDED` never finds them.

## The core insight

The question *"which side should we use?"* has four answers, not two. A global switch such as "use host for everything" or "use rootfs for everything" fails in both directions. The host's libraries run newer for some parts (the GPU driver's own chain) and older for others (the application's tested dependencies). The rootfs's libraries carry the reverse profile.

The correct answer works per library: compare each library individually and pick whichever side has the newer public ABI. The result becomes a mixed-origin stack where the host's `libc.so.6` loads alongside the rootfs's `libwayland-client.so.0`, and every library finds its own dependencies at versions at least as new as what it built against.

## How this section organizes the pages

The pipeline runs in seven phases. These cover CLI parsing, seed assembly, closure walking, per-library comparison and capture, ICD rewriting, audio post-processing, and manifest emission. Each page develops the *why* behind one phase. They follow the pipeline order, though the per-library model (the central insight the whole pipeline builds around) arrives in the fourth phase. Readers new to FlatCapsule should read that page first.

1. **[The seed list](seed-assembly.md)** explains how FlatCapsule knows which libraries to consider. It covers the three GPU groups and three audio groups, and explains why dlopen-loaded libraries need explicit seeding and why the silent-skip pattern makes the list additive across vendors.

2. **[Discovering the closure](discovering-the-closure.md)**: how the walker turns entry-point sonames into the full dependency set. It covers the BFS traversal and the visited-set cycle break, and explains why breadth-first makes the right discovery strategy.

3. **[The per-library model](per-library-model.md)**. This page explains why global switches fail and what a mixed-origin stack actually looks like. It then shows why per-library comparison forms the irreducible core of the algorithm.

4. **[The comparison pipeline](comparison-pipeline.md)** explains how FlatCapsule decides which side wins for each library. It covers the comparator chain and the filter rules for glibc and libcrypt, and explains why no single signal works for every library.

5. **[The glibc constraint](glibc-constraint.md)** identifies the single place where per-library comparison must stop. It covers the GLIBC_PRIVATE contract and why glibc forms a matched set, then how deferral preserves the invariant and why NSS modules get special treatment.

6. **[The Vulkan ICD gap](vulkan-icd-gap.md)** covers a class of libraries that LD_LIBRARY_PATH cannot reach. It explains why `dlopen` of absolute paths bypasses the search path and how ICD manifest rewriting closes the gap. It then shows why basename rewriting makes the consumer-agnostic solution.

7. **[The resolver-consumer contract](resolver-consumer-contract.md)** explains what FlatCapsule produces and why it does not launch the application. It covers the manifest as a decision record and the symlink directory as the authoritative capture list. It then explains why splitting resolver from consumer enables build-time, install-time, and first-launch generation schedules.

<!-- vale off -->
--8<-- "_glossary.md"
<!-- vale on -->
