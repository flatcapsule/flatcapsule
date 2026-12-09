---
tags:
  - architecture
  - spec
  - analyze
---

# Analyzing the Audio Stack

| | |
|---|---|
| **Status** | As-built |
| **Trigger** | `flatcapsule analyze audio` |
| **Actor** | A person deciding whether an audio capture would have anything to latch onto on this host, or debugging silent sound in a sandbox |

## User Scenarios & Testing

### User Story 1: Judge whether the host's audio stack is capturable

A user asks the two questions the host alone answers before an audio capture. First, which sound server owns the user's session right now. Second, whether the client libraries, bridge plugins, support plugins, and transitive helpers a finished capsule depends on are actually present. All this without comparing against a rootfs or writing a file, and without loading anything.

**Independent test**: run on a desktop session. Verify the report names the live server and lists the parts-list entries per architecture, present (by real versioned filename) and missing (by the sought name).

**Acceptance scenarios**:

1. **Given** a session with the modern sound server listening, **When** the analysis runs, **Then** the report names it, even when the legacy server's socket also answers, since the modern one is preferred.
2. **Given** a stale socket file left by a crashed daemon, **When** detection probes it, **Then** the dead socket is seen through. A connection is attempted rather than a file-existence check, and detection continues to the next check.
3. **Given** no sound server reachable, **When** the analysis runs, **Then** the report names the bare kernel interface as the world in force, a real answer rather than an error.
4. **Given** a present library whose real filename carries a release suffix, **When** the report renders, **Then** the concrete versioned filename is shown for present entries and the stable sought name for missing ones. The user sees both what exists and what was looked for.

### User Story 2: Spot a multilib audio gap

A user lets the analysis weigh every supported architecture by default, so a 64-bit host missing the 32-bit twin of its audio stack (the routine cause of silent 32-bit programs) surfaces unprompted.

**Independent test**: on a 64-bit host with no 32-bit support, run with no `--arch` and verify the 32-bit row appears with everything listed as missing.

**Acceptance scenarios**:

1. **Given** no `--arch`, **When** the analysis runs, **Then** every supported architecture appears in the report, including rows where everything is missing.

## Requirements

### Functional requirements

**Invocation**

**FR-ARCH-001**: the system MUST resolve the requested architectures against the whole supported roster when none is named, and refuse an unknown tuple naming the offending text.

```console
$ flatcapsule analyze audio                         # no --arch → every supported architecture
$ flatcapsule analyze audio --arch sparc-linux-gnu  # ✗ unknown architecture tuple: 'sparc-linux-gnu'
```

**Sound-server detection**

**FR-SERVER-001**: the system MUST detect the live sound server by attempting a connection to the session's runtime sockets. The modern server is preferred when both answer. A mere socket file is never mistaken for a live daemon. It settles on the bare kernel interface when neither answers. Detection never fails.

```text
$XDG_RUNTIME_DIR/pipewire-0    answers connect() → pipewire    (preferred when both answer)
$XDG_RUNTIME_DIR/pulse/native  answers connect() → pulseaudio  (only when pipewire is silent)
a leftover socket *file* that refuses connect()  → not a live server
neither answers                                  → alsa-only   (detection never fails)
```

**FR-SERVER-002**: the system MUST spell the detected server as the capture manifest spells it, so this report and a real capture can never disagree about the same host.

```text
detected server → "pipewire" | "pulseaudio" | "alsa-only"
# the exact strings a capture manifest uses, so this report and a real capture never disagree
```

**Library availability**

**FR-AVAIL-001**: the system MUST judge availability per architecture against the fixed parts list a finished capsule depends on, seeking each entry by the stable part of its name across the architecture's search locations and confirming each candidate is a real shared object of the right architecture.

```text
per architecture, seek each parts-list entry by its stable name prefix across the search dirs,
confirming a genuine shared object of the right ELF machine
  libpipewire- → libpipewire-0.3.so.0.1234.0   (found)
```

**FR-AVAIL-002**: the system MUST report present entries by the concrete versioned filename found and missing entries by the stable name sought.

```text
present → the concrete versioned filename found   (libasound.so.2.0.0)
missing → the stable name sought                  (libjack.so)
# the user sees both what exists and what was looked for
```

**FR-AVAIL-003**: the system MUST include every requested architecture's row, even when everything in the row is missing.

```text
64-bit host, dual-arch request:
  x86_64-linux-gnu → present/missing split
  i386-linux-gnu   → row still shown, everything under missing   (never pruned — unlike analyze gpu)
```

**Side effects**

