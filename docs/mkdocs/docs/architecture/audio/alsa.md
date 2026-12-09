---
tags:
  - architecture
  - audio
  - alsa
---

# ALSA

## The idea

ALSA provides the layer the kernel speaks. Every other piece of Linux audio reaches the hardware through it in the end, and on a machine with no sound server it provides the sole userspace audio layer. An application that uses ALSA links one library, `libasound.so.2`, and opens a device by name: `"default"`, `"hw:0,0"`, `"pulse"`. None of those names points at a file. ALSA resolves the name through a configuration tree (rooted at the host's `alsa.conf`, overlaid by drop-ins under `/etc/alsa/conf.d/`) into a chain of plugins that transform the stream on its way out. The most important name, `default`, names the device almost every ALSA application opens when it has no reason to ask for anything specific.

`libasound.so.2` makes ALSA the interesting case because it works as a hybrid. The same library can talk *straight to the kernel* through `/dev/snd/`. It can also route a stream into a sound server through a loadable bridge plugin. Configuration alone decides which of those happens rather than the application. That flexibility lets FlatCapsule steer an unmodified ALSA application at the host's PipeWire or PulseAudio without the application knowing either one exists.

## The problem for a sandbox

Much software speaks ALSA and nothing else, such as older games, embedded code, and anything that opens audio in the simplest way. On a modern desktop, though, ALSA does not own the hardware. A server does. A sandboxed ALSA client that reaches for raw `hw` hits a device the host's server already holds open and gets `EBUSY`, or it opens a card the user does not listen to. Carrying `libasound.so.2` covers part of the job and nowhere near the whole. The client also needs the bridge that connects ALSA to the live server. That bridge needs to sit where the library looks for it. The `default` device needs to point at the server instead of at hardware. The host's audio data needs to stay reachable so the library can resolve card names and use-case profiles.

## How FlatCapsule handles it

All four [mechanisms](index.md#four-mechanisms) apply to ALSA, the sole system that gets every one.

### Capture the client library

FlatCapsule captures `libasound.so.2`, so the sandboxed application uses the host's ALSA userspace rather than a bundled copy. The host's library carries the configuration and plugins that match the host, so resolving `default` against the host's server works when the host's `libasound.so.2` does the resolving.

### Move the bridge plugins into place

The plugins that let an ALSA client speak to a server (`libasound_module_pcm_pipewire.so`, `libasound_module_pcm_pulse.so`, and friends) load by name the moment a stream opens, from configuration, with nothing linking them. Because nothing links them, the dependency walk that finds the rest of the stack never sees them. FlatCapsule seeks those plugins on purpose. Once captured, they sit flat in the capsule alongside every ordinary library, and ALSA's loader does not look there. The loader searches its own `alsa-lib` sub-directory. Relocation moves the captured bridge plugins into that sub-directory so the loader finds them. FlatCapsule passes over a plugin that does not exist for an architecture (a common case on a multi-architecture host where the secondary architecture has no plugins) rather than treating the absence as an error.

### Redirect the default device

This move makes an *unaware* ALSA application work. FlatCapsule writes a configuration drop-in that forcibly re-points `default` at the live server, so `snd_pcm_open("default", …)` reaches the server instead of hardware. What the drop-in says follows directly from the server that [FlatCapsule found live](index.md#the-one-fact-every-choice-turns-on-which-server-stays-live):

- **PipeWire host**: route `default` straight at PipeWire:

    ```
    pcm.!default {
        type pipewire
        playback_node "-1"
        capture_node "-1"
    }
    ctl.!default { type pipewire }
    ```

- **PulseAudio host**: route `default` at PulseAudio, but keep a hardware fallback so a client still has somewhere to go if the server becomes unreachable:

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

- **Plain ALSA host**: **FlatCapsule writes nothing**. With no server to steer toward, plain ALSA opening real hardware already gives the correct behaviour. A redirect would point `default` at a server that does not exist. The right action stays none. FlatCapsule leaves no stray configuration directory behind.

The hardware fallback in the PulseAudio form, absent from the PipeWire form, mirrors what each upstream provides. The PulseAudio path provides the older, more conservative bridge that expects to find its server gone now and then. The PipeWire path assumes the daemon that owns the session stays present.

### Mirror the data tree

`libasound.so.2` reads files at runtime that live on the host alone. Those files include the card database it matches a kernel driver against and the Use Case Manager profiles modern codecs need. FlatCapsule reproduces the host's ALSA data tree as symlinks that point back at the host through the consumer's mount location, so the library finds current, real files and copies nothing. If the host has no such tree, FlatCapsule mirrors nothing.

## What this leaves to the hardware

A handful of machines (those with an Intel audio DSP) need one more host data tree underneath ALSA: the firmware **topology** the DSP loads at boot. That concern belongs to hardware firmware rather than to ALSA's client surface, and its own [Firmware topology](firmware.md) page covers it.

<!-- vale off -->
--8<-- "_glossary.md"
<!-- vale on -->
