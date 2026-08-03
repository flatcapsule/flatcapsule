---
tags:
  - tutorial
  - rootfs
  - audio
  - pipewire
  - pulseaudio
  - bubblewrap
---

# Run Firefox with the Audio Capsule

In this tutorial we will build a Debian rootfs that ships Firefox but none of the audio client libraries, watch a video play silently inside it, run FlatCapsule to capture the host's audio stack against the rootfs's view, and then watch the same Firefox play sound through the host's sound server. By the end you will have seen FlatCapsule do its core job for audio — making a sandboxed rootfs that ships no sound libraries of its own talk to the host's PipeWire or PulseAudio server.

## Before we start

Work in a fresh directory. You will need three pieces of tooling on the host, plus a running sound server on the host (if audio plays on your machine, you have what you need — this host's PipeWire or PulseAudio exposes a PulseAudio socket at `$XDG_RUNTIME_DIR/pulse/native`, which is what we connect to).

### Get FlatRoot

Download the latest FlatRoot release for your host architecture and mark it executable:

```bash
wget -O ./flatroot {{ FLATROOT_RELEASE_URL }}/flatroot-linux-$(uname -m)
chmod +x ./flatroot
```

### Get FlatCapsule

Download the latest FlatCapsule release the same way:

```bash
wget -O ./flatcapsule {{ FLATCAPSULE_RELEASE_URL }}/flatcapsule-linux-$(uname -m)
chmod +x ./flatcapsule
```

### Install bubblewrap and jq

bubblewrap (`bwrap`) is the sandbox; `jq` reads the path FlatCapsule records in the manifest. Both are in every modern Linux distribution's package archive:

```bash
sudo apt install bubblewrap jq     # Debian / Ubuntu
sudo dnf install bubblewrap jq     # Fedora / RHEL
sudo pacman -S bubblewrap jq       # Arch
```

## Build the rootfs

Install a minimal Debian Bookworm rootfs with Firefox:

```bash
./flatroot --from debian:bookworm install -o ./rootfs firefox-esr
```

FlatRoot resolves dependencies, downloads the packages in parallel, and extracts them into `./rootfs`. The result is Firefox, the GTK and X11 client libraries, glibc, and the rest of the minimal Debian base — but no `libpulse`, no `libpipewire`, and no ALSA-to-server bridge. Firefox dlopens its sound backend at runtime, so nothing in the dependency closure pulls those libraries in: the rootfs has no way to reach a sound server.

## Try Firefox without FlatCapsule

Sandbox into the rootfs with bubblewrap and run Firefox. We give it the X11 display, name resolution, and a writable home, but nothing for audio:

```bash
bwrap \
  --bind ./rootfs / \
  --proc /proc \
  --dev /dev \
  --ro-bind /sys /sys \
  --tmpfs /tmp \
  --ro-bind /tmp/.X11-unix /tmp/.X11-unix \
  --ro-bind /etc/resolv.conf /etc/resolv.conf \
  --setenv DISPLAY "${DISPLAY}" \
  --setenv HOME /tmp \
  -- /usr/bin/firefox-esr
```

Firefox opens. Navigate to a video with WebM/Opus audio — for example any clip on `youtube.com` — and press play. The picture moves but there is no sound. In the terminal you will see Firefox report `OpenCubeb() failed to init cubeb`: with no client library and no server socket, its audio backend cannot initialize.

This is the no-audio state. The next step fixes it. Close Firefox before continuing.

## Capture the host's audio stack

Run FlatCapsule against the rootfs and the host:

```bash
./flatcapsule generate \
  ./rootfs \
  ./capture \
  --host / \
  --host-prefix /run/host \
  --kind audio
```

`--kind audio` restricts the capture to the audio stack. `--host-prefix /run/host` tells FlatCapsule the sandbox-side path where the consumer will bind the host filesystem; captured-libs symlink targets are emitted with that prefix. Pick whatever path your consumer will use — the only constraint is that the same prefix appears on both sides (the `--ro-bind` destination below and the `--host-prefix` here).

Output looks like:

```
flatcapsule: kinds: audio
flatcapsule: arches: x86_64-linux-gnu
flatcapsule: x86_64-linux-gnu: 39 captured, ld-linux override = /usr/lib/x86_64-linux-gnu/ld-linux-x86-64.so.2
flatcapsule: audio: detected server = Pipewire
flatcapsule: wrote manifest to ./capture/manifest.json
```

FlatCapsule detected the live sound server and captured the client libraries the rootfs was missing — `libpulse`, `libpipewire`, and their dependency closure — into `./capture/lib/x86_64-linux-gnu/`.

## Run Firefox with the captured stack

Two things give the sandbox audio: the captured client libraries, and a path to the host's sound server. The libraries come from the capture; the path is the host's PulseAudio socket, which we bind on its own to a neutral path inside the sandbox and point `PULSE_SERVER` at — so the rest of your runtime directory stays outside the sandbox.

As in the GPU tutorial, the host's ld-linux is bound over the rootfs's loader only when the host's libc was captured. We build the bwrap arguments as an array and append that bind only when the manifest carries one:

```bash
bwrap_args=(
  --bind ./rootfs /
  --proc /proc
  --dev /dev
  --ro-bind /sys /sys
  --tmpfs /tmp
  --ro-bind /tmp/.X11-unix /tmp/.X11-unix
  --ro-bind /etc/resolv.conf /etc/resolv.conf
  --ro-bind "$XDG_RUNTIME_DIR/pulse/native" /tmp/pulse-native
  --setenv PULSE_SERVER unix:/tmp/pulse-native
  --setenv DISPLAY "${DISPLAY}"
  --setenv HOME /tmp
  --ro-bind / /run/host
  --ro-bind ./capture/lib/x86_64-linux-gnu /usr/lib/flatcapsule/x86_64-linux-gnu
  --setenv LD_LIBRARY_PATH /usr/lib/flatcapsule/x86_64-linux-gnu
)

# jq prints "null" when libc was not captured (e.g. a rootfs whose glibc is
# newer than the host's); only when it is a real path is there a loader to override.
ld_linux_src=$(jq -r '.archs[] | select(.tuple=="x86_64-linux-gnu") | .path_file_ld_linux_override' ./capture/manifest.json)
if [ "$ld_linux_src" != "null" ]; then
  # ld_linux_dest is where the kernel actually opens ld-linux at execve time,
  # the canonical real-file path the rootfs's PT_INTERP symlink chain resolves to.
  ld_linux_dest=$(bwrap --bind ./rootfs / -- readlink -f /lib64/ld-linux-x86-64.so.2)
  bwrap_args+=( --ro-bind "$ld_linux_src" "$ld_linux_dest" )
fi

bwrap "${bwrap_args[@]}" -- /usr/bin/firefox-esr
```

Firefox opens again. Navigate to the same WebM/Opus video and press play — this time you hear it.

The audio-specific binds are:

- `--ro-bind "$XDG_RUNTIME_DIR/pulse/native" /tmp/pulse-native` with `--setenv PULSE_SERVER unix:/tmp/pulse-native` — gives the sandbox the host's PulseAudio socket (PipeWire serves one too) at a neutral path, so only that one socket is exposed, not your whole runtime directory.
- `--ro-bind / /run/host` — exposes the host filesystem at `/run/host` so the captured symlinks resolve.
- `--ro-bind ./capture/lib/x86_64-linux-gnu /usr/lib/flatcapsule/x86_64-linux-gnu` — places the captured-libs directory inside the sandbox at a known path.
- `--setenv LD_LIBRARY_PATH …` — tells the dynamic linker to find the captured `libpulse` before falling through to the rootfs's own library tree, which has none.
- `--ro-bind "$ld_linux_src" "$ld_linux_dest"` — the conditional bind, appended only when `path_file_ld_linux_override` is non-null: it overrides the rootfs's ld-linux with the host's, preserving the matched-pair invariant.

The same rootfs that played silently two steps ago now has sound — same files, same Firefox binary. The captured `libpulse` lets Firefox's audio backend initialize, and the bound socket carries the stream to the host's sound server.

A note on codecs: Debian's `firefox-esr` ships no patent-encumbered AAC or H.264 decoder, so an MP4/AAC clip stays silent even with audio working. Test with WebM/Opus or Ogg Vorbis content, which Firefox decodes on its own.

## Clean up

Remove the rootfs, the capture directory, and the binaries:

```bash
rm -rf ./rootfs ./capture ./flatroot ./flatcapsule
```

## What we did

- Built a Debian rootfs containing Firefox but none of the audio client libraries.
- Watched a video play silently inside the bubblewrap sandbox because Firefox had no sound library and no server to talk to.
- Ran FlatCapsule against the rootfs and the host, capturing the host's audio client stack.
- Ran Firefox again with the captured libraries and the host's sound socket wired into the bubblewrap invocation, and heard it play through the host's sound server.

--8<-- "_glossary.md"
