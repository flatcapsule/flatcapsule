---
tags:
  - explanation
  - flatcapsule
---

# Discovering the closure

The host's `/usr/lib` contains thousands of shared objects, and dozens belong to the GPU stack. The rest (`libssl.so.3`, `libcurl.so.4`, `libsqlite3.so.0`) have nothing to do with graphics. Suppose the comparator chain ran against every library on the host. The captured set would then include hundreds of unrelated files and replace the application's tested libraries with host copies. The process would crash with symbol-version errors from libraries FlatCapsule should never have touched.

The **closure** of host libraries reachable from GPU entry points comes from two cooperating mechanisms. A fixed seed list names the entry points, and a walker follows dependency chains from those entry points outward.

## The walker: breadth-first traversal

The [seed list](seed-assembly.md) names the entry points, the SONAMEs at the top of the GPU stack that `DT_NEEDED` traversal alone would never reach. The walker turns them into a closure: the complete set of host files reachable through `DT_NEEDED` chains, with cycles broken and virtual libraries filtered.

The walk runs breadth-first. Each iteration pulls one SONAME from a queue and resolves it to a canonical absolute path on the host filesystem. It then parses the ELF header to read its `DT_NEEDED` list and queues every newly-discovered SONAME. A visited-paths set stops the same file from undergoing traversal twice. A visited-SONAMEs set stops the same SONAME from resolving twice. When the queue empties, the closure list holds every distinct file reachable from any seed.

FlatCapsule filters three classes of SONAME before resolution. **Virtual SONAMEs** (`linux-vdso.so.1`, `linux-gate.so.1`) count as kernel-injected pseudo-libraries that correspond to no file on disk. **The runtime linker** (`ld-linux-x86-64.so.2`) arrives through the kernel via `PT_INTERP` before anything consults `LD_LIBRARY_PATH`, so it does not belong in the captured-libraries directory. **Wrong-architecture candidates** (an i386 library encountered during an x86_64 walk) fail the check that compares the ELF machine type against the target architecture.

## What the walker does not do

The walker reads the host filesystem alone. It does not read the rootfs at all. The comparator chain reads the rootfs's copies of each library to decide which side wins, while the walker's contract comes down to producing the set of host files eligible for comparison. The walker also loads no library. It parses ELF metadata through a parser library and never invokes the runtime linker. Actual loading happens at application launch time, inside the sandbox, against the symlinks the capture phase emits.

The walker also makes no decisions about capture. Every file it appends to the closure list stays *eligible* for capture rather than *captured*. The comparator chain makes the capture decision per entry. The walker's output becomes the input to that decision.

<!-- vale off -->
--8<-- "_glossary.md"
<!-- vale on -->
