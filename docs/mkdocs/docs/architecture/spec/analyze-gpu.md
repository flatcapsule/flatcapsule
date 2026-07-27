---
tags:
  - architecture
  - spec
  - analyze
---

# Analyzing the GPU Stack

| | |
|---|---|
| **Status** | As-built |
| **Trigger** | `flatcapsule analyze gpu` |
| **Actor** | A person deciding whether this host has a graphics stack worth capturing, or debugging why a capture came up short |

## User Scenarios & Testing

### User Story 1 — Judge whether the host's graphics stack is capturable

A user asks what a GPU capture would find on this host — which cards are plugged in, which kernel driver claims each, which vendor userspace world is expected to drive it, and whether that world's libraries are actually present — without changing anything: nothing symlinked, nothing written, nothing loaded.

**Independent test**: Run on a GPU-equipped host and verify each card reports its device node, kernel driver, vendor identity, userspace world, and per-architecture present/missing library lists.

**Acceptance scenarios**:

1. **Given** a host with one display device, **When** the analysis runs, **Then** stdout carries one record with the card's identity and, per architecture, the expected libraries found present and missing.
2. **Given** a card whose kernel driver maps to no known userspace world, **When** the analysis runs, **Then** the card still appears with its bare identity and contributes no library rows — ignorance is admitted rather than guessed past.
3. **Given** a host with no graphics device at all, **When** the analysis runs, **Then** the result is empty (zero bytes plain, an empty array JSON) and the exit code is `0`.
4. **Given** a proprietary-stack card whose management library link encodes a release, **When** the analysis runs, **Then** the driver release appears, read off the filename without loading any code; absent a readable release the field is omitted entirely.

### User Story 2 — Spot a multilib gap before it bites

A user lets the analysis weigh every supported architecture by default, so a missing 32-bit driver on a 64-bit host — precisely the gap nobody thinks to ask about — surfaces unprompted.

**Independent test**: On a 64-bit-only host, run with no `--arch` and verify the 32-bit rows are pruned (nothing present) while the 64-bit row lists its libraries.

**Acceptance scenarios**:

1. **Given** no `--arch`, **When** the analysis runs, **Then** every supported architecture is weighed.
2. **Given** an architecture for which a card has nothing present, **When** rows are assembled, **Then** that row is pruned so a 64-bit host is not cluttered with empty 32-bit rows.

## Requirements

### Functional requirements

**Invocation**

**FR-ARCH-001**: The system MUST resolve the requested architectures against the supported roster — all of it when none is named — and refuse an unknown tuple naming the offending text.

```console
$ flatcapsule analyze gpu                         # no --arch → every supported architecture
$ flatcapsule analyze gpu --arch sparc-linux-gnu  # ✗ unknown architecture tuple: 'sparc-linux-gnu'
```

**Card discovery**

**FR-CARD-001**: The system MUST discover display devices only, excluding render-only nodes and connector aliases so one physical card is never reported twice, in stable order.

```text
/dev/dri/card0      → reported
/dev/dri/renderD128 → skipped (render-only node)
/dev/dri/card0-DP-1 → skipped (connector alias)
# cards sorted by device path, so repeated runs read identically
```

**FR-CARD-002**: The system MUST gather each card's kernel driver, vendor and model identity best-effort: a card publishing nothing still yields a complete record with neutral values.

```text
full sysfs      → kernel_driver=i915  vendor=0x8086 (Intel)  device=0x46a6
publishes nothing → kernel_driver=""  vendor=0x0000 (unknown)  device=0x0000
# a sparse card still yields a complete record, never discarded
```

**Userspace world**

**FR-WORLD-001**: The system MUST settle each card's userspace world from its kernel driver name — the matching open-source member, the proprietary stack, or honestly unknown — and probe libraries only for recognized worlds.

```text
i915 / amdgpu / nouveau → Mesa <member>       → probe that member's libraries
nvidia / nvidia_drm     → NVIDIA proprietary  → probe the proprietary surface
floppy (or any unknown) → unknown             → probe nothing
```

**Library availability**

**FR-AVAIL-001**: The system MUST judge availability per card and per architecture by seeking each expected library through the architecture's own search locations, rejecting candidates bearing the wrong architecture's ELF marking.

```text
Mesa intel card, x86_64-linux-gnu: seek libvulkan_intel.so, libGLX_mesa.so.0, libEGL_mesa.so.0
  through the architecture's search dirs, a wrong-ELF-machine candidate rejected
  → present: [libGLX_mesa.so.0, …]   missing: [libvulkan_intel.so, …]
```

**FR-AVAIL-002**: The system MUST prune per-architecture rows where nothing is present.

```text
64-bit host, dual-arch request:
  x86_64-linux-gnu → libraries present → row kept
  i386-linux-gnu   → nothing present   → row pruned (no empty 32-bit clutter)
```

**Driver release**

**FR-RELEASE-001**: The system MUST recover the proprietary driver release only from where the management library's link leads — never by loading code — and omit the field when no genuine release is readable.

