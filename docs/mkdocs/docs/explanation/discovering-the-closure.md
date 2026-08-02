---
tags:
  - explanation
  - flatcapsule
---

# Discovering the closure

The host's `/usr/lib` contains thousands of shared objects; only a few dozen belong to the GPU stack. The rest — `libssl.so.3`, `libcurl.so.4`, `libsqlite3.so.0` — have nothing to do with graphics. If the comparator chain ran against every library on the host, the captured set would include hundreds of unrelated files, the application's tested libraries would be replaced with host copies, and the process would crash with symbol-version errors from libraries FlatCapsule should never have touched.

Getting the right list — the **closure** of host libraries reachable from GPU entry points — is the job of two cooperating mechanisms: a fixed seed list that names the entry points, and a walker that follows dependency chains from those entry points outward.

## The walker: breadth-first traversal

The [seed list](seed-assembly.md) names the entry points — the SONAMEs at the top of the GPU stack that `DT_NEEDED` traversal alone would never reach. The walker turns them into a closure — the complete set of host files reachable through `DT_NEEDED` chains, with cycles broken and virtual libraries filtered.

The walk is breadth-first. Each iteration pulls one SONAME from a queue, resolves it to a canonical absolute path on the host filesystem, parses the ELF header to read its `DT_NEEDED` list, and queues every newly-discovered SONAME. A visited-paths set prevents the same file from being traversed twice; a visited-SONAMEs set prevents the same SONAME from being resolved twice. When the queue empties, the closure list holds every distinct file reachable from any seed.

Three classes of SONAME are filtered before resolution. **Virtual SONAMEs** — `linux-vdso.so.1`, `linux-gate.so.1` — are kernel-injected pseudo-libraries that correspond to no file on disk. **The runtime linker** — `ld-linux-x86-64.so.2` — is loaded by the kernel through `PT_INTERP` before `LD_LIBRARY_PATH` is consulted; it does not belong in the captured-libraries directory. **Wrong-architecture candidates** — an i386 library encountered during an x86_64 walk — are rejected by checking the ELF machine type against the target architecture.

## What the walker does not do

The walker reads only the host filesystem. It does not read the rootfs at all. The comparator chain is what reads the rootfs's copies of each library to decide which side wins; the walker's contract is to produce the set of host files eligible for comparison. The walker also never loads any library — it parses ELF metadata through a parser library, never invoking the dynamic linker. Actual loading happens at application launch time, inside the sandbox, against the symlinks the capture phase emits.

The walker also makes no decisions about capture. Every file it appends to the closure list is *eligible* for capture, not *captured*. The comparator chain makes the capture decision per entry; the walker's output is the input to that decision.

--8<-- "_glossary.md"
