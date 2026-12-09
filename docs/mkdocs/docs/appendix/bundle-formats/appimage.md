---
tags:
  - appendix
  - bundle-formats
---

# AppImage

An **AppImage** provides a single ELF executable file. The user downloads one file, marks it executable, double-clicks it, and the application runs. The user needs no installer, daemon, or system package, and the file itself holds all per-user state. The format chooses simplicity at the user-visible layer: one file, nothing else.

## Inside the file

Structurally an AppImage combines a small ELF program (a runtime stub of about 1 MB) with a **SquashFS** filesystem image appended directly after the runtime's last byte. The runtime holds a compiled C program. The SquashFS image holds the application's own filesystem and contains the application binary, every shared library it needs, configuration files, icons, fonts, locale data, and everything else the running application will reach for. The kernel sees the combined file as a normal Linux executable.

Magic bytes near the start of the file (offset 8: `..AI\x02`) identify the file as an AppImage and declare its version. Type 2 provides the current SquashFS-based format. Type 1 used ISO 9660 and carries deprecated status.

## What happens when the user runs it

The kernel `execve`s the AppImage like any other Linux executable, which runs the embedded runtime program. The runtime does a fixed sequence:

1. Read its own filename to find the AppImage on disk.
2. Compute where the SquashFS image starts (the runtime's header declares the offset).
3. Mount the SquashFS image at a temporary directory, typically `/tmp/.mount_XXXXXX`, with no write access, using **squashfuse**, a FUSE-based mount that requires no root privileges and that unmounts automatically when the application exits.
4. Look for a file named `AppRun` at the root of the mounted directory.
5. Execute `AppRun` with the same arguments the user passed.

`AppRun` provides the application's entry-point script (or executable). It handles whatever final environment preparation the application needs before its real binary runs.

## Dependency resolution

The mounted SquashFS contains the application's bundled libraries under a directory like `usr/lib/`. The application's binary, when loaded, has `DT_NEEDED` entries for the libraries it needs at runtime. The runtime linker finds those libraries by searching a list of directories in priority order, and AppImage relies on manipulating that list.

The standard pattern in `AppRun`:

```bash
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
export LD_LIBRARY_PATH="$HERE/usr/lib:$LD_LIBRARY_PATH"
exec "$HERE/usr/bin/myapp" "$@"
```

This prepends the bundled `usr/lib/` directory to **`LD_LIBRARY_PATH`**, an environment variable the runtime linker reads. The linker searches anything listed there before the system-default directories. The bundled SQLite gets found before the host's. The bundled OpenSSL gets found before the host's. The dependencies load from the AppImage's own filesystem.

One detail distinguishes AppImage from Flatpak and Snap. AppImage does not sandbox the application. The host's `/usr/lib` and `/lib` remain visible inside the search path, after the bundled directory. If the application's transitive dependency closure references a library the bundle didn't include, the runtime linker resorts to the host's copy. This makes AppImages small (you can rely on the host for common libraries) and makes their behaviour partly host-dependent (a bundled application's runtime depends on what the user's distribution provides for any library not in the AppImage).

## What AppImage does about GPU drivers

The AppImage format itself offers no built-in approach for host GPU drivers. Each bundler chooses a method, and the choices match the options any unsandboxed Linux bundle has:

- **Skip Mesa and rely on the search-path fallback to the host's Mesa.** Works when the host's Mesa proves at least as new as the application's other libraries expect. Fails at the version-skew boundary when it doesn't.
- **Bundle Mesa**. The bundled Mesa speaks the kernel-userspace interface revision the build host's kernel exposed. It works on similar-kernel hosts and fails on most others.
- **Use a build-time tool like `linuxdeploy`'s GPU plugin** to copy the build host's graphics libraries into the bundle. Inherits the same kernel-userspace mismatch as bundling Mesa manually.
- **Run a host-driver-importing tool at AppImage launch time**, invoked from `AppRun`. A bundler can wire something like FlatCapsule into the AppRun script and bind the captured-libraries directory via a sandbox tool, but the AppImage standard tooling does not include this. The bundler builds it themselves.

In practice, most consumer-facing AppImages either skip the GPU question and accept that graphics will work on hosts like the build environment, or bundle Mesa and accept that NVIDIA hosts won't get accelerated graphics from the bundled stack.

## Linux primitives the format relies on

- **FUSE**, through squashfuse, for the unprivileged filesystem mount.
- **SquashFS** for the compressed filesystem image format.
- **`LD_LIBRARY_PATH`** for the runtime linker search-path manipulation.
- **`/tmp` and `/proc/self/exe`** for finding the running file and creating the mountpoint.

This list shows the format's design choices. It runs unprivileged (FUSE, with no root privileges, and squashfuse in place of kernel-mode SquashFS). It needs no daemon, since nothing plays the snapd or flatpak-system-helper role. It applies no permission model, because the application has full host access, like any normal Linux process the user ran.

<!-- vale off -->
--8<-- "_glossary.md"
<!-- vale on -->