```text
libnvidia-ml.so.1 → (readlink) → libnvidia-ml.so.550.90.07  → driver_version=550.90.07
link leads only to libnvidia-ml.so.1 (no real release)      → field omitted, never shown empty
host has no proprietary stack                               → field omitted
```

**Side effects**

**FR-READONLY-001**: The system MUST be read-only: no symlink, no file, no rootfs consulted, no captured code loaded.

```console
$ flatcapsule analyze gpu
# reads /dev/dri, sysfs, and the host library dirs only — no symlink, no file, no rootfs, nothing loaded
```

**Rendering**

**FR-RENDER-001**: The system MUST render the same facts in the two encodings selected by `--format`, from one serialised tree.

```console
$ flatcapsule analyze gpu --format plain
analyze.gpu.0.kernel_driver=i915
analyze.gpu.0.userspace=Mesa intel
analyze.gpu.0.vendor_name=Intel
$ flatcapsule analyze gpu --format json    # the same facts, JSON syntax
```

### Key entities

- **Card record** — one discovered display device: device node, kernel driver, vendor and model identity, userspace world, optional driver release, per-architecture availability rows.
- **Availability row** — one architecture's verdict for one card: the expected libraries present and missing.

## Success Criteria

### Measurable outcomes

- **SC-001**: The run performs zero filesystem writes.
- **SC-002**: Repeated runs on an unchanged host produce identical output (stable card order).
- **SC-003**: A host with no graphics device exits `0` with an empty result.

## Assumptions

- The card discovery reads the running machine's own device and sysfs views; `--host` redirects only where the driver libraries are looked for.
- The host is readable; a directory the user cannot read surfaces as the error it is.

## Edge Cases

- What happens when a card publishes no driver, vendor, or model metadata? The record is completed with neutral values rather than discarded (FR-CARD-002).
- What happens when an entry within the device directory fails to read? Hard error — a partial card list would misrepresent the host.
- What happens with `--host` pointing at a foreign tree? Libraries are sought beneath it, but the cards are still the running machine's (Assumptions).

## Execution flow *(as-built)*

| # | Operation | Performed by | Source |
|---|---|---|---|
| 1 | Settle the invocation and resolve the architectures to speak about — those named, or the whole supported roster when none was given, with an unrecognized name refused outright | [Command-Line Front End](../packages.md#command-line-front-end), [Architecture Reference](../packages.md#architecture-reference) | `src/cli/executor.rs`, `src/arch.rs` |
| 2 | Discover every real graphics card the host presents — display devices only, with render-only nodes and connector aliases deliberately excluded so one physical card is never reported twice — and gather each card's kernel driver, vendor and model identity, best-effort and in stable order | [Read-Only Host Inspection](../packages.md#read-only-host-inspection) | `src/inspect/dri.rs` |
| 3 | Settle each card's userspace world from its kernel driver name — which open-source member or the proprietary stack, and therefore which libraries to look for — holding an unrecognized driver as unknown rather than guessing a library set that would mislead; each open-source member carries its own library list and display name, so the world implies its facts | [Read-Only Host Inspection](../packages.md#read-only-host-inspection) | `src/inspect/dri.rs` |
| 4 | Judge, per card and per requested architecture, which of the expected libraries the host actually carries — each sought through the architecture's own search locations with wrong-architecture candidates rejected by their ELF marking — and shape the display record, pruning the rows where nothing is present | [Read-Only Host Inspection](../packages.md#read-only-host-inspection), [Filesystem Resolution](../packages.md#filesystem-resolution), [Shared Library Reading](../packages.md#shared-library-reading), [Architecture Reference](../packages.md#architecture-reference) | `src/inspect/availability.rs`, `src/inspect/gpu.rs`, `src/tree.rs`, `src/shared_object.rs` |
| 5 | For a proprietary-stack card, recover the driver release from where the management library's link leads — read off the filename, never by loading code — and omit the field entirely when no genuine release can be read | [Read-Only Host Inspection](../packages.md#read-only-host-inspection) | `src/inspect/dri.rs`, `src/inspect/gpu.rs` |
| 6 | Render the findings to stdout in the requested encoding — flat dotted lines or structured JSON, carrying identical facts from one serialised tree | [Domain-Agnostic Mechanics](../packages.md#domain-agnostic-mechanics) | `src/internal/report.rs`, `src/internal/shout.rs` |

```mermaid
sequenceDiagram
  actor User
  participant Entry
  participant Arch
  participant Inspect
  participant Tree
  participant Elf
  participant Util
  participant Host

  User->>Entry: analyze gpu [--host] [--arch]... [--format]
  Entry->>Arch: resolve requested architectures
  Entry->>Inspect: enumerate graphics cards
  Inspect->>Host: read device nodes, kernel driver, PCI identity
  loop per card and architecture
    Inspect->>Tree: seek each expected library
    Tree->>Arch: consult the search locations
    Tree->>Elf: confirm the architecture marking
    Tree->>Host: probe the search locations
  end
  opt proprietary-stack card
    Inspect->>Host: read the driver release off the management library's link
  end
  Inspect-->>Entry: display-ready card records
  Entry->>Util: render under the analyze.gpu scope (plain or JSON)
  Util-->>User: report on stdout
```

--8<-- "_glossary.md"
