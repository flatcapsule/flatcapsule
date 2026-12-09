---
tags:
  - architecture
  - audio
  - pipewire
  - jack
---

# PipeWire

## The idea

PipeWire provides the modern answer that replaced everything above ALSA at once. Since around 2021 it has provided the default sound server across most major distributions, and it aims at a broad scope: a single multimedia graph that serves casual desktop audio, low-latency professional audio, and video streams, with a security model that works inside sandboxes. Applications reach the daemon through the native client library `libpipewire-0.3.so.0` over `$XDG_RUNTIME_DIR/pipewire-0`.

Its decisive move: impersonation. PipeWire answers the protocols of the servers it replaced rather than asking the world to rewrite its applications. It speaks the PulseAudio protocol on PulseAudio's own socket. It provides a drop-in JACK client. It offers an ALSA bridge. Applications that link `libpipewire-0.3.so.0` directly stay rare, and those applications come from PipeWire's own tools and patchbay GUIs. Everything else reaches PipeWire and believes it talks to PulseAudio, JACK, or raw ALSA. On a current host, every other page here resolves to PipeWire.

One architectural point matters for what follows. **PipeWire provides the engine and nothing more.** It moves audio through its graph but decides no policy, including which device acts as default and what to do when a headset gets plugged in. That job belongs to a separate session manager, WirePlumber, which runs on the host and applies the rules. FlatCapsule captures none of this. Policy belongs to the host, and the sandbox holds the client side alone.

## The problem for a sandbox

PipeWire covers the common case and demands the most involved client binding, for one reason that bare ALSA and PulseAudio do not share. The PipeWire client library cannot work alone. The moment it initialises, it loads a small set of its own **support plugins** by name, the low-level pieces of basic operation. Nothing links these plugins. They load on demand and appear in no dependency record. A capture that took the client library alone would yield a PipeWire that cannot even start. Beyond that, the same two arrangement needs as ALSA apply. Unaware ALSA clients need steering at PipeWire. The host's PipeWire data needs to stay reachable.

## How FlatCapsule handles it

PipeWire gets three of the four [mechanisms](index.md#four-mechanisms), and it provides the case the relocation mechanism exists for.

### Capture the client library

FlatCapsule captures `libpipewire-0.3.so.0`, so an application that links PipeWire natively reaches the host daemon. PipeWire also answers the PulseAudio and JACK protocols, and capturing those client libraries too (covered on the [PulseAudio](pulseaudio.md) page and the [JACK section](#jack) below) lets unmodified applications reach a PipeWire host without ever knowing that host runs PipeWire.

### Move the support plugins into place

FlatCapsule seeks the support plugins the client loads at start-up, since nothing links them and the dependency walk cannot find them. Once captured, they sit flat in the capsule like everything else where the client's loader will not look for them. Relocation moves them into the sub-directory where the loader searches. The captured PipeWire then comes up instead of failing at initialisation. FlatCapsule passes over a support plugin absent for a secondary architecture rather than treating it as a fault, as with every per-architecture step. The deeper detail of the plugin list and the loader's exact search path belongs to upstream PipeWire rather than to FlatCapsule. What matters architecturally: a client that loads pieces by name needs those pieces relocated to where it looks.

### Provide the redirect template when it runs live

When PipeWire runs as the detected live server, it supplies the body of the default-device [redirect](alsa.md#redirect-the-default-device) that ALSA writes, `type pipewire`, so a plain-ALSA client opening `default` gets routed into the PipeWire graph. Unlike the PulseAudio redirect, it keeps no hardware fallback, because a PipeWire host always has its session daemon present by definition. FlatCapsule also chooses PipeWire over PulseAudio whenever both sockets answer, since on such a host PipeWire drives the hardware and the PulseAudio socket provides a compatibility face.

### Mirror the data tree

The PipeWire client reads server configuration and profile data that live on the host. FlatCapsule mirrors that data tree as symlinks that point back at the host through the consumer's mount location, so the data stays current and unduplicated. When the host has no such tree, FlatCapsule mirrors nothing.

## JACK

JACK provides the professional-audio patchbay: sample-accurate routing, deterministic graph cycles, and the low latency that digital audio workstations and live performers need. Applications reach it through `libjack.so.0`. On a modern host, two implementations hide behind that one library name. Classic JACK (jackd2) provides its own `libjack.so.0` and expects a separate `jackd` server to run. PipeWire provides a *drop-in* `libjack.so.0` that routes JACK calls straight into the PipeWire daemon with no `jackd` at all, and a current desktop installs that copy. Both export the same symbols, so an application linked against one works against the other's server.

JACK appears here rather than as a page of its own for that reason. FlatCapsule's handling of JACK remains the thinnest of any system. It captures the client library and nothing more. FlatCapsule captures `libjack.so.0` so a JACK application finds the host's copy. On a modern host that copy provides PipeWire's drop-in and already routes into the live server. Server detection has no JACK case and no JACK-specific arrangement because FlatCapsule never steers toward JACK as a server in its own right. JACK provides a protocol reached *through* whichever server impersonates it. On a PipeWire host, PipeWire provides that server while the work that makes PipeWire reachable covers the work above. The page exists to make the decision to capture explicit, so a reader who notices JACK captured but never detected understands that FlatCapsule does this on purpose.

<!-- vale off -->
--8<-- "_glossary.md"
<!-- vale on -->
