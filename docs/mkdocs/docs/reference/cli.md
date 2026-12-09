---
tags:
  - cli
---

# CLI Reference

The tree below summarises every accepted flag at a glance; the sections that follow document each command, its options, the architecture-tuple naming convention, and the artefacts each run writes.

```
flatcapsule <COMMAND>
├── generate [OPTIONS] <ROOTFS> <OUT>
│   ├── --host <PATH>             Host filesystem root (default: /)
│   ├── --host-prefix <PATH>      Sandbox-side bind path for the host filesystem (default: /run/host)
│   ├── --arch <TUPLE>            Restrict to one or more multiarch tuples (repeatable)
│   ├── --kind <KIND>            Stacks to capture: gpu | audio | all (repeatable; default: all)
│   ├── <ROOTFS>                  Application's bundled rootfs (read-only input)
│   └── <OUT>                     Output directory for symlinks + manifest
└── analyze
    ├── gpu [OPTIONS]
    │   ├── --host <PATH>         Host filesystem root (default: /)
    │   ├── --arch <TUPLE>        Restrict per-arch availability (repeatable; default: all known)
    │   └── --format <FMT>        Output encoding: plain (default) | json
    └── audio [OPTIONS]
        ├── --host <PATH>         Host filesystem root (default: /)
        ├── --arch <TUPLE>        Restrict per-arch availability (repeatable; default: all known)
        └── --format <FMT>        Output encoding: plain (default) | json
```

## Commands

| Command | Description |
|---------|-------------|
| generate | Walk the host's GPU and audio closures, run per-library version comparison against the rootfs, and emit per-arch symlink directories, rewritten Vulkan ICD manifests, the arranged audio stack, and `manifest.json` under `<OUT>` |
| analyze gpu | Report each `/dev/dri/card<N>` device's vendor, kernel driver, and per-arch userspace driver availability |
| analyze audio | Report the live sound server and, per arch, which audio client libraries the host carries |

`--help` and `--version` work at the top level, on each subcommand group, and on each leaf subcommand.

---

## Generation

Run the resolver pipeline against one rootfs and one host filesystem. By default (`--kind all`) FlatCapsule captures both the GPU and the audio stacks.

### Arguments

| Argument | Required | Description |
|----------|----------|-------------|
| `<ROOTFS>` | yes | Path to the application's bundled rootfs. The tool reads it for per-library version comparison and architecture detection, and leaves it untouched. |
| `<OUT>` | yes | Output directory. Created if absent. Receives `lib/<tuple>/`, `etc/vulkan/icd.d/` (GPU), the audio artefacts (`etc/alsa/conf.d/`, `share/alsa/`, `share/pipewire/`, `lib/firmware/intel/sof-tplg/`), and `manifest.json`. |

### Options

| Option | Required | Description |
|--------|----------|-------------|
| `--host <PATH>` | no (default `/`) | Host filesystem root |
| `--host-prefix <PATH>` | no (default `/run/host`) | Sandbox-side path the consumer will bind the host filesystem at. |
| `--arch <TUPLE>` | no (auto) | Restrict to one or more multiarch tuples. Repeat the flag: `--arch x86_64-linux-gnu --arch i386-linux-gnu`. Omitted: FlatCapsule auto-detects the rootfs's executable architectures by checking which ld-linux files exist. |
| `--kind <KIND>` | no (default `all`) | Which stacks to capture: `gpu`, `audio`, or `all`. |

### Output Artefacts

`<OUT>/` after a successful run with the default `--kind all` (a GPU run or an audio run omits the corresponding entries):

