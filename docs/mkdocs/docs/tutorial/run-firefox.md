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

This tutorial builds a Debian rootfs with Firefox and no audio client libraries. A video inside it plays without sound. FlatCapsule then captures the host's audio stack against the rootfs's view, and the same Firefox plays sound through the host's sound server. By the end you will have seen FlatCapsule do its core job for audio, connecting a sandboxed rootfs with no sound libraries of its own to the host's PipeWire or PulseAudio server.

## Before we start

Work in a fresh directory. You will need three tools on the host, plus a running sound server (if audio plays on your machine, you already have what you need: its PipeWire or PulseAudio exposes a PulseAudio socket at `$XDG_RUNTIME_DIR/pulse/native`, and we connect to that socket).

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

bubblewrap (`bwrap`) provides the sandbox, and `jq` reads the path FlatCapsule records in the manifest. Both appear in every modern Linux distribution's package archive:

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

FlatRoot resolves dependencies and downloads the packages in parallel. It extracts them into `./rootfs`. The result brings Firefox, the GTK and X11 client libraries, glibc, and the rest of the minimal Debian base. The rootfs leaves the audio pieces out, carrying neither `libpulse` nor `libpipewire` nor an ALSA-to-server bridge. Firefox dlopens its sound backend at runtime, so nothing in the dependency closure pulls those libraries in. The rootfs has no way to reach a sound server.

## Try Firefox without FlatCapsule

Sandbox into the rootfs with bubblewrap. We then run Firefox with the X11 display and name resolution. We also give it a writable home, but nothing for audio:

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

Firefox opens. Open a video with WebM/Opus audio, such as any clip on `youtube.com`. Then press play. The picture moves but no sound comes through. In the terminal you will see Firefox report `OpenCubeb() failed to init cubeb`: with no client library and no server socket, its audio backend cannot initialize.

This state has no audio. The next step fixes it. Close Firefox before continuing.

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

`--kind audio` restricts the capture to the audio stack. `--host-prefix /run/host` tells FlatCapsule the sandbox-side path where the consumer will bind the host filesystem, and the tool emits captured-libs symlink targets with that prefix. Pick whatever path your consumer will use. Keep one constraint in mind: the same prefix must appear on both sides (the `--ro-bind` destination below and the `--host-prefix` here).

Output looks like:

```
flatcapsule: kinds: audio
flatcapsule: arches: x86_64-linux-gnu
flatcapsule: x86_64-linux-gnu: 39 captured, ld-linux override = /usr/lib/x86_64-linux-gnu/ld-linux-x86-64.so.2
flatcapsule: audio: detected server = Pipewire
flatcapsule: wrote manifest to ./capture/manifest.json
```

FlatCapsule detected the live sound server and captured the client libraries the rootfs lacked (`libpulse`, `libpipewire`, and their dependency closure) into `./capture/lib/x86_64-linux-gnu/`.

## Run Firefox with the captured stack

The sandbox needs the captured client libraries and a path to the host's sound server. The libraries come from the capture. The path leads to the host's PulseAudio socket, which we bind on its own to a neutral path inside the sandbox and point `PULSE_SERVER` at, so the rest of your runtime directory stays outside the sandbox.

As in the GPU tutorial, the host's ld-linux goes over the rootfs's loader when the capture includes the host's libc. We build the bwrap arguments as an array and append that bind when the manifest carries one:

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

Firefox opens again. Navigate to the same WebM/Opus video and press play. This time you hear it.

The audio-specific binds follow:

- `--ro-bind "$XDG_RUNTIME_DIR/pulse/native" /tmp/pulse-native` with `--setenv PULSE_SERVER unix:/tmp/pulse-native`: gives the sandbox the host's PulseAudio socket (PipeWire serves one too) at a neutral path, so the sandbox exposes that one socket rather than your whole runtime directory.
- `--ro-bind / /run/host`: exposes the host filesystem at `/run/host` so the captured symlinks resolve.
- `--ro-bind ./capture/lib/x86_64-linux-gnu /usr/lib/flatcapsule/x86_64-linux-gnu`: places the captured-libs directory inside the sandbox at a known path.
- `--setenv LD_LIBRARY_PATH …`: tells the program loader to find the captured `libpulse` before it reaches the rootfs's own library tree, which has none.
- `--ro-bind "$ld_linux_src" "$ld_linux_dest"`: the conditional bind. Append it when `path_file_ld_linux_override` holds a non-null value. It overrides the rootfs's ld-linux with the host's, preserving the matched-pair invariant.

The same rootfs that played without sound two steps ago now has sound, with the same files and the same Firefox binary. The captured `libpulse` lets Firefox's audio backend initialize, and the bound socket carries the stream to the host's sound server.

One note on codecs. Debian's `firefox-esr` lacks the patent-encumbered AAC and H.264 decoders, so an MP4/AAC clip stays without sound even with audio working. Test with WebM/Opus or Ogg Vorbis content, which Firefox decodes on its own.

## Clean up

Remove the rootfs, the capture directory, and the binaries:

```bash
rm -rf ./rootfs ./capture ./flatroot ./flatcapsule
```

## What we did

- Built a Debian rootfs containing Firefox but none of the audio client libraries.
- Watched a video play without sound inside the bubblewrap sandbox because Firefox had no sound library and no server to talk to.
- Ran FlatCapsule against the rootfs and the host, capturing the host's audio client stack.
- Ran Firefox again with the captured libraries and the host's sound socket wired into the bubblewrap invocation, and heard it play through the host's sound server.

<!-- vale off -->
--8<-- "_glossary.md"
<!-- vale on -->
