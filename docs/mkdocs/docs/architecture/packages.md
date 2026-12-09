# Packages

FlatCapsule captures two host userspace stacks (the GPU drivers paired to the running kernel and the audio clients paired to the live sound server) that a sandboxed application cannot freeze a bundled copy of. It reads the host and the bundled root filesystem side by side. It weighs each library on both sides and lays down a per-architecture tree of host-pointing symlinks. It then writes a manifest a separate consumer later reads to perform the binds. The code divides into modules that follow the run as a pipeline. A command-line edge, a shared immutable run context, an orchestrator, then a chain of discovery → comparison → capture stages flanked by GPU and audio finishing passes, with reference data, filesystem resolution, capture policy, inter-stage records, the output schema, an inspection mode that changes nothing, and a thin domain-agnostic tier underneath.

## Command-Line Front End

Turns the words the operating system hands the program into a validated statement of the request, then drives the matching work to its end.

*Source: `src/cli/` (`parser.rs`, `executor.rs`), `src/main.rs`*

**Invocation grammar and surface validation**

Owns the exact shape every run may take, from the operation and its options and defaults through the light checking that the words alone can settle before any code touches a filesystem. Its responsibility ends the moment a decision needs the host or rootfs to resolve.

**Operation dispatch**

Takes the settled intent and surrenders the run to the behaviour that belongs to it: building the immutable run context for a real capture, or steering an inspection that changes nothing to its diagnostics and handing each result to the shared renderer. It chooses among the pipelines and supplies their inputs. It performs none of the work itself.

**Process edge**

The outermost translation between a line of words and a single exit status, turning a failure into a legible message on the error stream rather than a stack trace.

## Run Context

Holds the settled, immutable facts of one capture (where the host lives, where the bundled rootfs lives, where output goes, and the sandbox-side prefix the consumer will expose the host at) in one shared home, so every stage consults them instead of passing the same paths hand to hand.

*Source: `src/env.rs`*

**Validated coordinate set**

Confirms the host and rootfs exist and holds the sandbox-side prefix to an absolute well-formed value. It brings the output location into existence, so every later phase can trust the four coordinates without re-checking them.

**Per-architecture narrowing**

Yields a borrowing view that pairs the shared coordinates with one architecture, so the per-architecture stages hold the view instead of the bare context. Holding it proves an architecture sits in scope, so the question "which architecture?" always has an answer and can never arrive too soon. The cross-architecture stages have no single architecture to name, and they read the shared context as it stands.

**Resolution-view vending**

The narrowed view hands out a host-side and a rootfs-side view of the filesystem already scoped for its architecture, so the discovery and capture stages reach the filesystem through one door rather than each carrying a root path and an architecture around. The context owns the coordinates, and every view borrows them.

## Capture Orchestration

Conducts one capture run. It sequences the independent phases and carries each one's findings to the next. At the end it folds everything gathered into the description the consumer will read.

*Source: `src/resolver.rs`*

**Run conductor**

Settles up front which entry-point libraries the walks begin from and which architectures the run serves, then runs the phases in the one order their dependencies allow. Capture comes first, because the Vulkan and audio finishing steps both need the capture result. Then each finishing step runs if the request asked for its kind. Then comes the write. It stays thin on knowledge. It knows the shape of the run and nothing about library weighing, ICD rewrites, or server detection.

## Architecture Reference