```
<OUT>/
├── lib/<tuple>/                          Per-arch captured-libs symlink directory.
│   ├── <soname> → <--host-prefix>/...    One symlink per host-winning library.
│   ├── alsa-lib/                         Relocated ALSA bridge plugins (audio).
│   └── spa-0.2/support/                  Relocated PipeWire SPA support plugins (audio).
├── etc/vulkan/icd.d/                     Rewritten Vulkan ICD manifests
│   └── <name>.json                       (basename library_path; one per captured ICD).
├── etc/alsa/conf.d/                      ALSA default-device redirect (audio; server-dependent)
│   └── <NN>-<server>.conf                99-pipewire-default.conf or 50-pulseaudio.conf.
├── share/alsa/                           Mirrored host ALSA data tree (audio; symlink forest).
├── share/pipewire/                       Mirrored host PipeWire config tree (audio; symlink forest).
├── lib/firmware/intel/sof-tplg/          Mirrored SOF DSP topology (audio; only on SOF hardware).
└── manifest.json                         Bind metadata for the consumer.
```

`manifest.json` shape:

`manifest.json` shape after a `--kind all` run on a PipeWire host (a GPU run omits the audio fields entirely, while the per-architecture audio plugin aliases always appear):

```json
{
  "archs": [
    {
      "tuple": "x86_64-linux-gnu",
      "path_dir_lib": "lib/x86_64-linux-gnu",
      "path_file_ld_linux_override": "/usr/lib/x86_64-linux-gnu/ld-linux-x86-64.so.2",
      "path_file_pt_interp": "/lib64/ld-linux-x86-64.so.2",
      "paths_file_pt_interp_aliases": [
        "/lib/x86_64-linux-gnu/ld-linux-x86-64.so.2",
        "/usr/lib/x86_64-linux-gnu/ld-linux-x86-64.so.2",
        "/usr/lib64/ld-linux-x86-64.so.2"
      ],
      "path_file_pt_interp_canonical": "/usr/lib/x86_64-linux-gnu/ld-linux-x86-64.so.2",
      "paths_dir_spa_plugin_aliases": [
        "/usr/lib/x86_64-linux-gnu/spa-0.2",
        "/usr/lib/spa-0.2",
        "/usr/lib64/spa-0.2"
      ],
      "paths_dir_alsa_plugin_aliases": [
        "/usr/lib/x86_64-linux-gnu/alsa-lib",
        "/usr/lib/alsa-lib",
        "/usr/lib64/alsa-lib"
      ]
    }
  ],
  "path_dir_vulkan_icd": "etc/vulkan/icd.d",
  "path_file_alsa_config": "etc/alsa/conf.d/99-pipewire-default.conf",
  "path_dir_alsa_plugin": "alsa-lib",
  "path_dir_spa_plugin": "spa-0.2",
  "path_dir_alsa_data": "share/alsa",
  "path_dir_pipewire_data": "share/pipewire",
  "path_dir_alsa_topology": "lib/firmware/intel/sof-tplg",
  "audio_server": "pipewire"
}
```

| Field | Meaning |
|-------|---------|
| `archs[].tuple` | Multiarch tuple. Matches the directory name in `lib/<tuple>/`. |
| `archs[].path_dir_lib` | Relative path of the captured-libs directory. |
| `archs[].path_file_ld_linux_override` | Host's outer-namespace ld-linux path (no host-prefix applied), populated when the capture includes libc. `null` when the rootfs's own ld-linux works. |
| `archs[].path_file_pt_interp` | Kernel-canonical PT_INTERP path the consumer binds the override over. |
| `archs[].paths_file_pt_interp_aliases` | Distro-alternate ld-linux paths the consumer may also need to override. |
| `archs[].path_file_pt_interp_canonical` | The PT_INTERP destination after the tool follows every rootfs symlink to a real file, the sole valid bind-mount target. Populated alongside the override (when the capture includes libc), `null` otherwise. |
| `archs[].paths_dir_spa_plugin_aliases` | Sandbox-side directories to bind the captured SPA plugin tree at. |
| `archs[].paths_dir_alsa_plugin_aliases` | Sandbox-side directories to bind the captured ALSA bridge plugin tree at. |
| `path_dir_vulkan_icd` | Relative path of the rewritten ICD directory (`etc/vulkan/icd.d`). |
| `path_file_alsa_config` | Relative path of the ALSA default-device redirect. |
| `path_dir_alsa_plugin` | Subdirectory of each `lib/<tuple>/` that holds the relocated ALSA bridge plugins (`alsa-lib`). |
| `path_dir_spa_plugin` | Subdirectory of each `lib/<tuple>/` that holds the relocated SPA support plugins (`spa-0.2`). |
| `path_dir_alsa_data` | Relative path of the mirrored host ALSA data tree. |
| `path_dir_pipewire_data` | Relative path of the mirrored host PipeWire config tree. |
| `path_dir_alsa_topology` | Relative path of the mirrored SOF firmware topology. |
| `audio_server` | The detected sound server (`pipewire`, `pulseaudio`, or `alsa-only`). |

