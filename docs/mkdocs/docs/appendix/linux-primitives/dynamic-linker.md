---
tags:
  - appendix
  - linux-primitives
---

# The program loader

When the Linux kernel runs a program linked against shared libraries, which covers almost every program on a typical Linux system, it does not run the program directly. Inside every Linux **executable** sits a small field called `PT_INTERP` that holds the absolute path of a helper program: the **program loader**. On x86_64 Linux that path conventionally reads `/lib64/ld-linux-x86-64.so.2`. The kernel reads the field and runs the program loader. The program loader takes over from there.

The program loader makes the program's shared-library references resolvable. Inside an executable file sits a list of the libraries the program needs at runtime, its `DT_NEEDED` declarations, and the loader's first task involves reading that list and loading each library from somewhere on the user's filesystem. Each loaded library carries its own `DT_NEEDED` list, which the loader also processes, recursively, until the full transitive dependency closure completes. The loader then transfers control to the program's `_start` entry point, which calls `main()`.

## How the program loader finds libraries

The loader's `DT_NEEDED` entries hold *names*, not paths: `libssl.so.3`, `libGL.so.1`, `libsqlite3.so.0`. The loader must translate each name into an actual file on the filesystem. It does this by searching a list of directories in priority order, and that priority order makes bundle-format portability possible.

The search order, close to what a current loader uses:

1. **`DT_RPATH`**: directories embedded inside the executable itself at compile time. Deprecated in favour of `DT_RUNPATH` but still honored when present. Historically it served build-output binaries that needed to find their build-tree libraries. Today patchelf-style tools use it to bake a path into a bundled binary.

2. **`LD_LIBRARY_PATH`**: an environment variable the loader reads at startup. It searches anything listed there before the system-default directories. AppImage manipulates this variable to make bundled libraries findable, and consumers that use captured-libraries directories prepend their captured paths to it.

3. **`DT_RUNPATH`**: like `DT_RPATH` but checked after `LD_LIBRARY_PATH`. Some build systems use it to record paths relative to the binary's location (`$ORIGIN`-relative).

4. **`/etc/ld.so.cache`**: a precomputed cache of every shared library the system administrator has registered through `ldconfig`. The system builds it once per change, and a lookup costs one read at load time.

5. **Standard system directories**: `/lib`, `/usr/lib`, `/lib64`, `/usr/lib64`, and the multiarch directories (`/usr/lib/x86_64-linux-gnu/` on Debian-derived systems).

The first directory in the search order that contains a file matching the requested soname wins. The loader stops looking and loads that file.

## How `LD_LIBRARY_PATH` enables portable bundles

`LD_LIBRARY_PATH` gives the running process the one search-path entry it can *set itself* (or receive from a parent process). Everything else in the order stays fixed at compile time or system-administration time. The application's launch script can change `LD_LIBRARY_PATH` alone.

A bundle's launch script can prepend its own library directory to `LD_LIBRARY_PATH` and rely on the loader to search the bundled directory first. AppImage's `AppRun` script does this:

```sh
HERE="$(dirname "$(readlink -f "$0")")"
export LD_LIBRARY_PATH="$HERE/usr/lib:$LD_LIBRARY_PATH"
exec "$HERE/usr/bin/myapp" "$@"
```

`HERE` holds the AppImage's mount-point. The script sets `LD_LIBRARY_PATH` so that `$HERE/usr/lib` (the bundled libraries) gets checked before anything already on the path. When the kernel `execve`s the application's binary, it runs the loader, which reads the environment-inherited `LD_LIBRARY_PATH` and walks the search list with the bundled directory at the front. The bundled libraries load before the host's, deterministically, without modifying any system file or requiring any special privileges.

FlatCapsule's consumer uses the same primitive. It binds the captured-libraries directory inside the sandbox and prepends the bind destination to `LD_LIBRARY_PATH`. The application's loader then searches there first.

## What the program loader won't help with

Some cases sit outside the loader's normal search-path mechanism, and they show up in the portability story.

The loader **itself** never loads through any of the search paths. The kernel reads `PT_INTERP` from the executable header *before* any user-mode code runs and opens the file at that path. It then runs that file. Nothing can redirect the loader's path through `LD_LIBRARY_PATH`. A sandbox launcher instead bind-mounts a different file at the path `PT_INTERP` points to. That bind must exist before the launcher calls `execve` on the application. This override preserves the matched-pair invariant the libc-binding approach relies on.

`dlopen` calls with **absolute paths** also bypass the search path. The Vulkan loader reads JSON manifests at runtime that specify graphics drivers as absolute paths (`/usr/lib/x86_64-linux-gnu/libvulkan_intel.so`). When the loader calls `dlopen` with that path, the loader opens the file directly without consulting `LD_LIBRARY_PATH`. The FlatCapsule resolver works around this by rewriting the JSON manifests to use bare basenames, which returns control to the search-path mechanism the bundled-library directory intercepts.

## Linux man-page references

Detailed authoritative documentation lives at:

- `ld.so(8)`: the program loader man page. It covers the full search order and the environment variables. It also documents the cache mechanism.
- `ld-linux.so(8)`: the GNU program loader.
- `ldconfig(8)`: the cache-management tool.
- `dlopen(3)`: the runtime library-loading function the application code can call.

<!-- vale off -->
--8<-- "_glossary.md"
<!-- vale on -->