Holds the settled, static knowledge of every machine the tool serves (each architecture's canonical name, the ELF marking its objects carry, where its loader lives, and where the tool searches for its libraries and audio plugins) together with the roster queries that answer which architectures a request names and which a rootfs can run.

*Source: `src/arch.rs`*

**Supported-architecture roster**

A small fixed body of per-architecture facts with no per-run state, sharable by every stage that must name an architecture.

**Roster queries**

Turning an architecture name from outside into a reference entry and resolving a list of requested architectures (or standing in the whole roster as the default). It also discovers which architectures a rootfs can execute.

**Per-architecture predicates**

Answering, from the static facts alone, whether a file matches this architecture's ELF object and whether a name encountered in a walk identifies this architecture's program loader rather than an ordinary library.

## Filesystem Resolution

Resolves a bare library name or a program loader to a concrete file (a question about one architecture within one filesystem tree) scoped to a root and an architecture, with the symlink discipline the host and rootfs trees differ on made an explicit property rather than two near-parallel routines.

*Source: `src/tree.rs`*

**Rooted resolution view**

An architecture projected onto one root, answering two questions. First, where a soname resolves to a real file beneath that root, rejecting any candidate bearing the wrong architecture's marking. Second, where this architecture's loader resolves, following links out into the real filesystem for the host tree or confining them within the root for the rootfs tree. Once a root becomes the world's top, an absolute link must lead back to the root rather than escape to the host.

## Seed Frontier

Names the entry-point library identities each architecture's inventory walk must begin from: the libraries a stack loads at runtime by bare name, which appear in no static dependency record for a walk to follow.

*Source: `src/seeds.rs`*

**Per-kind seed rosters**

The GPU and audio frontiers kept apart so a request for one need not drag in the other, vendor-neutral wherever the host's own driver arrives transitively and explicit wherever the host loads a library by name with no record left behind.

**Capture-kind vocabulary**

The small enumeration of what a capsule can serve, with the merge that lets a combined run cover both closures in a single walk rather than retracing the libraries they share.

**Capture-request set**

The settled form of one run's request. It holds an ordered deduplicated set of kinds that never comes up empty by construction, because asking for nothing means asking for everything. It owns the merged seed frontier and the one-line spelling the progress stream shows. The orchestrator then asks whether the run wants a stack instead of threading a flag per stack.

## Dependency Discovery

The discovery stage of a capture. Starting from the seed frontier, it expands outward across the host's dependency graph for one architecture until every reachable library turns up.

*Source: `src/walk/` (`walker.rs`, `entry.rs`)*

**Inventory walk**

Performs the closure expansion for one architecture, remembering both the names and the real files already visited so the host's cyclic dependency graph cannot send it looping or listing a library twice. It draws no host-versus-rootfs conclusions. It answers what remains reachable, leaving every keep-or-replace judgement downstream.

**Found-library record**

The single unit crossing the seam to the next stage: a library the walk reached, reduced to the name the loader would match it under and the real host file that name resolved to.

## Shared Library Reading

The one reader that opens a library file and lifts the facts buried in its object format (its self-declared name, the libraries it needs, the symbols it exports, and the versioned ABI it publishes) into plain values, so the rest of the system stays innocent of the binary format.

*Source: `src/shared_object.rs`*

**Object-format reader**

Concentrates all knowledge of how a library describes itself. It reads the declared name and the dependencies. It collects the exported symbols and the published version namespace. It never loads or runs the code and never touches the file beyond reading its bytes. Alongside the full read it offers a cheap header reading of the architecture marking, so the per-architecture resolution can reject a wrong-architecture candidate without decoding the whole object.

## Library Comparison

Weighs a host library against its bundled counterpart objectively, so the capture stage knows which copy it takes. It measures divergence and nothing more. The architecture served, the capture reason, and the consumer's use of the verdict all lie outside its view.

*Source: `src/compare.rs`*

**Ordered comparison chain**

The comparison chain weighs two copies of a library, starting from the strongest angle. It starts with the precise versioned ABI each publishes. It then takes the raw set of symbols each exports. Last comes the version digits in the filenames. Each angle reduces its finding to one signed signal. The signal leans toward the rootfs or toward the host. Otherwise it abstains. Both set-based angles share a single reading of how two name sets differ, so they form one body of logic asked of two different sets.

## ABI Capture Policy

Holds the governing knowledge the keep-or-take decision depends on but which stays outside the measuring itself: which libraries form an indivisible set that the run must take or keep whole, and which of a library's published version names reflect a real ABI promise rather than internal churn.

*Source: `src/policy.rs`*

**Indivisible-family policy**

The membership roll of the libraries that bundle and version as one matched set and so may never split across host and rootfs, together with the extra runtime helpers that must travel with the family when the run takes it.

**Version-name significance policy**

The per-library rule that separates the version names worth counting from internal namespaces that shift between releases without signalling any real change, so no copy ever counts as newer merely because its private bookkeeping moved on.

## Capture Verdict

Distils the single plain decision per library pair (keep the bundled copy or reach for the host's) from the comparison chain's separate measurements, because the capture phase needs one answer, not a pile of evidence.

*Source: `src/decide.rs`*

**Pair verdict**

Walks the comparison chain in its order of strength and stops at the first angle that expresses a preference, collapsing every shade of evidence into the one binary fork the capture phase can act on, and falling back to the host when every angle abstains.

## Library Capture and Emission

Where the run makes and acts on the per-library decision for one architecture's inventory. It weighs each reachable library, and where the host wins it leaves a host-pointing link behind for the sandbox loader to follow.

*Source: `src/capture.rs`*

**Per-architecture capture**

Classifies each library and emits a link where the run takes the host copy, while holding the indivisible C-library family aside until the verdict on the C library itself arrives so the whole family settles together rather than risking a process that cannot start. It reports back the libraries the run actually took and the single fact the GPU stage needs next: whether the host's C library came among them.

## Per-Architecture Capture Pipeline

The per-architecture sequencing that turns one architecture's seed frontier into its finished description. It discovers the reachable host libraries and weighs each against its bundled counterpart. It keeps the host's loader paired with its C library when the run takes that library. Despite living in a module named for the GPU, this path covers general capture rather than GPU capture alone. The orchestrator hands it the merged GPU-and-audio seed frontier and runs it for every capture, so a run that wants audio alone walks the audio seeds through this same pipeline, and the entry it returns carries each architecture's audio plugin-directory locations as well as its library directory and loader override.

*Source: `src/gpu/` (`pipeline.rs`)*

**One-architecture pipeline**

Stands up the discovery and capture stages for a single architecture and turns one architecture's seed list into one architecture's finished description plus the set of libraries it took. It handles the sequencing alone. How the run compares two libraries and how a later step binds the result live outside it.

## Vulkan Driver Manifest Rewrite

The cross-architecture finishing step for the GPU side. It reissues the host's Vulkan installable-client-driver manifests into the output. These manifests name their driver by an absolute host path, and the reissue reduces that path to a bare name so the sandbox's own search resolves it to the captured copy.

*Source: `src/icd.rs`*

**Manifest reissuer**

Rewrites the manifests whose driver the run did take, leaving the rest untouched because the bundled rootfs already advertises those drivers. That timing explains why it must wait until capture across every architecture finishes. The decision uses the pooled set of everything taken.

## Audio Arrangement

The audio counterpart to the Vulkan finishing step. Once the run decides every architecture, it arranges the captured audio client libraries so a sandboxed application can make sound.

*Source: `src/audio/` (`pipeline.rs`, `server.rs`)*

**Arrangement pass**

Relocates the captured bridge plugins into the sub-directories their loaders search, then writes a default-device redirect that steers unaware ALSA clients at whichever server the host runs. It also mirrors the host's audio data and firmware so the client can find its configuration. The whole shape of the arrangement turns on one fact the application cannot influence: which sound server owns the session.

**Sound-server detection**

The private fact the arrangement turns on, decided behind the facade by probing the session's runtime area for a server that accepts real connections, surfaced to callers as part of what the arrangement reports.

## Inter-Stage Records

The structured language in which one stage tells the next what it found and did, in place of loose position groupings that say nothing about what each piece means.

*Source: `src/outcome.rs`*

**Hand-off records**

The typed shapes for each seam in the run, covering what one architecture's classification produced, what its whole per-architecture pass came to, and what the audio pass left behind. The orchestrator can then fold each result into the manifest without re-deriving it. These shapes hold plain data, and the work lives in the stages that fill them in.

**Cross-architecture pool**

The one record here that goes beyond plain data. It accumulates every per-architecture pass into the whole-run picture, holding both the finished manifest entries in capture order and the flat set of every host library name taken for any architecture. Its accumulation rule and its membership query live on the record itself rather than in any stage, because pooling stays the record's own invariant. The Vulkan manifest rewrite and the audio arrangement consult it to learn which drivers and plugins the capture took across all architectures.

## Output Manifest

The producer side of the contract between capture and launch: one declarative document that states what host userspace the consumer must bind into the sandbox and where, with the one act of writing it to disk.

*Source: `src/manifest.rs`*

**Whole-run summary**

Folds every phase's findings into one serialisable shape, keeping the audio fields absent unless the run captured audio, so an absent field means "this stack went untouched" rather than "captured but empty". It knows nothing of how a bind happens. It states what the run found and leaves consumption to the reader.

**Sound-server schema type**

The enumeration of which server a session talks to, declared here as part of the output contract. The act of detecting which case holds lives with the audio stage that consumes it.

## Host Inspection Without Writes

The diagnostics a user runs before committing to a capture. It looks at the host as a capture would. It reports which cards sit on the host and which kernel driver and userspace family each implies. It checks whether the expected libraries exist per architecture and which sound server runs live. Yet it takes nothing and writes nothing. It divides along two seams. One seam separates probe from report. The other separates graphics from audio. The one availability probe both report sides share lives apart from either.

*Source: `src/inspect/` (`dri.rs`, `gpu.rs`, `audio.rs`, `availability.rs`)*

**Card and userspace probe**

Reads the raw graphics truth the host presents, including a card detected at its device node with its kernel driver and PCI identity, and the vendor userspace world expected to drive it. Each open-source family member owns its own facts. The kernel names reveal it, while the libraries it expects and the name it appears under complete the set. That fact set makes the mapping from a kernel driver to a library list live in one place.

**Graphics report**

Shapes what the probe found into the display-ready record the renderer turns into output (identities as readable text, the userspace world named in words, the per-architecture verdict folded in as a straight projection of the shared availability check).

**Audio report**

Names the live sound server and, per architecture, which audio client libraries the host carries, shaped into its own display-ready record by the same projection.

**Per-architecture availability check**

The single probe both report sides share: for a card's expected libraries or for the audio client set, which the host can actually offer for one architecture and which it cannot.

## Domain-Agnostic Mechanics

A thin tier of pure mechanics that know nothing of graphics or audio. It flattens a result tree into grep-friendly text. It presents a report in whichever of the flat-or-structured forms a caller asked for. It reproduces a host directory as a forest of links so its files stay borrowable from inside the sandbox without copying them.

*Source: `src/internal/` (`shout.rs`, `report.rs`, `tree_mirror.rs`)*

**Plain-text flattener**

The workspace-wide one-leaf-per-line dotted encoding, told about an already-serialised value tree alone and ignorant of whether that tree describes cards, servers, or anything else.

**Dual-form report renderer**

Presents any serialisable report in the flat form, through the flattener, or as indented structured text, given the scope its keys hang under and the chosen form. One renderer covers every inspection result rather than a pair of print routines per report type.

**Link-forest primitive**

Reproduces a directory's shape under a destination as links pointing back at the originals through the consumer's mount prefix, so host data stays borrowed rather than duplicated. The meaning of any tree stays with the caller.
