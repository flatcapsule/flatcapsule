# FlatCapsule

Bring host-native GPU acceleration and sound to any self-contained Linux bundle.

A self-contained Linux application bundles everything it needs (executable, libraries, configuration, resources) as a single package that runs the same way on every distribution. The approach works for almost every library the application depends on. It breaks for the GPU driver, because that driver has two halves that need to stay in sync. The half that lives in the kernel comes with the user's distribution, and the bundle cannot include it. The half that lives in userspace (Mesa, the NVIDIA proprietary stack) must match the kernel half to function, so the application has to use the host's copy.

FlatCapsule solves this by deciding per library which side's copy to use. It walks the host's GPU stack to discover every library the driver needs. It compares each one against the matching copy in the application's bundled filesystem and picks whichever side has the newer public interface. The result offers a mixed-origin stack where the host's drivers load alongside the application's own libraries. Every dependency finds a version at least as new as its build needed, and the application runs without trouble.

The sections below organise the documentation by intent: the [Diátaxis](https://diataxis.fr/) modes (Tutorials, How-To Guides, Reference, Explanation), plus an Architecture section on FlatCapsule's internal design. Each has a different purpose, so pick the one that matches what you need right now.

## Tutorials

Hands-on lessons for newcomers.

- [Run vkcube in a driverless rootfs](tutorial/run-vkcube.md). Build a Debian rootfs running vkcube with FlatCapsule
- [Run Firefox in a soundless rootfs](tutorial/run-firefox.md). Build a Debian rootfs running Firefox with host audio via FlatCapsule

## Reference

Tables, flags, and other reference material.

- [CLI](reference/cli.md). The reference to the tool's command-line.

## Explanation

Why FlatCapsule works the way it does.

- [Overview](explanation/index.md). An overview of the problem.
- [The seed list](explanation/seed-assembly.md). How the walk chooses and assembles the entry-point sonames.
- [Discovering the closure](explanation/discovering-the-closure.md). How FlatCapsule builds the closure of libraries.
- [The per-library model](explanation/per-library-model.md). The capture model of FlatCapsule.
- [The comparison pipeline](explanation/comparison-pipeline.md). The comparators that decide, per library, which side holds the newer copy.
- [The glibc constraint](explanation/glibc-constraint.md). Why glibc forms a matched set, and how deferral preserves the invariant.
- [The Vulkan ICD gap](explanation/vulkan-icd-gap.md). How libraries loaded by absolute path bypass the search path, and how rewriting closes the gap.
- [The resolver-consumer contract](explanation/resolver-consumer-contract.md). The contract between the consumer and FlatCapsule.

## Architecture

How FlatCapsule organizes the codebase, and the as-built behavioural specification.

- [Packages](architecture/packages.md). Every module's responsibility.
- [Specification](architecture/spec/index.md). The as-built behavioural spec.
- [Audio](architecture/audio/index.md). The audio stack.

<!-- vale off -->
--8<-- "_glossary.md"
<!-- vale on -->
