# Packages

FlatCapsule captures two host userspace stacks — the GPU drivers paired to the running kernel and the audio clients paired to the live sound server — that a sandboxed application cannot freeze a bundled copy of. It reads the host and the bundled root filesystem side by side, weighs each library on both sides, lays down a per-architecture tree of host-pointing symlinks, and writes a manifest a separate consumer later reads to perform the binds. The code is divided into modules that follow the run as a pipeline: a command-line edge, a shared read-only run context, an orchestrator, then a chain of discovery → comparison → capture stages flanked by GPU and audio finishing passes, with reference data, filesystem resolution, capture policy, inter-stage records, the output schema, a read-only inspection mode, and a thin domain-agnostic tier underneath.

## Command-Line Front End

Turns the words the operating system hands the program into a validated statement of what was asked, then drives the matching work to its end.

*Source: `src/cli/` (`parser.rs`, `executor.rs`), `src/main.rs`*

**Invocation grammar and surface validation**

Owns the exact shape every run may take: which operation, which options, which defaults, and the light checking that can be settled from the words alone before any filesystem is touched. Its responsibility ends the moment a decision needs the host or rootfs to resolve.

**Operation dispatch**

Takes the settled intent and surrenders the run to the behaviour that belongs to it: building the read-only run context for a real capture, or steering a read-only inspection to its diagnostics and handing each result to the shared renderer. It chooses among the pipelines and supplies their inputs; it performs none of the work itself.

**Process edge**

The outermost translation between a line of words and a single exit status, turning a failure into a legible message on the error stream rather than a stack trace.

## Run Context

Holds the settled, read-only facts of one capture — where the host lives, where the bundled rootfs lives, where output goes, and the sandbox-side prefix the consumer will expose the host at — in one shared home, so every stage consults them instead of passing the same paths hand to hand.

*Source: `src/env.rs`*

**Validated coordinate set**

Confirms the host and rootfs exist, holds the sandbox-side prefix to an absolute well-formed value, and brings the output location into being, so every later phase can trust the four coordinates without re-checking them.

**Per-architecture narrowing**

Yields a borrowing view that pairs the shared coordinates with exactly one architecture, so the per-architecture stages hold the view instead of the bare context — holding it *is* the proof an architecture is in scope, so the question "which architecture?" always has an answer and can never be asked too early. The cross-architecture stages, which have no single architecture to name, read the shared context as it is.

**Resolution-view vending**

The narrowed view hands out a host-side and a rootfs-side view of the filesystem already scoped to its architecture, so the discovery and capture stages reach the filesystem through one door rather than each carrying a root path and an architecture around. The context owns the coordinates; every view borrows them.

## Capture Orchestration

The conductor for one capture run: it sequences the independent phases, carries each one's findings to the next, and at the end folds everything gathered into the description the consumer will read.

*Source: `src/resolver.rs`*

**Run conductor**

Settles up front which entry-point libraries the walks begin from and which architectures are served, then runs the phases in the one order their dependencies allow: capture first, because the Vulkan and audio finishing steps both need to know what was taken, then each finishing step only if its kind was asked for, then the write. It is deliberately thin on knowledge — it knows the shape of the run and nothing about how a library is weighed, an ICD rewritten, or a server detected.

## Architecture Reference

Holds the settled, static knowledge of every machine the tool serves — each architecture's canonical name, the ELF marking its objects carry, where its loader lives, and where its libraries and audio plugins are searched for — together with the roster queries that answer which architectures a request names and which a rootfs can run.

*Source: `src/arch.rs`*

**Supported-architecture roster**

A small fixed body of per-architecture facts with no per-run state, sharable by every stage that must name an architecture.

**Roster queries**

Turning an architecture name from outside into a reference entry, resolving a list of requested architectures (or standing in the whole roster as the default), and discovering which architectures a given rootfs can actually execute.

**Per-architecture predicates**

Answering, from the static facts alone, whether a file is this architecture's ELF object and whether a name encountered in a walk is in fact this architecture's program loader rather than an ordinary library.

## Filesystem Resolution

Resolves a bare library name or a program loader to a concrete file — a question about one architecture within one filesystem tree — scoped to a root and an architecture, with the symlink discipline the host and rootfs trees differ on made an explicit property rather than two near-parallel routines.

*Source: `src/tree.rs`*

**Rooted resolution view**

An architecture projected onto one root, answering two questions: where a soname resolves to a real file beneath that root, rejecting any candidate bearing the wrong architecture's marking; and where this architecture's loader resolves — following links out into the real filesystem for the host tree, or confining them within the root for the rootfs tree, since once a root becomes the world's top an absolute link must lead back to the root rather than escape to the host.

## Seed Frontier

Names the entry-point library identities each architecture's inventory walk must begin from — the libraries a stack loads at runtime by bare name, which appear in no static dependency record for a walk to follow.

*Source: `src/seeds.rs`*

**Per-kind seed rosters**

The GPU and audio frontiers kept apart so a request for one need not drag in the other, vendor-neutral wherever the host's own implementation will be pulled in transitively and explicit wherever the host loads a library by name with no record left behind.

