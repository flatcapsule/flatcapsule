---
tags:
  - architecture
  - audio
  - alsa
---

# Firmware topology (SOF)

## The idea

A few machines do not mix audio in the CPU at all. Laptops built around recent Intel chipsets carry an on-board audio DSP — a small dedicated processor — driven by the Sound Open Firmware (SOF) project. For that DSP to do anything, the kernel loads a **topology** at boot: a description of the DSP's internal layout, the pipelines and mixers and routes the firmware should set up. The topology is not code the DSP runs; it is the wiring diagram the driver hands it, and it must match the firmware the host actually has, because a topology written for one firmware revision describes pipelines the next revision does not have.

This is not a sound system in the sense of the other pages — there is no client library, no protocol, no server. It is a data tree sitting underneath ALSA on the specific hardware that needs it, in the same category as the card profiles ALSA already reads but tied to the machine's firmware rather than to any application.

## The problem for a sandbox

If the topology the DSP loads inside the sandbox does not match the host's firmware, the audio path on these machines does not come up correctly. The topology must therefore be the host's own, current copy — and since it tracks the firmware, it cannot be bundled ahead of time or carried from another machine. At the same time, the overwhelming majority of machines have no such DSP, so whatever FlatCapsule does here has to treat "this tree does not exist" as the ordinary case, not as a failure.

## How FlatCapsule handles it

Only one [mechanism](index.md#the-four-mechanisms) applies: **mirror**. FlatCapsule reproduces the host's SOF topology tree as symlinks pointing back at the host through the consumer's mount location, exactly as it mirrors ALSA's and PipeWire's data — so the sandbox sees the host's real, current topology and nothing is copied or version-pinned. The host keeps this tree in one of two places depending on whether its system directories are merged, so both candidate locations are considered and the first that exists is used.

On a machine with no audio DSP — most machines — neither location exists, and that is reported as nothing to mirror rather than treated as a fault. The result is that the firmware step costs nothing and changes nothing on the common machine, and silently does the one thing that matters on the machine that needs it.

--8<-- "_glossary.md"