### Diagnostic Output (stderr)

`generate` writes a structured summary to stderr, in pipeline order. Nothing goes to stdout.

```
flatcapsule: kinds: gpu+audio
flatcapsule: arches: x86_64-linux-gnu
flatcapsule: x86_64-linux-gnu: 58 captured, ld-linux override = /usr/lib/x86_64-linux-gnu/ld-linux-x86-64.so.2
flatcapsule: audio: detected server = Pipewire
flatcapsule: wrote manifest to ./capture/manifest.json
```

The blocks, in order:

| Block | Meaning |
|-------|---------|
| `kinds: …` | The stacks this run captures, joined with `+` (`gpu`, `audio`, or `gpu+audio`). |
| `arches: …` | Comma-separated list of architectures the resolver will walk. |
| `<tuple>: <N> captured, ld-linux override = …` | One line per architecture. `<N>` counts the captured libraries. The override path reads `(not needed)` when libc came from the rootfs. |
| `audio: detected server = …` | The sound server detected for the audio arrangement (`Pipewire`, `Pulseaudio`, or `AlsaOnly`), printed when the capture includes audio. |
| `wrote manifest to <PATH>` | Final `manifest.json` location. |

### Exit Codes

| Code | Meaning |
|------|---------|
| `0` | Success. The output directory contains a valid manifest. |
| `1` | Any failure. The tool prints the error message to stderr, and the output directory may contain partial state. |

---

## GPU Analysis

Report the host's GPU hardware. For each `/dev/dri/card<N>` device, identify the kernel driver bound to it, the userspace driver family that talks to that kernel driver, and which expected userspace sonames the host carries. It reads the host and changes nothing. It emits structured data on stdout and nothing on stderr. Defaults to inspecting the host (`--host /`) against every architecture FlatCapsule knows about.

### Options

| Option | Required | Description |
|--------|----------|-------------|
| `--host <PATH>` | no (default `/`) | Host filesystem root. Almost always `/`. |
| `--arch <TUPLE>` | no (default: all known) | Restrict the per-arch availability check. Repeat the flag. The default covers every architecture in FlatCapsule's table, so multilib hosts get coverage without the user having to ask. |
| `--format <FMT>` | no (default `plain`) | Output encoding: `plain` (dotted `KEY=VALUE`) or `json` (pretty-printed array). Plain and JSON encode the same data. |

### Output

Per-card record fields, in lex order:

