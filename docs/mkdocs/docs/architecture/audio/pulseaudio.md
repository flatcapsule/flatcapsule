---
tags:
  - architecture
  - audio
  - pulseaudio
---

# PulseAudio

## The idea

PulseAudio provided the Linux desktop sound server for over a decade, from about 2008 until PipeWire displaced it around 2021. It runs as a per-user daemon on top of ALSA and gives desktop users what bare ALSA never offered: per-application volume, automatic stream routing, hot-plug handling, network transparency, and resampling. It models the world as **sinks** (outputs) and **sources** (inputs), with ALSA hardware sitting behind them, and applications reach it through one client library, `libpulse.so.0`, which connects to the daemon over `$XDG_RUNTIME_DIR/pulse/native`.

`libpulse.so.0` provides the most widely linked audio library on Linux. Nearly every media player, browser, and game reaches audio through it, often without the application's author choosing PulseAudio at all, because toolkits and game libraries pick it underneath. A pair of companion libraries handles narrower callers: `libpulse-simple.so.0`, a blocking play-a-buffer convenience wrapper, and `libpulse-mainloop-glib.so.0`, which folds PulseAudio's event loop into GLib's for GTK applications. An application may link any of the three.

## The problem for a sandbox

The PulseAudio protocol provides the lingua franca of desktop audio, and that holds even on machines that no longer run PulseAudio. A PipeWire host answers the same protocol on the same socket through its compatibility service, so a sandbox that carries the PulseAudio client works against both. This page covers one narrow case, the host that runs real PulseAudio. That older system has a daemon listening on `pulse/native` that truly runs `pulseaudio`, opening the hardware itself and mixing in userspace. (When PipeWire answers, the [PipeWire](pipewire.md) page governs.) On such a host the job comes down to making the client library present and making sure even applications that speak ALSA alone get steered toward the PulseAudio socket.

## How FlatCapsule handles it

PulseAudio receives the smallest number of [mechanisms](index.md#four-mechanisms) of any real server, and the design depends as much on the mechanisms it skips as on the ones it gets.

### Capture the client family

FlatCapsule captures all three client libraries (the full asynchronous library, the simple wrapper, and the GLib-mainloop variant), because an application may link any one of them and a missing variant points at a missing dependency at load time. With the host's PulseAudio client present, an application's connection reaches the host daemon's socket and the real server answers it.

### Provide the redirect template when it runs live

PulseAudio has no client-loaded plugins in FlatCapsule's roster to move and no runtime data tree to mirror, so it contributes nothing of its own to the capsule beyond the captured libraries. Its one remaining role involves steering *plain-ALSA* clients. When PulseAudio runs as the detected live server, it supplies the body of the default-device [redirect](alsa.md#redirect-the-default-device) that ALSA writes, `type pulse`, with a `sysdefault` hardware fallback so a client still has somewhere to go if the server becomes unreachable. The conservative fallback fits PulseAudio's era, when a server going away mid-session deserved handling. That fallback marks the visible difference from the PipeWire redirect, which assumes the session's daemon stays present.

### Mechanisms it skips

Plugin relocation has no place here, because the PulseAudio client loads nothing by name that the dependency walk misses. A data-tree mirror has no place either, because the client reads no host data tree to function. A sandbox reaches PulseAudio with nothing more than the captured client family and, for ALSA holdouts, the redirect that points `default` at the server. Adding anything further would capture for a problem the system does not have.

<!-- vale off -->
--8<-- "_glossary.md"
<!-- vale on -->
