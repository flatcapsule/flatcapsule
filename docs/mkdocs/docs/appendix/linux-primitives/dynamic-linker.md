---
tags:
  - appendix
  - linux-primitives
---

# The dynamic linker

When the Linux kernel runs a dynamically-linked program — almost every program on a typical Linux system — it does not run the program directly. Inside every Linux **executable** is a small field called `PT_INTERP` containing the absolute path of a helper program: the **dynamic linker**. On x86_64 Linux that path is conventionally `/lib64/ld-linux-x86-64.so.2`. The kernel reads the field, runs the dynamic linker, and the dynamic linker takes over from there.

The dynamic linker's job is to make the program's shared-library references resolvable. Inside an executable file is a list of the libraries the program needs at runtime — its `DT_NEEDED` declarations — and the dynamic linker's first task is to read that list and load each library from somewhere on the user's filesystem. Each loaded library has its own `DT_NEEDED` list, which the dynamic linker also processes, recursively, until the full transitive dependency closure is satisfied. Only then does the dynamic linker transfer control to the program's `_start` entry point, which eventually calls `main()`.

## How the dynamic linker finds libraries

The dynamic linker's `DT_NEEDED` entries are *names*, not paths: `libssl.so.3`, `libGL.so.1`, `libsqlite3.so.0`. The dynamic linker has to translate each name into an actual file on the filesystem. It does this by searching a list of directories in priority order, and the priority order is what makes bundle-format portability possible.

The search order, in approximately the order a current dynamic linker uses, is:

1. **`DT_RPATH`** — directories embedded inside the executable itself at compile time. Deprecated in favour of `DT_RUNPATH` but still honored when present. Used historically for build-output binaries to find their build-tree libraries; now mostly used by patchelf-style tools that bake a path into a bundled binary.

2. **`LD_LIBRARY_PATH`** — an environment variable the dynamic linker reads at startup. Anything listed in it is searched before the system-default directories. This is the variable AppImage manipulates to make bundled libraries findable, and the variable consumers that use captured-libraries directories prepend their captured paths to.

3. **`DT_RUNPATH`** — like `DT_RPATH` but checked after `LD_LIBRARY_PATH`. Used by some build systems to record paths relative to the binary's location (`$ORIGIN`-relative).

4. **`/etc/ld.so.cache`** — a precomputed cache of every shared library the system administrator has registered through `ldconfig`. Built once per system change, fast to query at load time.

5. **Standard system directories** — `/lib`, `/usr/lib`, `/lib64`, `/usr/lib64`, the multiarch directories (`/usr/lib/x86_64-linux-gnu/` on Debian-derived systems).

The first directory in the search order that contains a file matching the requested soname wins. The dynamic linker stops looking and loads that file.

## How `LD_LIBRARY_PATH` enables portable bundles

`LD_LIBRARY_PATH` is the search-path entry the running process can *set itself* (or have set by a parent process). Everything else in the order is fixed at compile time or system-administration time; only `LD_LIBRARY_PATH` can be changed by the application's launch script.

A bundle's launch script can therefore prepend its own library directory to `LD_LIBRARY_PATH` and rely on the dynamic linker to search the bundled directory first. AppImage's `AppRun` script is exactly this:

```sh
HERE="$(dirname "$(readlink -f "$0")")"
export LD_LIBRARY_PATH="$HERE/usr/lib:$LD_LIBRARY_PATH"
exec "$HERE/usr/bin/myapp" "$@"
```

`HERE` is the AppImage's mount-point. `LD_LIBRARY_PATH` is set so that `$HERE/usr/lib` (the bundled libraries) is checked before anything that was already on the path. When the application's binary is `execve`'d, the kernel runs the dynamic linker, which reads the environment-inherited `LD_LIBRARY_PATH`, and walks the search list with the bundled directory at the front. The bundled libraries load before the host's, deterministically, without modifying any system file or requiring any special privileges.

FlatCapsule's consumer uses the same primitive: after binding the captured-libraries directory inside the sandbox, the consumer prepends the bind destination to `LD_LIBRARY_PATH`, and the application's dynamic linker searches there first.

## What the dynamic linker won't help with

Two cases sit outside the dynamic linker's normal search-path mechanism, and they show up in the portability story.

The dynamic linker **itself** is not loaded through any of the search paths. The kernel reads `PT_INTERP` from the executable header *before* any user-mode code runs, opens the file at that exact path, and runs it. There is no way to redirect the dynamic linker's path through `LD_LIBRARY_PATH`. To override it, a sandbox launcher has to bind-mount a different file at the path `PT_INTERP` points to, before `execve`'ing the application. This is the matched-pair-invariant override the libc-binding approach relies on.

`dlopen` calls with **absolute paths** also bypass the search path. The Vulkan loader reads JSON manifests at runtime that specify graphics drivers as absolute paths (`/usr/lib/x86_64-linux-gnu/libvulkan_intel.so`); when the loader calls `dlopen` with that path, the dynamic linker opens the named file directly without consulting `LD_LIBRARY_PATH`. The FlatCapsule resolver works around this by rewriting the JSON manifests to use bare basenames, falling back into the search-path mechanism the bundled-library directory does intercept.

## Linux man-page references

Detailed authoritative documentation lives at:

- `ld.so(8)` — the dynamic linker man page; covers the full search order, the environment variables, and the cache mechanism.
- `ld-linux.so(8)` — the GNU dynamic linker specifically.
- `ldconfig(8)` — the cache-management tool.
- `dlopen(3)` — the runtime library-loading function the application code can call.

--8<-- "_glossary.md"