| Field | Meaning |
|-------|---------|
| `archs[].missing[]` | Sonames the userspace family expects that don't resolve under this arch's library directories on the host. |
| `archs[].present[]` | Sonames the userspace family expects that resolve under this arch's library directories on the host. |
| `archs[].tuple` | Multiarch tuple this availability entry covers. |
| `device_id` | Hex PCI device ID (`0x9a49`). |
| `driver_version` | Userspace driver version when extractable. Populated for NVIDIA proprietary cards (read from `libnvidia-ml.so.1`'s symlink target), omitted for everything else. |
| `kernel_driver` | Kernel module bound to the card (`i915`, `nvidia`, `amdgpu`, `nouveau`, …). |
| `path` | Device node path (`/dev/dri/card0`). |
| `userspace` | Userspace driver family FlatCapsule expects to drive this card (`Mesa intel`, `NVIDIA proprietary`, `unknown`, …). |
| `vendor_id` | Hex PCI vendor ID (`0x8086`). |
| `vendor_name` | Human-readable vendor name (`Intel`, `NVIDIA`, `AMD`, …). |

Per-arch entries appear when at least one expected soname resolves on the host. The tool drops architectures where the userspace driver goes missing entirely. An empty `archs` array means either the card's `kernel_driver` has no userspace mapping (`userspace` reads `unknown`) or the userspace driver has no library coverage on any architecture FlatCapsule checked.

### Examples

Plain (default), Mesa-on-Intel host with x86_64 + i386 multilib:

```
$ flatcapsule analyze gpu
analyze.gpu.0.archs.0.present.0=libvulkan_intel.so
analyze.gpu.0.archs.0.present.1=libGLX_mesa.so.0
analyze.gpu.0.archs.0.present.2=libEGL_mesa.so.0
analyze.gpu.0.archs.0.tuple=x86_64-linux-gnu
analyze.gpu.0.archs.1.present.0=libvulkan_intel.so
analyze.gpu.0.archs.1.present.1=libGLX_mesa.so.0
analyze.gpu.0.archs.1.present.2=libEGL_mesa.so.0
analyze.gpu.0.archs.1.tuple=i386-linux-gnu
analyze.gpu.0.device_id=0x9a49
analyze.gpu.0.kernel_driver=i915
analyze.gpu.0.path=/dev/dri/card0
analyze.gpu.0.userspace=Mesa intel
analyze.gpu.0.vendor_id=0x8086
analyze.gpu.0.vendor_name=Intel
```

JSON form, same data:

```
$ flatcapsule analyze gpu --format=json
[
  {
    "archs": [
      {
        "missing": [],
        "present": ["libvulkan_intel.so", "libGLX_mesa.so.0", "libEGL_mesa.so.0"],
        "tuple": "x86_64-linux-gnu"
      },
      {
        "missing": [],
        "present": ["libvulkan_intel.so", "libGLX_mesa.so.0", "libEGL_mesa.so.0"],
        "tuple": "i386-linux-gnu"
      }
    ],
    "device_id": "0x9a49",
    "kernel_driver": "i915",
    "path": "/dev/dri/card0",
    "userspace": "Mesa intel",
    "vendor_id": "0x8086",
    "vendor_name": "Intel"
  }
]
```

Filter to a single architecture:

```
$ flatcapsule analyze gpu --arch=x86_64-linux-gnu
analyze.gpu.0.archs.0.present.0=libvulkan_intel.so
analyze.gpu.0.archs.0.present.1=libGLX_mesa.so.0
analyze.gpu.0.archs.0.present.2=libEGL_mesa.so.0
analyze.gpu.0.archs.0.tuple=x86_64-linux-gnu
analyze.gpu.0.device_id=0x9a49
analyze.gpu.0.kernel_driver=i915
analyze.gpu.0.path=/dev/dri/card0
analyze.gpu.0.userspace=Mesa intel
analyze.gpu.0.vendor_id=0x8086
analyze.gpu.0.vendor_name=Intel
```

NVIDIA host (note the `driver_version` line):

```
$ flatcapsule analyze gpu --arch=x86_64-linux-gnu
analyze.gpu.0.archs.0.present.0=libGLX_nvidia.so.0
analyze.gpu.0.archs.0.present.1=libcuda.so.1
analyze.gpu.0.archs.0.present.2=libnvidia-ml.so.1
analyze.gpu.0.archs.0.tuple=x86_64-linux-gnu
analyze.gpu.0.device_id=0x2484
analyze.gpu.0.driver_version=535.183.01
analyze.gpu.0.kernel_driver=nvidia
analyze.gpu.0.path=/dev/dri/card0
analyze.gpu.0.userspace=NVIDIA proprietary
analyze.gpu.0.vendor_id=0x10de
analyze.gpu.0.vendor_name=NVIDIA
```

### Empty results

A host with no `/dev/dri/card<N>` devices produces zero bytes on stdout under `--format=plain` and `[]\n` under `--format=json`. The exit code reads `0` either way, because the absence of devices needs no error.

### Exit Codes

| Code | Meaning |
|------|---------|
| `0` | Success. Empty output on a host with no `/dev/dri` devices still counts as success. |
| `1` | Any failure (e.g. `--arch` value not recognised, I/O error reading `/sys/class/drm`). |

---

## Audio Analysis

Report the host's audio readiness. This covers the sound server the live session runs. Per requested architecture, it shows which entries from the audio parts list that a finished capsule depends on (client libraries, bridge plugins, SPA support plugins, and their transitive helpers) the host carries and which it lacks.

### Options

| Option | Required | Description |
|--------|----------|-------------|
| `--host <PATH>` | no (default `/`) | Host filesystem root to search for the audio libraries. Almost always `/`. Does not affect sound-server detection. |
| `--arch <TUPLE>` | no (default: all known) | Restrict the per-arch availability check. Repeat the flag. The default covers every architecture in FlatCapsule's table. |
| `--format <FMT>` | no (default `plain`) | Output encoding: `plain` (dotted `KEY=VALUE`) or `json` (pretty-printed object). Plain and JSON encode the same data. |

### Output

| Field | Meaning |
|-------|---------|
| `archs[].sonames_missing[]` | Parts-list entries the host can't offer for this architecture, named by the stable prefix the tool searched under. |
| `archs[].sonames_present[]` | Parts-list entries the host carries for this architecture, named by the concrete versioned filename found. |
| `archs[].tuple` | Multiarch tuple this availability entry covers. |
| `audio_server` | The detected live sound server: `pipewire`, `pulseaudio`, or `alsa-only`. This field always appears, because detection settles on one. |

### Examples

Plain (default), PipeWire host (the `sonames_present` list holds the full parts list found, elided here for brevity. With everything present, the empty `sonames_missing` list emits no lines):

```
$ flatcapsule analyze audio --arch=x86_64-linux-gnu
analyze.audio.archs.0.sonames_present.0=libpulse.so.0
analyze.audio.archs.0.sonames_present.1=libpulse-simple.so.0
analyze.audio.archs.0.sonames_present.2=libpulse-mainloop-glib.so.0
analyze.audio.archs.0.sonames_present.3=libasound.so.2
analyze.audio.archs.0.sonames_present.4=libpipewire-0.3.so.0.2400.0
analyze.audio.archs.0.tuple=x86_64-linux-gnu
analyze.audio.audio_server=pipewire
```

JSON form (one object holding the server plus the per-arch rows):

```
$ flatcapsule analyze audio --arch=x86_64-linux-gnu --format=json
{
  "archs": [
    {
      "sonames_missing": [],
      "sonames_present": [
        "libpulse.so.0",
        "libasound.so.2",
        "libpipewire-0.3.so.0.2400.0"
      ],
      "tuple": "x86_64-linux-gnu"
    }
  ],
  "audio_server": "pipewire"
}
```

A host with no sound server reports `audio_server=alsa-only`. A host running PulseAudio without PipeWire reports `audio_server=pulseaudio`.

### Exit Codes

| Code | Meaning |
|------|---------|
| `0` | Success. |
| `1` | Any failure (e.g. `--arch` value not recognised). |

---

## Architecture Format

FlatCapsule uses Debian-style multiarch tuples, not kernel architecture names. The tuple becomes the per-arch lib subdirectory name in `<OUT>/lib/<tuple>/` and matches the convention consumers expect when constructing `LD_LIBRARY_PATH` entries.

| Architecture | `--arch` value |
|-------------|---------------|
| 64-bit x86 | `x86_64-linux-gnu` |
| 32-bit x86 | `i386-linux-gnu` |
| 64-bit ARM | `aarch64-linux-gnu` |
| 32-bit ARM (hard float) | `arm-linux-gnueabihf` |

<!-- vale off -->
--8<-- "_glossary.md"
<!-- vale on -->
