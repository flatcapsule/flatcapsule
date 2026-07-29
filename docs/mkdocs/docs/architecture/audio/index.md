---
tags:
  - architecture
  - audio
  - alsa
  - pulseaudio
  - pipewire
  - jack
---

# Audio

These pages describe how FlatCapsule makes a sandboxed application produce sound on a host whose audio stack it does not control. They are an architecture, not a tour of the code: each one states an idea — what a layer of Linux audio is and what problem it poses for a sandbox — and then the *shape* of FlatCapsule's answer, the work that is done and why. How that work is carried out in any particular release is an implementation detail and is deliberately left out; the same architecture could be realised more than one way.

The reading order is bottom-up, the way the stack itself is built: [ALSA](alsa.md) is the substrate the kernel speaks; [PulseAudio](pulseaudio.md) was the desktop server that grew on top of it; [PipeWire](pipewire.md) is the modern server that absorbed both PulseAudio and JACK; and [firmware topology](firmware.md) is the hardware-conditional data a few machines need underneath all of it. Read this page first — it defines the one decision and the four mechanisms every other page refers to by name.

## The decision that separates audio from graphics

A GPU driver has to live *inside* the sandbox, because its userspace half speaks directly to the kernel and must match the rootfs it runs against (that is the whole [GPU capture problem](../../explanation/index.md)). Audio is built the other way around, and that single fact shapes everything here: **the sound server runs on the host, and the sandbox ships client libraries only.**

An application links a client library; the client library connects to the host's server over a UNIX-domain socket; the server is the only process that ever opens the kernel's sound devices under `/dev/snd/`. Nothing in the sandbox runs `pipewire`, `pulseaudio`, or `jackd`. What FlatCapsule captures, therefore, is not a server — it is the thin client side an application links and the few pieces those clients load behind their own back, arranged so they can find the host's server.

```mermaid
flowchart TB
    App["Application (player, browser, game, DAW)"]
    subgraph Sandbox["Client libraries — captured into the sandbox"]
      direction LR
      Pulse["libpulse.so.0"]
      Asound["libasound.so.2"]
      Jack["libjack.so.0"]
      PW["libpipewire-0.3.so.0"]
    end
    subgraph Host["Sound server — on the host, never captured"]
      Server["PipeWire (or legacy PulseAudio / jackd)"]
    end
    Kernel["ALSA kernel subsystem (/dev/snd/*)"]
    HW["Sound card / USB / HDMI / Bluetooth"]

    App --> Sandbox
    Pulse -- "unix:$XDG_RUNTIME_DIR/pulse/native" --> Host
    Asound -- "ALSA bridge plugin" --> Host
    Jack -- "unix:$XDG_RUNTIME_DIR/pipewire-0" --> Host
    PW -- "unix:$XDG_RUNTIME_DIR/pipewire-0" --> Host
    Server --> Kernel
    Kernel --> HW
```

Three consequences follow, and they are why the per-server pages look the way they do:

- **One server speaks every protocol.** A modern PipeWire host answers the PulseAudio protocol, the JACK protocol, and its own native protocol from one daemon. A sandbox that carries `libpulse.so.0` works unchanged against a PipeWire host, a genuine legacy PulseAudio host, and even an ALSA-only host with no server at all — because the client library is identical in every case and only the host differs.
- **Capture is the same on every host; only the arrangement differs.** The libraries that travel are fixed; what changes per host is which server is live, which decides where unaware clients get steered.
- **Policy stays on the host.** Codec negotiation, Bluetooth profile switching, and "which device is default" are the host server's job. From inside the sandbox a Bluetooth headset is just another sink reached over the ordinary socket; FlatCapsule captures nothing Bluetooth-specific.

## The one fact every choice turns on: which server is live

The host's session decides everything downstream, and it is not a static fact — it is whichever daemon happens to be listening right now. FlatCapsule settles it once, at the start of the audio work, and the verdict is one of three cases:

| Live server | How it is recognised | Result |
|---|---|---|
| **PipeWire** | a connection to `$XDG_RUNTIME_DIR/pipewire-0` is accepted | the modern unifier owns the session |
| **PulseAudio** | PipeWire is silent, but `$XDG_RUNTIME_DIR/pulse/native` is accepted | a genuine legacy server owns the session |
| **ALSA-only** | neither socket answers | there is no server; clients must reach the kernel directly |

Two details are load-bearing. Liveness is judged by whether a socket *accepts a connection*, never by whether the socket file exists — a crashed daemon leaves its file behind, and trusting the file would falsely announce a dead server. And when both real servers answer (they can legitimately coexist), **PipeWire wins**, because on such a host PipeWire is the one actually driving the hardware and PulseAudio is its compatibility face.

## The four mechanisms

Everything FlatCapsule does for audio is one of four moves. The per-server pages name these rather than re-describe them.

- **Capture** — bring the host's client library into the per-architecture capsule, so the application links the host's copy and therefore speaks the exact protocol the live server expects. Example: `libpulse.so.0` is captured so a media player reaches the host's PulseAudio socket instead of a bundled client talking to a socket that may not exist.
- **Relocate** — move the plugins a client loads *by name at runtime* into the sub-directory its loader actually searches. These plugins appear in no dependency record (nothing links them; they are opened on demand), so capture deposits them flat alongside everything else, where their loader will not look — relocation puts them where they become reachable rather than merely present.
- **Redirect** — write a small configuration drop-in that re-points the system's *default* device at the live server, so an application that asks for "default" expecting hardware is transparently routed to the server without being modified. Example, on a PipeWire host: `pcm.!default { type pipewire }`.
- **Mirror** — reproduce a host data tree (device profiles, server configuration, firmware) as symlinks pointing back at the originals through the path the consumer mounts the host at, so the data stays current and is never duplicated. When the host has no such tree, nothing is mirrored and the absence is reported rather than an empty tree conjured.

## Which mechanisms each system gets

The systems are not bound symmetrically, and the asymmetry *is* the design — a page mostly exists to explain why a system gets the mechanisms it does and, just as importantly, why it does not get the others.

| System | What FlatCapsule does |
|---|---|
| [**ALSA**](alsa.md) | capture the client library; relocate its bridge plugins; emit the default-device redirect; mirror its data tree |
| [**PulseAudio**](pulseaudio.md) | capture the client family; provide the redirect template when it is the live server — no plugins, no data tree |
| [**PipeWire**](pipewire.md) | capture the client library; relocate its support plugins; provide the redirect template when live; mirror its data tree |
| **JACK** (on the [PipeWire](pipewire.md#jack) page) | capture the client library only — reached through whichever server impersonates it |
| [**Firmware topology (SOF)**](firmware.md) | mirror the host's audio-DSP topology tree, on the few machines that have one |

## Why every mechanism runs per architecture

A great deal of audio software — Wine and most Windows games above all — is 32-bit, and a 32-bit process can only load 32-bit libraries from a separate search path. So capture, relocation, and mirroring are not done once; they are done for each architecture the host carries, and a plugin that exists for 64-bit but not for the secondary architecture is simply passed over for that architecture rather than treated as an error. If a host ships no libraries for an architecture at all, workloads of that architecture cannot have audio — there is nothing to capture.

## The runtime handoff

FlatCapsule produces the capsule; it does not launch anything. For the captured stack to reach the host, the consumer that reads the [manifest](../spec/generate.md) must bind the host's server sockets and kernel device nodes into the sandbox — at minimum `$XDG_RUNTIME_DIR/pulse/native`, `$XDG_RUNTIME_DIR/pipewire-0`, `/dev/snd/`, and `/proc/asound/`. That binding is the consumer's responsibility and is described with the rest of the [resolver-consumer contract](../../explanation/resolver-consumer-contract.md); these pages stop at what the capsule contains.

--8<-- "_glossary.md"