**Capture-kind vocabulary**

The small enumeration of what a capsule can be for, with the merge that lets a combined run cover both closures in a single walk rather than retracing the libraries they share.

**Capture-request set**

The settled form of one run's request: an ordered, deduplicated set of kinds that can never be empty — asking for nothing means asking for everything, by construction — owning the merged seed frontier and the one-line spelling the progress stream shows, so the orchestrator asks whether a stack was wanted instead of threading a flag per stack.

## Dependency Discovery

The discovery stage of a capture: starting from the seed frontier, it expands outward across the host's dependency graph for one architecture until every reachable library has been found.

*Source: `src/walk/` (`walker.rs`, `entry.rs`)*

**Inventory walk**

Performs the closure expansion for one architecture, remembering both the names and the real files already visited so the host's cyclic dependency graph cannot send it looping or listing a library twice. It draws no host-versus-rootfs conclusions; it answers only what is reachable, leaving every keep-or-replace judgement downstream.

**Found-library record**

The single unit crossing the seam to the next stage: a library the walk reached, reduced to the name the loader would match it under and the real host file that name resolved to.

## Shared Library Reading

The one reader that opens a library file and lifts the facts buried in its object format — its self-declared name, the libraries it needs, the symbols it exports, and the versioned ABI it publishes — into plain values, so the rest of the system stays innocent of the binary format.

*Source: `src/shared_object.rs`*

**Object-format reader**

Concentrates all knowledge of how a library names itself, declares its dependencies, publishes its exported symbols, and declares its version namespace, never loading or running the code and never touching the file beyond reading its bytes. Alongside the full read it offers a cheap header-only reading of the architecture marking, so the per-architecture resolution can reject a wrong-architecture candidate without decoding the whole object.

## Library Comparison

Weighs a host library against its bundled counterpart objectively, so the capture stage can be told which copy is safe to take. It measures divergence and nothing more — blind to which architecture is served, why a capture was requested, and what the consumer will do with the verdict.

*Source: `src/compare.rs`*

**Ordered comparison chain**

The three angles from which two copies of a library are weighed, strongest first: the precise versioned ABI each publishes, the raw set of symbols each exports, and finally the version digits in the filenames. Each angle reduces its finding to one signed signal — lean toward the rootfs, lean toward the host, or abstain — and the two set-based angles share a single reading of how two name sets differ, so they are one body of logic asked of two different sets.

## ABI Capture Policy

Holds the governing knowledge the keep-or-take decision depends on but which is not itself part of the measuring: which libraries form an indivisible set that must be taken or kept whole, and which of a library's published version names reflect a real ABI promise rather than internal churn.

*Source: `src/policy.rs`*

**Indivisible-family policy**

The membership roll of the libraries that ship and version as one matched set and so may never be split across host and rootfs, together with the extra runtime helpers that must accompany the family when it is taken.

**Version-name significance policy**

The per-library rule that separates the version names worth counting from internal namespaces that shift between releases without signalling any real change, so a copy is never judged newer merely because its private bookkeeping moved on.

## Capture Verdict

Distils the single plain decision per library pair — keep the bundled copy or reach for the host's — from the comparison chain's separate measurements, because the capture phase needs one answer, not a pile of evidence.

*Source: `src/decide.rs`*

**Pair verdict**

Walks the comparison chain in its order of strength and stops at the first angle that expresses a preference, collapsing every shade of evidence into the one binary fork the capture phase can act on, and falling back to the host when every angle abstains.

## Library Capture and Emission

Where the per-library decision is made and acted on for one architecture's inventory: each reachable library is weighed, and where the host wins a host-pointing link is left behind for the sandbox loader to follow.

*Source: `src/capture.rs`*

**Per-architecture capture**

Classifies each library and emits a link where the host copy is taken, while holding the indivisible C-library family aside until the verdict on the C library itself is known so the whole family is settled together rather than risking a process that cannot start. It reports back the libraries actually taken and the single fact the GPU stage needs next — whether the host's C library was among them.

## Per-Architecture Capture Pipeline

The per-architecture sequencing that turns one architecture's seed frontier into its finished description: discover the reachable host libraries, weigh each against its bundled counterpart, and keep the host's loader paired with its C library when that library is taken. Despite living in a module named for the GPU, this is the general capture path, not a GPU-only one — the orchestrator hands it the merged GPU-and-audio seed frontier and runs it for every capture, so an audio-only run walks the audio seeds through this same pipeline, and the entry it returns carries each architecture's audio plugin-directory locations as well as its library directory and loader override.

*Source: `src/gpu/` (`pipeline.rs`)*

**One-architecture pipeline**

Stands up the discovery and capture stages for a single architecture and turns one architecture's seed list into one architecture's finished description plus the set of libraries it took. It is only the sequencing; how two libraries are compared and how the result is bound later live deliberately outside it.

## Vulkan Driver Manifest Rewrite

