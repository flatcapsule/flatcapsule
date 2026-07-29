---
tags:
  - architecture
  - audio
  - pulseaudio
---

# PulseAudio

## The idea

PulseAudio was *the* Linux desktop sound server for over a decade, from roughly 2008 until PipeWire displaced it around 2021. It runs as a per-user daemon on top of ALSA and gives desktop users the things bare ALSA never offered: per-application volume, automatic stream routing, hot-plug handling, network transparency, and resampling. It models the world as **sinks** (outputs) and **sources** (inputs), with ALSA hardware sitting behind them, and applications reach it through one client library, `libpulse.so.0`, which connects to the daemon over `$XDG_RUNTIME_DIR/pulse/native`.

`libpulse.so.0` is the single most widely linked audio library on Linux. Nearly every media player, browser, and game reaches audio through it, often without the application's author choosing PulseAudio at all — toolkits and game libraries pick it underneath. Two companion libraries ride along for particular callers: `libpulse-simple.so.0`, a blocking play-a-buffer convenience wrapper, and `libpulse-mainloop-glib.so.0`, which folds PulseAudio's event loop into GLib's for GTK applications. An application may link any of the three.

## The problem for a sandbox

The PulseAudio protocol is the lingua franca of desktop audio, and that is true even on machines that no longer run PulseAudio: a PipeWire host answers the very same protocol on the very same socket through its compatibility service, so a sandbox that carries the PulseAudio client works against both. This page is therefore narrowly about the host that runs *genuine* PulseAudio — an older system where the daemon listening on `pulse/native` really is `pulseaudio`, opening the hardware itself and mixing in userspace. (When PipeWire is the one answering, the [PipeWire](pipewire.md) page governs.) On such a host the job is to make the client library present and to make sure even applications that only speak ALSA are steered toward the PulseAudio socket.

## How FlatCapsule handles it

PulseAudio gets the fewest [mechanisms](index.md#the-four-mechanisms) of any real server, and saying which it does *not* get is as much the design as saying which it does.

### Capture the client family

All three client libraries are captured — the full asynchronous library, the simple wrapper, and the GLib-mainloop variant — because an application may link any one of them and a missing variant is a missing dependency at load time. With the host's PulseAudio client present, an application's connection lands on the host daemon's socket and is served by the real server.

### Provide the redirect template when it is the live server

PulseAudio has no client-loaded plugins in FlatCapsule's roster to relocate and no runtime data tree to mirror, so it contributes nothing of its own to the capsule beyond the captured libraries. Its one remaining role is to steer *ALSA-only* clients: when PulseAudio is the detected live server, it supplies the body of the default-device [redirect](alsa.md#redirect-the-default-device) that ALSA writes — `type pulse`, with a `sysdefault` hardware fallback so a client still has somewhere to go if the server is unreachable. The conservative fallback is characteristic of PulseAudio's era, when the server going away mid-session was a case worth handling; it is the visible difference from the PipeWire redirect, which assumes the session's daemon is present.

### What it deliberately does not get

There is no plugin relocation, because the PulseAudio client loads nothing by name that the dependency walk misses. There is no data-tree mirror, because the client reads no host data tree to function. A sandbox reaches PulseAudio with nothing more than the captured client family and — for ALSA holdouts — the redirect that points `default` at the server. Adding anything further would be capturing for a problem the system does not have.

--8<-- "_glossary.md"
