---
tags:
  - architecture
  - audio
  - alsa
---

# ALSA

## The idea

ALSA is the layer the kernel speaks. Every other piece of Linux audio ultimately reaches the hardware through it, and on a machine with no sound server it is the *only* userspace audio there is. An application that uses ALSA links one library, `libasound.so.2`, and opens a device by name — `"default"`, `"hw:0,0"`, `"pulse"`. The name is not a file; it is resolved through a configuration tree (rooted at the host's `alsa.conf`, overlaid by drop-ins under `/etc/alsa/conf.d/`) into a chain of plugins that transform the stream on its way out. The most important name is `default` — the device almost every ALSA application opens when it has no reason to ask for anything specific.

The thing that makes ALSA the interesting case is that `libasound.so.2` is a hybrid. The same library can talk *straight to the kernel* through `/dev/snd/`, or it can route a stream into a sound server through a loadable bridge plugin — and which of those happens is decided entirely by configuration, not by the application. That flexibility is exactly what lets an unmodified ALSA application be steered at the host's PipeWire or PulseAudio without knowing either exists.

## The problem for a sandbox

Much software speaks only ALSA — older games, embedded code, anything that opens audio the simplest way there is. But on a modern desktop ALSA does not own the hardware; a server does. A sandboxed ALSA client that reaches for raw `hw` hits a device the host's server already holds open and gets `EBUSY`, or it opens a card the user is not actually listening to. So carrying `libasound.so.2` is necessary but nowhere near sufficient: the client also needs the bridge that connects ALSA to the live server, that bridge needs to be where the library looks for it, the `default` device needs to point at the server instead of at hardware, and the host's audio data needs to be reachable so the library can resolve card names and use-case profiles.

## How FlatCapsule handles it

All four [mechanisms](index.md#the-four-mechanisms) apply to ALSA — it is the only system that gets every one.

### Capture the client library

`libasound.so.2` is captured so the sandboxed application uses the host's ALSA userspace rather than a bundled copy. The host's library is the one whose configuration and plugins match the host, so resolving `default` against the host's server only works when the host's `libasound.so.2` is the one doing the resolving.

### Relocate the bridge plugins

The plugins that let an ALSA client speak to a server — `libasound_module_pcm_pipewire.so`, `libasound_module_pcm_pulse.so`, and friends — are loaded by name the moment a stream opens, from configuration, with nothing linking them. Because nothing links them, the dependency walk that finds the rest of the stack never sees them, so they are sought explicitly and, once captured, land flat in the capsule alongside every ordinary library. That is not where ALSA's loader looks: it searches its own `alsa-lib` sub-directory. Relocation moves the captured bridge plugins into that sub-directory so the loader finds them. A plugin that was sought but does not exist for a given architecture — common on a multi-architecture host where the secondary architecture's plugins simply are not installed — is passed over for that architecture in silence.

### Redirect the default device

This is the move that makes an *unaware* ALSA application work. FlatCapsule writes a configuration drop-in that forcibly re-points `default` at the live server, so `snd_pcm_open("default", …)` reaches the server instead of hardware. What the drop-in says follows directly from which server [was found live](index.md#the-one-fact-every-choice-turns-on-which-server-is-live):

- **PipeWire host** — route `default` straight at PipeWire:

    ```
    pcm.!default {
        type pipewire
        playback_node "-1"
        capture_node "-1"
    }
    ctl.!default { type pipewire }
    ```

- **PulseAudio host** — route `default` at PulseAudio, but keep a hardware fallback so a client still has somewhere to go if the server is unreachable:

    ```
    pcm.!default {
        type pulse
        fallback "sysdefault"
        hint {
            show on
            description "Default ALSA Output (currently PulseAudio Sound Server)"
        }
    }
    ctl.!default {
        type pulse
        fallback "sysdefault"
    }
    ```

- **ALSA-only host** — **nothing is written**. With no server to steer toward, plain ALSA opening real hardware is already the correct behaviour, and emitting a redirect would only point `default` at a server that is not there. The right action is no action, and no stray configuration directory is left behind.

The hardware fallback in the PulseAudio form but not the PipeWire form is deliberate and mirrors what each upstream ships: the PulseAudio path is the older, more conservative bridge that expects to occasionally find its server gone; the PipeWire path assumes the daemon that owns the session is present.

### Mirror the data tree

`libasound.so.2` reads files at runtime that live only on the host: the card database it matches a kernel driver against, and the Use Case Manager profiles modern codecs need. FlatCapsule reproduces the host's ALSA data tree as symlinks pointing back at the host through the consumer's mount location, so the library finds current, real files without anything being copied. If the host has no such tree, nothing is mirrored.

## What this leaves to the hardware

A handful of machines — those with an Intel audio DSP — need one more host data tree underneath ALSA: the firmware **topology** the DSP loads at boot. That is a hardware-firmware concern rather than part of ALSA's client surface, and it is covered on its own [Firmware topology](firmware.md) page.

--8<-- "_glossary.md"
