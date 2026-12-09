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

These pages describe how FlatCapsule makes a sandboxed application produce sound on a host whose audio stack it does not control. They describe an architecture rather than a tour of the code. Each page states one idea (what a layer of Linux audio does and what problem it poses for a sandbox). It then describes the *shape* of FlatCapsule's answer: the work it performs and the reason behind that work. The pages leave out how any one release carries out the work, because the same architecture could take more than one form.

The reading order runs bottom-up, the way the stack itself gets built. [ALSA](alsa.md) provides the substrate the kernel speaks. [PulseAudio](pulseaudio.md) came next as the desktop server that grew on top of it. [PipeWire](pipewire.md) provides the modern server that absorbed both PulseAudio and JACK. [Firmware topology](firmware.md) covers the hardware-conditional data a handful of machines need underneath everything. Read this page first, because it defines the one decision and the four mechanisms every other page refers to by name.

## The decision that separates audio from graphics

A GPU driver lives *inside* the sandbox. Its userspace half speaks directly to the kernel and must match the rootfs it runs against (that covers the whole [GPU capture problem](../../explanation/index.md)). Audio works the other way around. That single fact shapes everything here: **the sound server runs on the host while the sandbox carries client libraries and nothing else.**

An application links a client library. That client library connects to the host's server over a UNIX-domain socket. The server alone opens the kernel's sound devices under `/dev/snd/`. Nothing in the sandbox runs `pipewire`, `pulseaudio`, or `jackd`. FlatCapsule captures no server. It captures the thin client side an application links, plus the handful of pieces those clients load behind their own back, arranged so they can find the host's server.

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

The per-server pages follow from these consequences:

- **One server speaks every protocol.** On a modern host, PipeWire answers the PulseAudio protocol, the JACK protocol, and its native protocol from one daemon. A sandbox that carries `libpulse.so.0` works unchanged against that PipeWire host, against a legacy PulseAudio host, and even against a plain-ALSA host with no server at all. The client library stays identical in every case, and the host alone changes.
- **Capture stays the same on every host. The arrangement alone differs.** The libraries that travel stay fixed. What changes per host comes down to which server stays live, and that decides where unaware clients get steered.
- **Policy stays on the host.** Codec negotiation, Bluetooth profile switching, and the choice of default device all belong to the host server. From inside the sandbox, a Bluetooth headset looks like another sink reached over the ordinary socket. FlatCapsule captures nothing Bluetooth-specific.

## The one fact every choice turns on: which server stays live

The host's session decides everything downstream, and that session changes from moment to moment. It comes down to whichever daemon happens to listen right now. FlatCapsule fixes the answer once at the start of the audio work. The verdict then falls into one of three cases:

| Live server | How FlatCapsule recognises it | Result |
|---|---|---|
| **PipeWire** | the socket `$XDG_RUNTIME_DIR/pipewire-0` accepts a connection | the modern unifier owns the session |
| **PulseAudio** | PipeWire stays silent, but `$XDG_RUNTIME_DIR/pulse/native` accepts a connection | a legacy server owns the session |
| **Plain ALSA** | neither socket answers | no server runs, so clients must reach the kernel directly |

The design turns on two details. FlatCapsule judges liveness by whether a socket *accepts a connection*, never by whether the socket file exists. A crashed daemon leaves its file behind, and trust in that file would falsely announce a dead server. When both real servers answer (they can legitimately coexist), **PipeWire takes precedence**. On such a host PipeWire drives the hardware while PulseAudio provides a compatibility face.

## Four mechanisms

Everything FlatCapsule does for audio falls into one of four moves. The per-server pages name these moves rather than re-describe them.

- **Capture**: bring the host's client library into the per-architecture capsule. The application then links the host's copy and speaks the same protocol the live server expects. Example: FlatCapsule captures `libpulse.so.0`, so a media player reaches the host's PulseAudio socket instead of a bundled client talking to a socket that may not exist.
- **Relocation**: move the plugins a client loads *by name at runtime* into the sub-directory its loader searches. These plugins appear in no dependency record because nothing links them and they open on demand. Capture deposits them flat alongside everything else where their loader will not look. Relocation moves them to where they become reachable rather than present and nothing more.
- **Redirect**: write a small configuration drop-in that re-points the system's *default* device at the live server, so an application that asks for "default" expecting hardware ends up routed to the server without a change to the application. Example, on a PipeWire host: `pcm.!default { type pipewire }`.
- **Mirror**: reproduce a host data tree (device profiles, server configuration, firmware) as symlinks that point back at the originals through the path where the consumer mounts the host, so the data stays current and never duplicates. When the host has no such tree, FlatCapsule mirrors nothing and reports the absence rather than conjuring an empty tree.

## Which mechanisms each system gets

Each system gets its own set of mechanisms, and that asymmetry forms the design. A page exists to explain why a system gets the mechanisms it does and why it does not get the others.

| System | What FlatCapsule does |
|---|---|
| [**ALSA**](alsa.md) | capture the client library, move its bridge plugins into place, emit the default-device redirect, and mirror its data tree |
| [**PulseAudio**](pulseaudio.md) | capture the client family and provide the redirect template when it runs live, with no plugins and no data tree |
| [**PipeWire**](pipewire.md) | capture the client library, move its support plugins into place, provide the redirect template when live, and mirror its data tree |
| **JACK** (on the [PipeWire](pipewire.md#jack) page) | capture the client library and nothing else, reached through whichever server impersonates it |
| [**Firmware topology (SOF)**](firmware.md) | mirror the host's audio-DSP topology tree, on the handful of machines that have one |

## Why every mechanism runs per architecture

Much audio software (Wine and most Windows games above all) runs 32-bit, and a 32-bit process loads 32-bit libraries from a separate search path. Capture, relocation, and mirroring happen once per architecture the host carries, not once in total. FlatCapsule skips a plugin that exists for 64-bit but not for the secondary architecture, rather than treating it as an error. When a host carries no libraries for an architecture, workloads of that architecture cannot have audio, because nothing exists to capture.

## The runtime handoff

FlatCapsule produces the capsule and launches nothing. For the captured stack to reach the host, the consumer that reads the [manifest](../spec/generate.md) must bind the host's server sockets and kernel device nodes into the sandbox. Those nodes include `$XDG_RUNTIME_DIR/pulse/native`, `$XDG_RUNTIME_DIR/pipewire-0`, `/dev/snd/`, and `/proc/asound/`. That binding rests with the consumer and belongs to the rest of the [resolver-consumer contract](../../explanation/resolver-consumer-contract.md). These pages stop at what the capsule contains.

<!-- vale off -->
--8<-- "_glossary.md"
<!-- vale on -->
