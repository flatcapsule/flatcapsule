---
tags:
  - architecture
  - spec
  - generate
---

# Generating a Capsule

| | |
|---|---|
| **Status** | As-built |
| **Trigger** | `flatcapsule generate ./rootfs ./out --host / --host-prefix /run/host --kind all` |
| **Actor** | A consumer or build pipeline preparing a sandboxed application (flatimage reruns this at every launch), or a person preparing a capsule by hand |

## User Scenarios & Testing

### User Story 1: Capture the host's GPU userspace (graphics stack)

A user names the application's bundled root filesystem and an output location and asks for the graphics stack (`--kind gpu`). They receive the GPU libraries worth taking as symlink trees (one per architecture) and the host's Vulkan driver manifests reissued to point at those captured drivers, so a sandboxed application renders against the host's hardware-matched drivers. The host and rootfs are read but never modified. Nothing captured is ever loaded or run.

**Independent test**: run `--kind gpu` against a real rootfs on a GPU-equipped host. Verify the output holds `lib/<tuple>/` trees and reissued manifests under `etc/vulkan/icd.d`, `manifest.json` parses with every audio field absent (not empty), and the host and rootfs are byte-for-byte unchanged.

**Acceptance scenarios**:

1. **Given** a rootfs carrying a loader for one architecture, **When** the capture runs for the GPU stack, **Then** the reachable GPU libraries worth taking are captured for that architecture and every emitted symlink targets the host's real file through the sandbox-side prefix.
2. **Given** a host library at least as capable as the bundled counterpart (or with no counterpart at all), **When** the pair is weighed, **Then** the host copy is taken. **Given** a bundled copy strictly richer, **Then** the bundled copy is kept and no link is emitted.
3. **Given** the host's C library wins its comparison, **When** the architecture's capture finishes, **Then** the whole C-library family travels with it, its runtime helpers are gathered, and the manifest records the matched-pair loader override (host loader path plus the rootfs-side destination resolved within the root's own symlink world).
4. **Given** a captured Vulkan driver, **When** the run finishes, **Then** the host's manifest for that driver is reissued with the absolute path collapsed to a bare name. Manifests that name kept-in-rootfs drivers are left untouched.

### User Story 2: Capture the host's audio userspace (audio stack)

A user asks for the audio stack (`--kind audio`) and receives the host's audio client libraries worth taking as symlink trees (one per architecture). The arrangement lets a sandboxed application reach whatever sound server the host session runs. The bridge and support plugins sit where their loaders search, and a default-device redirect matches the live server. The host's audio data trees are mirrored as links. Again the host and rootfs are read but never modified. The shared capture spine (host-vs-bundled comparison, the indivisible C-library family, the matched-pair loader override) is the same one the graphics stack uses.

**Independent test**: run `--kind audio` against a real rootfs on a host with a live sound server. Verify that the captured bridge plugins sit under `lib/<tuple>/alsa-lib` and `lib/<tuple>/spa-0.2/support`, and that the matching redirect exists under `etc/alsa/conf.d`. Check that the host data trees appear as link forests and that no `etc/vulkan/icd.d` tree is written. Confirm the manifest's Vulkan ICD location is the empty string and that the host and rootfs are byte-for-byte unchanged.

**Acceptance scenarios**:

1. **Given** a rootfs carrying a loader for one architecture, **When** the capture runs for the audio stack, **Then** the reachable audio client libraries worth taking are captured for that architecture and every emitted symlink targets the host's real file through the sandbox-side prefix.
2. **Given** the host's C library wins its comparison (the audio clients pull it into the closure), **When** the architecture's capture finishes, **Then** the family travels together under the same indivisible rule as the graphics stack and the matched-pair loader override is recorded.
3. **Given** a live sound server, **When** audio is captured, **Then** the captured bridge plugins sit where their loaders search, a default-device redirect matching that server is written, and the host's audio data trees are mirrored as links through the prefix.
4. **Given** no sound server is reachable, **When** audio is captured, **Then** no redirect is written and the bare kernel interface is left to serve plain ALSA on its own.

### User Story 3: Capture both stacks in one run

A user takes the default (`--kind all`) and prepares a complete capsule in a single invocation. Both the GPU and the audio stack are captured for every architecture the rootfs can run and folded into the one `manifest.json` a consumer binds from. Because both stacks share one dependency walk over the merged seed frontier, a library both need is discovered once rather than retraced.

**Independent test**: run the capture with defaults on a host with both a GPU and a live sound server. Verify the output carries both the reissued Vulkan manifests and the audio artefacts, and that `manifest.json` carries both stacks' fields.

**Acceptance scenarios**:

1. **Given** a rootfs carrying a loader for one architecture, **When** the capture runs with defaults, **Then** both stacks are captured for that architecture from a single merged walk, and every emitted symlink targets the host's real file through the sandbox-side prefix.
2. **Given** `--kind all` combined with `--kind gpu`, **When** the invocation is parsed, **Then** the invocation is refused as a contradiction rather than guessed at.
3. **Given** a repeated choice such as `--kind gpu --kind gpu`, **When** the invocation is parsed, **Then** the choice is harmless and means the single stack named.

### User Story 4: Capture for more than one architecture from one rootfs

A user captures a multilib rootfs (an example is one prepared for Wine) and receives one capture per architecture the rootfs can actually execute. The architectures are discovered from the loaders the tree carries, without spelling them out.

**Independent test**: capture a rootfs carrying both 64-bit and 32-bit loaders with no `--arch` flag. Verify that two `lib/<tuple>/` trees and two manifest entries appear.

**Acceptance scenarios**:

1. **Given** no `--arch` and a rootfs with two loaders, **When** the capture runs, **Then** both architectures are served and the manifest carries one entry per tuple.
2. **Given** an explicit `--arch` list, **When** the capture runs, **Then** those architectures are served, and an unknown tuple is refused naming the offending text.

### User Story 5: Capture against a redirected host or a non-standard mount point

A user points `--host` at a foreign tree to capture as if it were the host, or changes `--host-prefix` to match a consumer that binds the host somewhere other than the conventional mount point.

**Independent test**: capture with `--host-prefix /mnt/h` and verify every emitted symlink target begins `/mnt/h/`.

**Acceptance scenarios**:

1. **Given** a custom prefix, **When** links and mirrors are emitted, **Then** every target is composed against it.
2. **Given** a redirected `--host`, **When** audio is captured, **Then** libraries are sought beneath the foreign tree but the sound server is still sensed from the live session, since a directory has no running daemon to probe.

## Requirements

### Functional requirements

**Invocation**

**FR-INVOKE-001**: the system MUST check the run's four coordinates at the door and refuse a malformed coordinate before any walking. A valid run needs a rootfs and host that exist and an output directory that is created, with an absolute non-empty sandbox-side prefix after trailing-slash trimming.

```console
$ flatcapsule generate ./missing ./out                       # ✗ rootfs not found: ./missing
$ flatcapsule generate ./rootfs ./out --host-prefix run/host # ✗ --host-prefix must be absolute: 'run/host'
$ flatcapsule generate ./rootfs ./out --host-prefix /        # ✗ --host-prefix must be non-empty after stripping trailing slashes
```

**FR-INVOKE-002**: the system MUST collapse the kind choices into the definite, never-empty set of stacks to capture. Empty means every stack. `all` means every stack but is refused when combined with a narrower choice, and repeated kinds are harmless.

```console
$ flatcapsule generate ./rootfs ./out                        # no --kind → gpu+audio
$ flatcapsule generate ./rootfs ./out --kind gpu --kind gpu  # repeated is harmless → gpu
$ flatcapsule generate ./rootfs ./out --kind all --kind gpu  # ✗ --kind=all is mutually exclusive with --kind=gpu and --kind=audio
```

**FR-INVOKE-003**: the system MUST serve the architectures named explicitly, resolved against the supported roster. When none is named it MUST discover them from the loaders the rootfs carries. A rootfs that can run none of them is refused.

```console
$ flatcapsule generate ./rootfs ./out                         # no --arch → detected from the loaders ./rootfs carries
$ flatcapsule generate ./rootfs ./out --arch x86_64-linux-gnu # exactly this architecture
$ flatcapsule generate ./rootfs ./out --arch sparc-linux-gnu  # ✗ unknown architecture tuple: 'sparc-linux-gnu'
```

**Closure discovery**

**FR-WALK-001**: the system MUST discover each architecture's closure by expanding from the kind-appropriate seed frontier across the host's dependency graph. It skips the kernel pseudo-libraries and the program loader. It rejects candidates bearing the wrong architecture's ELF marking, and passes over names the host lacks.

```text
seed libGL.so.1 → resolves under usr/lib/x86_64-linux-gnu → follow its DT_NEEDED → …
linux-vdso.so.1        → skipped (kernel pseudo-library, backs no file)
ld-linux-x86-64.so.2   → skipped (the loader travels as a matched pair, not in the closure)
libfoo.so.1 (i386 copy in a flat dir) → rejected on an x86_64 walk (wrong ELF machine)
libEGL_nvidia.so.0 on a Mesa host     → resolves to nothing, passed over silently
```

**Library comparison**

**FR-COMPARE-001**: the system MUST weigh each reachable library against its bundled counterpart through an ordered comparison chain that starts with the versioned ABI and moves through exported symbols to the filename digits. It takes the host on a strict-superset win or a complete tie. It keeps the rootfs copy otherwise, and takes the host outright when the rootfs has no counterpart.

```text
libGL.so.1 : host version set ⊋ rootfs           → take host
libX.so.1  : rootfs symbols ⊋ host               → keep rootfs, emit no link
libY.so.2  : every angle abstains (equal/mixed)  → take host (the host was asked for)
libZ.so.1  : no counterpart in the rootfs        → take host
```

**FR-COMPARE-002**: the system MUST apply per-library version-name policy so internal namespaces (the C library's private namespace above all) never make a copy look spuriously newer.

```text
libc.so.6: GLIBC_PRIVATE grew since the rootfs was built
  counted  → host looks spuriously newer → wrong verdict
  excluded → only the public GLIBC_* names weigh (the policy for libc.so.6)   ✓
```

**The C-library family**

**FR-GLIBC-001**: the system MUST treat the C-library family as indivisible: members are deferred and settled together by the C library's own verdict, and the family's runtime helpers (name-service plugins and kin) are gathered whenever the family was taken.

```text
closure holds libc.so.6, libm.so.6, libpthread.so.0
  libc verdict = use-host → the whole family taken from the host, together
  libc verdict = keep     → the whole family kept from the rootfs
then (only when host taken): NSS/idn helpers (libnss_files.so.2, libidn2.so.0, …) gathered too
never: one family member from the host beside a sibling from the rootfs
```

**FR-GLIBC-002**: the system MUST record the matched-pair loader override whenever the host's C library was taken. The record carries the host's real loader located on the outer filesystem, along with the rootfs-side destination resolved within the root's own symlink world and every alias the override must cover.

```text
host libc.so.6 taken → override recorded:
  host loader   = /lib/x86_64-linux-gnu/ld-linux-x86-64.so.2   (outer path, resolved by the consumer)
  rootfs interp = /lib64/ld-linux-x86-64.so.2                  (destination, traced in-root)
  plus every alias the override must also cover
host libc kept  → no override recorded (the bundled loader is the right one)
```

**Symlink emission**

**FR-EMIT-001**: the system MUST emit each taken library as a symlink named by its loader-visible soname whose target is the host's real file behind the sandbox-side prefix, replacing any stale link from an earlier run.

```text
out/lib/x86_64-linux-gnu/libGL.so.1 → /run/host/usr/lib/x86_64-linux-gnu/libGL.so.1.7.0
# named by the loader-visible soname; target is the host file behind the sandbox prefix;
# any stale link from an earlier run is removed first
```

**Vulkan driver manifests**

**FR-ICD-001**: the system MUST reissue the host Vulkan driver manifests whose driver was captured, judged against the pooled cross-architecture set. It collapses the driver path to a bare name. When nothing was reissued it MUST record the empty string. That empty string means "leave the rootfs's own ICDs in place".

```text
host /usr/share/vulkan/icd.d/radeon_icd.x86_64.json  (libvulkan_radeon.so was taken)
  → out/etc/vulkan/icd.d/radeon_icd.x86_64.json  with "library_path": "libvulkan_radeon.so"
manifest naming a kept-in-rootfs driver → left untouched
no host ICD names a captured driver     → path_dir_vulkan_icd = ""  (leave the rootfs ICDs in place)
```

**Audio arrangement**

**FR-AUDIO-001**: the system MUST detect the live sound server by socket liveness (the modern server preferred when both answer, a stale socket file never mistaken for a live daemon) and settle on the bare kernel interface when neither answers.

```text
$XDG_RUNTIME_DIR/pipewire-0    answers connect() → pipewire    (preferred when both answer)
$XDG_RUNTIME_DIR/pulse/native  answers connect() → pulseaudio  (only when pipewire is silent)
a leftover socket *file* that refuses connect()  → not a live server
neither answers                                  → alsa-only
```

**FR-AUDIO-002**: the system MUST move the captured ALSA bridge and SPA support plugins into the subdirectories their loaders search. It MUST write the default-device redirect matching the detected server (none when no server runs). It MUST also mirror the host's ALSA data as link forests through the prefix. The PipeWire configuration and the SOF firmware topology are mirrored the same way. Each artefact is produced when it applies.

```text
libasound_module_pcm_pipewire.so → out/lib/<tuple>/alsa-lib/         (where the ALSA loader searches)
libspa-support.so                → out/lib/<tuple>/spa-0.2/support/
redirect (pipewire)              → out/etc/alsa/conf.d/99-pipewire-default.conf   (none on alsa-only)
mirror: host /usr/share/alsa, /usr/share/pipewire, SOF topology → link forests through the prefix
# each artefact only when it applies (a plugin not installed on an arch is skipped silently)
```

**Manifest**

**FR-MANIFEST-001**: the system MUST write `manifest.json`, folding every phase's findings into one record. The record holds the per-architecture entries and the ICD location plus the audio outcome and the detected server. Audio fields are absent entirely unless audio ran.

```text
out/manifest.json folds: per-architecture entries · path_dir_vulkan_icd · audio locations + detected server
--kind gpu run → every audio field absent (serde-skipped), never present-but-empty
```

**Run integrity**

**FR-SAFETY-001**: the system MUST read the host and the rootfs and never change either. No captured file is ever loaded or executed.

```console
$ flatcapsule generate ./rootfs ./out --kind all
# ./rootfs and the host (/) are opened read-only, no captured file is ever executed —
# output is only symlinks, rewritten JSON, and mirrored link trees under ./out
```

**FR-SAFETY-002**: the system MUST abandon the run on any phase failure rather than write a half-formed manifest. Partial links on disk are harmless because every step is safe to repeat.

```text
audio pipeline fails → run aborts, no manifest.json written
# links already on disk are harmless: the next run replaces them and re-converges
```

**FR-OUTPUT-001**: the system MUST report progress on stderr (chosen kinds, architectures, per-architecture tallies and loader-override status, detected server, manifest location) and keep stdout silent.

```console
$ flatcapsule generate ./rootfs ./out 2>/dev/null   # stdout: nothing — all progress is on stderr
flatcapsule: kinds: gpu+audio                        # this and the rest go to stderr
flatcapsule: wrote manifest to ./out/manifest.json
```

### Key entities

- **Run context**: the validated coordinates of one capture (rootfs, host, sandbox-side prefix, output root), which the run reads and never changes. The per-architecture stages work through a view of it narrowed to the one architecture in scope.
- **Kind set**: the stacks this run captures, settled once from the command line and never empty by construction: asking for nothing means asking for everything.
- **Seed frontier**: the per-kind entry-point library names the walks begin from, merged when both stacks are wanted.
- **Closure entry**: one reachable host library: the loader-visible name and the real file it resolved to.
- **Capture verdict**: the binary keep-rootfs/use-host decision per library pair.
- **Capsule output**: the per-architecture link trees and reissued ICD manifests as well as audio artefacts and mirrors.
- **Manifest**: the declarative whole-run record the consumer binds from: per-architecture entries (library directory, loader override and aliases, plugin-directory aliases), ICD location, audio locations, detected server.

## Success Criteria

### Measurable outcomes

- **SC-001**: after a capture, the host and the rootfs are byte-for-byte unchanged.
- **SC-002**: re-running the identical capture converges to the same on-disk result (links and mirrors replaced, not duplicated or conflicting).
- **SC-003**: every path the manifest names exists beneath the output root, and no artefact exists that the manifest fails to describe. The record claims what was produced.
- **SC-004**: the loader override is present in a manifest entry whenever that architecture's C library was captured.
- **SC-005**: zero captured files are opened for execution during the run.

## Assumptions

- The bundled rootfs carries a program loader for at least one supported architecture, or architectures are named explicitly.
- The host defaults to the running machine's root. Sound-server detection reflects the live session regardless of `--host` redirection.
- The output location is writable. The consumer reading the manifest binds the host at the supplied prefix.

## Edge Cases

- What happens when the prefix is `/` (empty after trimming) or relative? Refused. Links composed from it could never resolve inside the sandbox (FR-INVOKE-001).
- What happens on a host without the proprietary GPU stack when its seed names are in the frontier? They resolve to nothing and are passed over. The same frontier serves every host (FR-WALK-001).
- What happens when the C library never appears in the closure? The family stays with the rootfs. Taking nothing can never produce a mismatch (FR-GLIBC-001).
- What happens when no host ICD names a captured driver? The empty ICD path is recorded and the consumer leaves the rootfs's ICDs alone (FR-ICD-001).
- What happens when the host runs no sound server? No redirect is written. Plain ALSA already does the right thing (FR-AUDIO-001, FR-AUDIO-002).
- What happens when an ICD manifest names a captured driver by a path that cannot even be reduced to a name? Refused. A manifest that cannot be honoured must not pass without notice (FR-SAFETY-002).
- What happens when a 32-bit plugin was seeded but is not installed on the host? The plugin is skipped on that architecture, matching the walk's tolerance for absent seeds (FR-WALK-001, FR-AUDIO-002).

## Execution flow *(as-built)*

| # | Operation | Performed by | Source |
|---|---|---|---|
| 1 | Settle the invocation by checking the four coordinates (rootfs and host exist, prefix absolute and non-empty, output created) into the run context, and collapse the kind choices into the definite, never-empty set of stacks to capture, refusing "everything" combined with a narrower choice | [Command-Line Front End](../packages.md#command-line-front-end), [Run Context](../packages.md#run-context), [Seed Frontier](../packages.md#seed-frontier) | `src/cli/parser.rs`, `src/cli/executor.rs`, `src/env.rs`, `src/seeds.rs` |
| 2 | Assemble the seed frontier for the requested stacks, the entry-point libraries loaded at runtime by bare name that no dependency record reveals, merged and deduplicated when both stacks are wanted | [Seed Frontier](../packages.md#seed-frontier) | `src/seeds.rs` |
| 3 | Settle the architectures: explicit names resolved against the supported roster, or discovered from the loaders the rootfs actually carries. A rootfs that can run none of them is refused | [Architecture Reference](../packages.md#architecture-reference) | `src/arch.rs` |
| 4 | Per architecture, discover the reachable closure. Expand outward from the seeds across the host's dependency graph to resolve each name to a real host file of the right architecture. Skip kernel pseudo-libraries and the program loader, and pass over names the host lacks | [Dependency Discovery](../packages.md#dependency-discovery), [Filesystem Resolution](../packages.md#filesystem-resolution), [Shared Library Reading](../packages.md#shared-library-reading) | `src/walk/`, `src/tree.rs`, `src/shared_object.rs` |
| 5 | Per architecture, weigh every reachable library against its bundled counterpart and emit a host-pointing symlink where the host wins. Consult the comparison chain strongest-first (versioned ABI, exported symbols, filename digits), and a complete tie resolves to the host. Let version-name policy suppress internal churn. Defer the C-library family and settle it as one unit by the C library's own verdict. Gather the family's runtime helpers whenever the family was taken | [Library Capture and Emission](../packages.md#library-capture-and-emission), [Capture Verdict](../packages.md#capture-verdict), [Library Comparison](../packages.md#library-comparison), [ABI Capture Policy](../packages.md#abi-capture-policy) | `src/capture.rs`, `src/decide.rs`, `src/compare.rs`, `src/policy.rs` |
| 6 | Per architecture, when the host's C library was taken, resolve the matched-pair loader override (the host's real loader on the outer filesystem and the rootfs-side destination traced within the root's own symlink world) and finish the per-architecture description | [Per-Architecture Capture Pipeline](../packages.md#per-architecture-capture-pipeline), [Filesystem Resolution](../packages.md#filesystem-resolution) | `src/gpu/pipeline.rs`, `src/tree.rs` |
| 7 | GPU runs: reissue the host's Vulkan driver manifests whose driver was captured and collapse each absolute host path to a bare name so the sandbox's own search finds the captured copy. Leave manifests pointing at kept-in-rootfs drivers untouched since this waits for the pooled cross-architecture captured set | [Vulkan Driver Manifest Rewrite](../packages.md#vulkan-driver-manifest-rewrite) | `src/icd.rs` |
| 8 | On audio runs, detect the live sound server by socket liveness (the modern server preferred, stale socket files seen through) and move the captured ALSA bridge and SPA support plugins into the subdirectories their loaders search. Write the default-device redirect matching the server (none when no server runs), and mirror the host's ALSA data, PipeWire configuration, and SOF firmware topology as link forests pointing back through the sandbox-side prefix | [Audio Arrangement](../packages.md#audio-arrangement), [Domain-Agnostic Mechanics](../packages.md#domain-agnostic-mechanics) | `src/audio/`, `src/internal/tree_mirror.rs` |
| 9 | Fold every phase's findings (per-architecture entries, the rewritten-manifest location, the audio outcome and detected server) into the single declarative record and write it beneath the output root | [Output Manifest](../packages.md#output-manifest) | `src/manifest.rs`, `src/outcome.rs` |

The inter-stage hand-offs travel as the typed records of [Inter-Stage Records](../packages.md#inter-stage-records) (`src/outcome.rs`), so each phase's findings reach the next without re-derivation.

```mermaid
sequenceDiagram
  actor User
  participant Entry
  participant Context
  participant Orchestrator
  participant Seeds
  participant Arch
  participant PerArch
  participant Walk
  participant Tree
  participant Elf
  participant Capture
  participant Verdict
  participant Compare
  participant Policy
  participant Icd
  participant Audio
  participant Util
  participant Manifest
  participant Host
  participant Rootfs

  User->>Entry: generate ROOTFS OUT [--host] [--host-prefix] [--arch] [--kind]
  Entry->>Context: validate the four coordinates
  Entry->>Seeds: collapse kinds into the capture-request set
  Entry->>Orchestrator: settled context + capture request
  Orchestrator->>Seeds: merged seed frontier for the requested stacks
  Orchestrator->>Arch: settle architectures
  Arch->>Rootfs: discover loaders (when none named)
  loop per architecture
    Orchestrator->>PerArch: capture this architecture (the shared per-architecture spine)
    PerArch->>Walk: discover the closure from the seeds
    Walk->>Tree: resolve each soname to a real host file
    Tree->>Arch: consult the search locations
    Tree->>Elf: confirm the architecture marking
    Tree->>Host: probe the search locations
    Walk->>Elf: read each library's declared dependencies
    Elf->>Host: read the object's headers
    Walk-->>PerArch: reachable libraries
    PerArch->>Capture: weigh each library and emit links
    Capture->>Tree: find the bundled counterpart
    Tree->>Rootfs: resolve within the root (links confined)
    Capture->>Policy: select the version filter, hold the C-library family together
    Capture->>Verdict: which copy wins, per library
    Verdict->>Compare: weigh the pair through the chain
    Compare->>Elf: read versioned ABI and exported symbols
    Compare->>Host: read the host copy
    Compare->>Rootfs: read the bundled copy
    Capture-->>PerArch: taken libraries + whether libc was taken
    opt host C library was taken
      PerArch->>Tree: resolve the matched-pair loader
      Tree->>Host: locate the real host loader
      Tree->>Rootfs: resolve the override destination (links confined)
    end
    PerArch-->>Orchestrator: per-architecture description + taken set
  end
  opt gpu requested
    Orchestrator->>Icd: reissue manifests naming captured drivers
    Icd->>Host: read the host Vulkan ICD manifests
  end
  opt audio requested
    Orchestrator->>Audio: arrange the captured audio stack
    Audio->>Host: probe the live sound server (socket liveness)
    Audio->>Util: mirror host data trees as link forests
    Util->>Host: read the data and firmware trees
  end
  Orchestrator->>Manifest: fold findings, write manifest.json
  Entry-->>User: exit 0, progress on stderr
```

<!-- vale off -->
--8<-- "_glossary.md"
<!-- vale on -->
