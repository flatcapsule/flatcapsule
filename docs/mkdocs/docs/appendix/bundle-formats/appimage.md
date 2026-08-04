---
tags:
  - appendix
  - bundle-formats
---

# AppImage

An **AppImage** is a single ELF executable file. The user downloads one file, marks it executable, double-clicks it, and the application runs. There is no installer, no daemon, no system package, and no per-user state outside the file itself. The format chooses extreme simplicity at the user-visible layer: one file, nothing else.

## What's inside the file

An AppImage is structurally a small ELF program — a runtime stub of about 1 MB — with a **SquashFS** filesystem image appended directly after the runtime's last byte. The runtime is a compiled C program; the SquashFS image is the application's own filesystem, containing the application binary, every shared library it needs, configuration files, icons, fonts, locale data — everything the running application will reach for. The two pieces are concatenated into a single file that the kernel sees as a normal Linux executable.

Magic bytes near the start of the file (offset 8: `..AI\x02`) identify the file as an AppImage and declare its version (Type 2 is the current SquashFS-based format; Type 1 used ISO 9660 and is deprecated).

## What happens when the user runs it

The kernel `execve`s the AppImage like any other Linux executable, which runs the embedded runtime program. The runtime does a fixed sequence:

1. Read its own filename to find the AppImage on disk.
2. Compute where the SquashFS portion starts (the offset is declared in the runtime's header).
3. Mount the SquashFS portion read-only at a temporary directory, typically `/tmp/.mount_XXXXXX`, using **squashfuse** — a FUSE-based mount that does not require root privileges and that unmounts automatically when the application exits.
4. Look for a file named `AppRun` at the root of the mounted directory.
5. Execute `AppRun` with the same arguments the user passed.

`AppRun` is the application's entry-point script (or executable). It is responsible for whatever final environment preparation the application needs before its real binary runs.

## How dependencies are resolved

The mounted SquashFS contains the application's bundled libraries under a directory like `usr/lib/`. The application's binary, when loaded, has `DT_NEEDED` entries for the libraries it needs at runtime. The dynamic linker finds those libraries by searching a list of directories in priority order, and AppImage relies on manipulating that list.

The standard pattern in `AppRun`:

```bash
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
export LD_LIBRARY_PATH="$HERE/usr/lib:$LD_LIBRARY_PATH"
exec "$HERE/usr/bin/myapp" "$@"
```

This prepends the bundled `usr/lib/` directory to **`LD_LIBRARY_PATH`**, an environment variable the dynamic linker reads. Anything listed in it is searched before the system-default directories. The bundled SQLite gets found before the host's; the bundled OpenSSL gets found before the host's; the dependencies load from the AppImage's own filesystem.

A subtlety distinguishes AppImage from Flatpak and Snap: AppImage does not sandbox the application. The host's `/usr/lib` and `/lib` remain visible inside the search path, after the bundled directory. If the application's transitive dependency closure references a library the bundle didn't include, the dynamic linker falls through to the host's copy. This makes AppImages small (you can rely on the host for common libraries) and makes their behaviour partly host-dependent (a bundled application's runtime depends on what the user's distribution shipped for any library not in the AppImage).

## What AppImage does about GPU drivers

The AppImage format itself has no built-in story for host GPU drivers. Each bundler chooses an approach, and the choices are the same set that any unsandboxed Linux bundle has:

- **Don't bundle Mesa, rely on the host's Mesa to be visible through the search-path fallback**. Works when the host's Mesa is at least as new as the application's other libraries expect; fails on the version-skew cliff when it isn't.
- **Bundle Mesa**. The bundled Mesa speaks the kernel-userspace interface revision the build host's kernel exposed; works on similar-kernel hosts, fails on most others.
- **Use a build-time tool like `linuxdeploy`'s GPU plugin** to copy the build host's graphics libraries into the bundle. Inherits the same kernel-userspace mismatch as bundling Mesa manually.
- **Run a host-driver-importing tool at AppImage launch time**, invoked from `AppRun`. Wiring something like FlatCapsule into the AppRun script and binding the captured-libraries directory via a sandbox tool is possible, but the AppImage standard tooling does not include this; the bundler builds it themselves.

In practice, most consumer-facing AppImages either skip the GPU question and accept that graphics will work on hosts similar to the build environment, or bundle Mesa and accept that NVIDIA hosts won't get accelerated graphics from the bundled stack.

## Linux primitives the format relies on

- **FUSE**, specifically squashfuse, for the unprivileged filesystem mount.
- **SquashFS** for the compressed filesystem image format.
- **`LD_LIBRARY_PATH`** for the dynamic linker search-path manipulation.
- **`/tmp` and `/proc/self/exe`** for finding the running file and creating the mountpoint.

The format's design choices are visible in this list: unprivileged operation (FUSE, no root needed; squashfuse over kernel-mode SquashFS), no daemon (no snapd or flatpak-system-helper equivalent), no permission model (the application has full host access, like any normal Linux process the user ran).

--8<-- "_glossary.md"