The cross-architecture finishing step for the GPU side: the host's Vulkan installable-client-driver manifests, which name their driver by an absolute host path, are reissued into the output with that path reduced to a bare name so the sandbox's own search resolves it to the captured copy.

*Source: `src/icd.rs`*

**Manifest reissuer**

Rewrites only the manifests whose driver was genuinely taken, leaving the rest untouched because the bundled rootfs already advertises those drivers correctly. This is why it must wait until capture across every architecture is complete — the decision is made against the pooled set of everything taken.

## Audio Arrangement

The audio counterpart to the Vulkan finishing step: once every architecture is decided, the captured audio client libraries are arranged so a sandboxed application can actually make sound.

*Source: `src/audio/` (`pipeline.rs`, `server.rs`)*

**Arrangement pass**

Relocates the captured bridge plugins into the sub-directories their loaders search, writes a default-device redirect steering unaware ALSA clients at whichever server the host runs, and mirrors the host's audio data and firmware so the client can find its configuration. The whole shape of the arrangement turns on one fact the application cannot influence — which sound server owns the session.

**Sound-server detection**

The private fact the arrangement turns on, decided behind the facade by probing the session's runtime area for a server genuinely accepting connections, surfaced to callers only as part of what the arrangement reports.

## Inter-Stage Records

The structured language in which one stage tells the next exactly what it found and did, in place of loose position-only groupings that say nothing about what each piece means.

*Source: `src/outcome.rs`*

**Hand-off records**

The typed shapes for each seam in the run: what one architecture's classification produced, what its whole per-architecture pass came to, and what the audio pass left behind, so the orchestrator can fold each result into the manifest without re-deriving it. These are plain data — the work lives in the stages that fill them in.

**Cross-architecture pool**

The one record here that is more than plain data. It accumulates every per-architecture pass into the whole-run picture, holding both the finished manifest entries in capture order and the flat set of every host library name taken for any architecture. Its accumulation rule and its membership query live on the record itself rather than in any stage, because pooling is the record's own invariant — and it is what the Vulkan manifest rewrite and the audio arrangement consult to learn which drivers and plugins were taken across all architectures.

## Output Manifest

The producer side of the contract between capture and launch: one declarative document stating exactly what host userspace the consumer must bind into the sandbox and where, with the one act of writing it to disk.

*Source: `src/manifest.rs`*

**Whole-run summary**

Folds every phase's findings into one serialisable shape, keeping the audio fields absent unless audio was actually captured so an absent field honestly means "this stack was not touched" rather than "captured but empty". It knows nothing of how a bind is performed; it states what was found and leaves consumption to the reader.

**Sound-server schema type**

The enumeration of which server a session talks to, declared here as part of the output contract; the act of detecting which case is true lives with the audio stage that consumes it.

## Read-Only Host Inspection

The diagnostics a user runs before committing to a capture: it looks at the host exactly as a capture would — which cards are present, which kernel driver and userspace family each implies, whether the expected libraries exist per architecture, and which sound server is live — but takes nothing and writes nothing. It is divided along two seams: probe apart from report, and graphics apart from audio, with the one availability probe both report sides share living apart from either.

*Source: `src/inspect/` (`dri.rs`, `gpu.rs`, `audio.rs`, `availability.rs`)*

**Card and userspace probe**

Reads the raw graphics truth the host presents — a card detected at its device node with its kernel driver and PCI identity, and the vendor userspace world expected to drive it. Each open-source family member owns its own facts (the kernel names that reveal it, the libraries it expects, the name it is shown under), so the mapping from a kernel driver to a library list exists in exactly one place.

**Graphics report**

Shapes what the probe found into the display-ready record the renderer turns into output — identities as readable text, the userspace world named in words, the per-architecture verdict folded in as a straight projection of the shared availability check.

**Audio report**

Names the live sound server and, per architecture, which audio client libraries the host carries, shaped into its own display-ready record by the same projection.

**Per-architecture availability check**

The single probe both report sides share: for a card's expected libraries or for the audio client set, which the host can actually offer for one architecture and which it cannot.

## Domain-Agnostic Mechanics

A thin tier of pure mechanics that know nothing of graphics or audio: flattening a result tree into grep-friendly text, presenting a report in whichever of the flat-or-structured forms a caller asked for, and reproducing a host directory as a forest of links so its files stay borrowable from inside the sandbox without being copied.

*Source: `src/internal/` (`shout.rs`, `report.rs`, `tree_mirror.rs`)*

**Plain-text flattener**

The workspace-wide one-leaf-per-line dotted encoding, told only about an already-serialised value tree and ignorant of whether that tree describes cards, servers, or anything else.

**Dual-form report renderer**

Presents any serialisable report in the flat form, through the flattener, or as indented structured text, given the scope its keys hang under and the chosen form. There is one renderer for every inspection result rather than a pair of print routines per report type.

**Link-forest primitive**

Reproduces a directory's shape under a destination as links pointing back at the originals through the consumer's mount prefix, so host data is borrowed rather than duplicated; the meaning of any particular tree stays with the caller.