**FR-READONLY-001**: the system MUST leave the host unchanged. It writes no file, and it consults no rootfs and loads nothing.

```console
$ flatcapsule analyze audio
# probes the session sockets and reads the host library dirs only — no file written, no rootfs, nothing loaded
```

**Rendering**

**FR-RENDER-001**: the system MUST render the same facts in the two encodings selected by `--format`, from one serialised tree.

```console
$ flatcapsule analyze audio --format plain
analyze.audio.archs.0.tuple=x86_64-linux-gnu
analyze.audio.audio_server=pipewire
$ flatcapsule analyze audio --format json    # the same facts, JSON syntax
```

### Key entities

- **Audio report**: the whole answer: the detected sound server plus one availability row per requested architecture.
- **Availability row**: one architecture's verdict: parts-list entries present (real filenames) and missing (sought names).
- **Parts list**: the fixed roster of library identities a finished audio capsule depends on, from client APIs down to transitive helpers.

## Success Criteria

### Measurable outcomes

- **SC-001**: the report always names a server for any host it runs on, drawn from three worlds.
- **SC-002**: the server name in this report and in a capture manifest produced on the same host at the same moment are identical strings.
- **SC-003**: the run performs zero filesystem writes.
- **SC-004**: every requested architecture contributes one row, pruned never.

## Assumptions

- The sound server is sensed from the live session's runtime area (falling back to the conventional per-user location), so the answer reflects the machine the command runs on. `--host` redirects where libraries are searched.
- The host is readable. An unreadable library directory in the search path contributes nothing.

## Edge Cases

- What happens when both servers' sockets are listening? The modern one wins by stated preference (FR-SERVER-001).
- What happens when the session advertises no runtime directory? The conventional per-user location derived from the caller's identity stands in, so detection still has somewhere to look.
- What happens when a library directory in the search path is unreadable? The directory is passed over. An entry not found there is reported missing rather than erroring the run.

## Execution flow *(as-built)*

| # | Operation | Performed by | Source |
|---|---|---|---|
| 1 | Settle the invocation and resolve the architectures to speak about, those named or the whole supported roster, with an unrecognized name refused outright | [Command-Line Front End](../packages.md#command-line-front-end), [Architecture Reference](../packages.md#architecture-reference) | `src/cli/executor.rs`, `src/arch.rs` |
| 2 | Detect the live sound server by probing the session's runtime sockets for one that accepts connections, the modern server preferred when both answer and a stale socket file from a crashed daemon seen through, with the bare kernel interface the settled fallback when neither answers | [Audio Arrangement](../packages.md#audio-arrangement) | `src/audio/server.rs` |
| 3 | Judge, per architecture, how complete the host's audio userspace is against the fixed parts list a finished capsule depends on, each entry sought by the stable part of its name across the architecture's search locations and confirmed to be a real shared object of the right architecture, with the real versioned filename reported when found and the sought name when not | [Host Inspection](../packages.md#read-only-host-inspection), [Seed Frontier](../packages.md#seed-frontier), [Filesystem Resolution](../packages.md#filesystem-resolution), [Shared Library Reading](../packages.md#shared-library-reading), [Architecture Reference](../packages.md#architecture-reference) | `src/inspect/availability.rs`, `src/seeds.rs`, `src/tree.rs`, `src/shared_object.rs` |
| 4 | Render the findings to stdout in the requested encoding, flat dotted lines or structured JSON, carrying identical facts from one serialised tree | [Domain-Agnostic Mechanics](../packages.md#domain-agnostic-mechanics) | `src/internal/report.rs`, `src/internal/shout.rs` |

```mermaid
sequenceDiagram
  actor User
  participant Entry
  participant Arch
  participant Inspect
  participant Audio
  participant Seeds
  participant Tree
  participant Elf
  participant Util
  participant Host

  User->>Entry: analyze audio [--host] [--arch]... [--format]
  Entry->>Arch: resolve requested architectures
  Entry->>Inspect: gather the audio picture
  Inspect->>Audio: which sound server owns the session
  Audio->>Host: probe the runtime sockets for a live listener
  loop per architecture
    Inspect->>Seeds: the finished-capsule parts list
    Inspect->>Tree: seek each parts-list entry by stable name
    Tree->>Arch: consult the search locations
    Tree->>Elf: confirm a genuine object of the right architecture
    Tree->>Host: probe the search locations
  end
  Inspect-->>Entry: server identity + per-architecture verdicts
  Entry->>Util: render under the analyze.audio scope (plain or JSON)
  Util-->>User: report on stdout
```

<!-- vale off -->
--8<-- "_glossary.md"
<!-- vale on -->
