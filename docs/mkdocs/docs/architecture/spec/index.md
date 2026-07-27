---
tags:
  - architecture
  - spec
---

# Specification

This section is the behavioural specification of FlatCapsule: one page per use case, each recording what the tool promises for that request and how the promise travels through the system's packages. The pages are contracts, not tutorials — for the why behind the pipeline see the Explanation section, and for the meaning of each package see [Packages](../packages.md).

Every page follows the same spec shape: a status header (these are as-built specs — the code is the source of truth, so there are no open clarifications), **User Scenarios & Testing** with user stories, each independently testable and carrying **Given/When/Then** acceptance scenarios, then the atomized **functional requirements** — grouped by concern under bold group headers, each requirement a normative MUST statement identified as `FR-<GROUP>-NNN` and followed by a concrete annotated example of the behaviour it pins (every guarantee and every deliberate refusal) — the **key entities** the use case reads or produces, measurable **success criteria** (`SC-###`), the **assumptions** the request relies on, and the **edge cases** with their settled answers. Identifiers are page-scoped: `FR-INVOKE-001` on one page is unrelated to `FR-INVOKE-001` on another; cite them as page + ID.

One deliberate departure from a to-be-built spec: each page closes with an **Execution flow (as-built)** section — the ordered operations table (each step naming the package that performs it and the source that implements it) and the package-level sequence diagram. A prescriptive spec would exile that material to a separate plan document; here it is the trace that binds every requirement back to the architecture, which is this spec's purpose.

## Use cases

| Use case | Trigger | Outcome |
|---|---|---|
| [Generating a Capsule](generate.md) | `generate` | The host's GPU and audio userspace captured into per-architecture symlink trees, finishing artefacts, and the one manifest the consumer binds from |
| [Analyzing the GPU Stack](analyze-gpu.md) | `analyze gpu` | A read-only report of the host's graphics cards, their driver worlds, and which expected libraries the host carries per architecture |
| [Analyzing the Audio Stack](analyze-audio.md) | `analyze audio` | A read-only report of the live sound server and how complete the host's audio client userspace is per architecture |

## Diagram participants

The sequence diagrams speak one fixed vocabulary: every participant is a package from the [Packages](../packages.md) page, under the short alias below, plus the two filesystems the run reads. Participants appear in a diagram only when the use case actually flows through them.

| Participant | Package | Source |
|---|---|---|
| `Entry` | [Command-Line Front End](../packages.md#command-line-front-end) | `src/cli/`, `src/main.rs` |
| `Context` | [Run Context](../packages.md#run-context) | `src/env.rs` |
| `Orchestrator` | [Capture Orchestration](../packages.md#capture-orchestration) | `src/resolver.rs` |
| `Seeds` | [Seed Frontier](../packages.md#seed-frontier) | `src/seeds.rs` |
| `Arch` | [Architecture Reference](../packages.md#architecture-reference) | `src/arch.rs` |
| `PerArch` | [Per-Architecture Capture Pipeline](../packages.md#per-architecture-capture-pipeline) | `src/gpu/` |
| `Walk` | [Dependency Discovery](../packages.md#dependency-discovery) | `src/walk/` |
| `Tree` | [Filesystem Resolution](../packages.md#filesystem-resolution) | `src/tree.rs` |
| `Elf` | [Shared Library Reading](../packages.md#shared-library-reading) | `src/shared_object.rs` |
| `Capture` | [Library Capture and Emission](../packages.md#library-capture-and-emission) | `src/capture.rs` |
| `Verdict` | [Capture Verdict](../packages.md#capture-verdict) | `src/decide.rs` |
| `Compare` | [Library Comparison](../packages.md#library-comparison) | `src/compare.rs` |
| `Policy` | [ABI Capture Policy](../packages.md#abi-capture-policy) | `src/policy.rs` |
| `Icd` | [Vulkan Driver Manifest Rewrite](../packages.md#vulkan-driver-manifest-rewrite) | `src/icd.rs` |
| `Audio` | [Audio Arrangement](../packages.md#audio-arrangement) | `src/audio/` |
| `Inspect` | [Read-Only Host Inspection](../packages.md#read-only-host-inspection) | `src/inspect/` |
| `Util` | [Domain-Agnostic Mechanics](../packages.md#domain-agnostic-mechanics) | `src/internal/` |
| `Manifest` | [Output Manifest](../packages.md#output-manifest) | `src/manifest.rs` |
| `Host` | The filesystem treated as the host, and the live session probed for a sound server — external, read-only | — |
| `Rootfs` | The application's bundled root filesystem — external, read-only | — |

Two conventions keep the diagrams readable. First, they show control and data flow between packages, not type reuse: a package that does work for a step is drawn as its own lane, while one that merely supplies a value type the step fills in — the [Inter-Stage Records](../packages.md#inter-stage-records) (`src/outcome.rs`) the stages hand forward, and the sound-server schema type declared in the [Output Manifest](../packages.md#output-manifest) but detected by the audio package — is credited in the operations table instead. Second, the host and the rootfs appear as external participants so it is always visible which filesystem a step reads — and that neither is ever written.

--8<-- "_glossary.md"
