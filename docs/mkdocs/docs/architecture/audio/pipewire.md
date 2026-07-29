---
tags:
  - architecture
  - audio
  - pipewire
  - jack
---

# PipeWire

## The idea

PipeWire is the modern answer that replaced everything above ALSA at once. Since around 2021 it has been the default sound server across most major distributions, and its ambition is broad: a single multimedia graph that serves casual desktop audio, low-latency professional audio, and video streams alike, with a security model that works inside sandboxes. Applications reach the daemon through the native client library `libpipewire-0.3.so.0` over `$XDG_RUNTIME_DIR/pipewire-0`.

Its decisive move is impersonation. Rather than make the world rewrite its applications, PipeWire answers the protocols of the servers it replaced: it speaks the PulseAudio protocol on PulseAudio's own socket, it provides a drop-in JACK client, and it offers an ALSA bridge. So very few applications actually link `libpipewire-0.3.so.0` directly — mostly PipeWire's own tools and patchbay GUIs — while everything else reaches PipeWire believing it is talking to PulseAudio, JACK, or raw ALSA. This is why, on a current host, every other page here ultimately resolves to PipeWire.

One architectural point matters for what follows: **PipeWire is only the engine.** It moves audio through its graph but decides no policy — not which device is default, not what to do when a headset is plugged in. That job belongs to a separate session manager, WirePlumber, which runs on the host and applies the rules. FlatCapsule captures none of this: policy is the host's, and the sandbox only ever holds the client side.

## The problem for a sandbox

PipeWire is the common case, and it is also the most involved client to bind, for one reason that bare ALSA and PulseAudio do not share. The PipeWire client library cannot stand on its own: the moment it initialises, it loads a small set of its own **support plugins** by name — the low-level pieces it needs to run at all. Nothing links these plugins; they are loaded on demand, so they appear in no dependency record and a capture that took only the client library would yield a PipeWire that cannot even start. Beyond that, the same two arrangement needs as ALSA apply: unaware ALSA clients must be steered at PipeWire, and the host's PipeWire data must be reachable.

## How FlatCapsule handles it

PipeWire gets three of the four [mechanisms](index.md#the-four-mechanisms), and it is the case the relocate mechanism exists for.

### Capture the client library

`libpipewire-0.3.so.0` is captured so an application that links PipeWire natively reaches the host daemon. Because PipeWire also answers the PulseAudio and JACK protocols, capturing those client libraries too (covered on the [PulseAudio](pulseaudio.md) page and the [JACK section](#jack) below) is what lets unmodified applications reach a PipeWire host without ever knowing it is PipeWire.

### Relocate the support plugins

The support plugins the client loads at start-up are sought explicitly — since nothing links them, the dependency walk cannot find them — and, once captured, they land flat in the capsule like everything else, where the client's loader will not look for them. Relocation moves them into the sub-directory the loader actually searches, so the captured PipeWire comes up instead of failing at initialisation. As with every per-architecture step, a support plugin absent for a secondary architecture is passed over rather than treated as a fault. The deeper detail of *which* plugins these are and the loader's exact search path is upstream PipeWire's business, not FlatCapsule's; what matters architecturally is that a client which loads pieces by name needs those pieces relocated to where it looks.

### Provide the redirect template when it is the live server

When PipeWire is the detected live server, it supplies the body of the default-device [redirect](alsa.md#redirect-the-default-device) that ALSA writes — `type pipewire` — so an ALSA-only client opening `default` is routed into the PipeWire graph. Unlike the PulseAudio redirect it keeps no hardware fallback, because a PipeWire host is one whose session daemon is present by definition. PipeWire is also chosen over PulseAudio whenever both sockets answer, since on such a host PipeWire is the engine actually driving the hardware and the PulseAudio socket is merely its compatibility face.

### Mirror the data tree

The PipeWire client reads server configuration and profile data that live on the host; FlatCapsule mirrors that data tree as symlinks pointing back at the host through the consumer's mount location, so the data stays current and unduplicated. When the host has no such tree, nothing is mirrored.

## JACK

JACK is the professional-audio patchbay: sample-accurate routing, deterministic graph cycles, and the low latency that digital audio workstations and live performers need. Applications reach it through `libjack.so.0`. The thing to understand about JACK on a modern host is that there are two implementations behind that one library name. Classic JACK (jackd2) ships its own `libjack.so.0` and expects a separate `jackd` server to be running. PipeWire ships a *drop-in* `libjack.so.0` that routes JACK calls straight into the PipeWire daemon with no `jackd` at all — and on a current desktop this is what is installed. Both export the same symbols, so an application linked against one works against the other's server.

This is why JACK appears here rather than as a page of its own. FlatCapsule's handling of JACK is the thinnest of any system: **capture the client library, and nothing else.** `libjack.so.0` is captured so a JACK application finds the host's copy — which, on a modern host, is PipeWire's drop-in and therefore already routes into the live server. There is no JACK case in server detection and no JACK-specific arrangement, because JACK is not a server FlatCapsule steers toward in its own right; it is a protocol reached *through* whichever server impersonates it. On a PipeWire host that server is PipeWire, and the work that makes PipeWire reachable is the work above. The page exists to make the capture-only decision explicit, so a reader who notices JACK is captured but never detected understands that this is by design, not an omission.

--8<-- "_glossary.md"
