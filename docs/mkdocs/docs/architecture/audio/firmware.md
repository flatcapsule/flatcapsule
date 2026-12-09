---
tags:
  - architecture
  - audio
  - alsa
---

# Firmware topology (SOF)

## The idea

A handful of machines do not mix audio in the CPU at all. Laptops built around recent Intel chipsets carry an on-board audio DSP, a small dedicated processor, which the Sound Open Firmware (SOF) project drives. For that DSP to do anything, the kernel loads a **topology** at boot. That topology describes the DSP's internal layout plus the pipelines, mixers, and routes the firmware should set up. Topology does not count as code the DSP runs. It provides the wiring diagram that the driver hands the DSP. It must match the firmware the host carries, because a topology written for one firmware revision describes pipelines the next revision lacks.

This does not count as a sound system in the sense of the other pages, since no client library, protocol, or server exists. It provides a data tree underneath ALSA on the specific hardware that needs it, in the same category as the card profiles ALSA already reads, but tied to the machine's firmware rather than to any application.

## The problem for a sandbox

If the topology the DSP loads inside the sandbox does not match the host's firmware, the audio path on these machines fails to start. The host's own current copy provides the sole topology that works. FlatCapsule cannot bundle a topology ahead of time, because it tracks the firmware. FlatCapsule also cannot carry one from another machine. Most machines have no such DSP. For those machines, FlatCapsule has to treat "this tree does not exist" as the ordinary case rather than as a failure.

## How FlatCapsule handles it

One [mechanism](index.md#four-mechanisms) applies: **mirror**. FlatCapsule reproduces the host's SOF topology tree as symlinks that point back at the host through the consumer's mount location, as it does for ALSA's and PipeWire's data. The sandbox then sees the host's real, current topology, and FlatCapsule copies nothing or pins no version. The host keeps this tree in one of two places depending on how its system directories merge, so FlatCapsule tries both candidate locations and uses the first that exists.

On a machine with no audio DSP (most machines), neither location exists, and FlatCapsule reports nothing to mirror rather than a fault. The firmware step costs nothing and changes nothing on the common machine, and does the one thing that matters on the machine that needs it.

<!-- vale off -->
--8<-- "_glossary.md"
<!-- vale on -->
