# The audio class

`universal_serial_bus_host::audio` reads the host side of the Universal Serial Bus (USB) Audio Device Class, versions 1.0
and 2.0. A headset, microphone or speaker offers an audio control interface of class 1 and
subclass 1, and one or more audio streaming interfaces of class 1 and subclass 2. The control
interface holds the function's topology as class-specific descriptors; each streaming interface
offers alternate settings, and every setting above 0 carries one format and the isochronous
endpoints that move it.

## Finding a function

`find_audio_function` walks a configuration and answers an `AudioFunction`:

- It matches the function by the first interface association descriptor (IAD) of class 1, or, for
  a device that sends none, by its audio control interface, of class 1, subclass 1 and protocol 0
  or 0x20 at alternate setting 0, and the streaming interfaces its version 1.0 header collects.
- It reads every terminal and unit of the control interface in the order the device sent them, and
  every streaming interface of the function at alternate setting 1 and above with an isochronous
  endpoint. The data endpoint and the feedback endpoint are both kept. An alternate setting that
  offers only formats other than Type I, pulse-code modulation (PCM), is left out rather than
  refused, as OpenBSD's `uaudio_process_as_format` skips it.
- `AudioFunction::terminals` yields the terminals, `units` every other control descriptor,
  `feature_units` the units whose mute and volume requests the module builds, `clock_sources` and
  `clock_selectors` the version 2.0 clock topology, and `streams` the alternate settings. A stream
  yields its formats and endpoints, and names its data and feedback endpoints. The data endpoint
  is the one with a synchronization type, or the only endpoint; the synch endpoint of version 1.0
  or the feedback endpoint of version 2.0 is another endpoint with none, as OpenBSD's
  `uaudio_process_as_ep` tells them apart. The usage type cannot: version 1.0 reserves its bits.

A parser reads each class-specific descriptor: `AudioControlHeader`, `InputTerminal`,
`OutputTerminal`, `FeatureUnit`, `MixerUnit`, `SelectorUnit`, `ClockSource`, `ClockSelector`,
`StreamingGeneral`, `AudioFormat` and `StreamingEndpointDescriptor`. Each reads the fields its
specification lays out, and each refuses another descriptor type or subtype and a length that does
not hold the descriptor.

## Requests

The module builds the setup packet for each control and carries the data bytes separately, as the
line coding of the serial port does:

- `set_sampling_frequency` and `get_sampling_frequency` take a `SamplingFrequencyTarget`: an
  endpoint in version 1.0, with three bytes, or a clock source `Entity` in version 2.0, with four.
  `SamplingFrequency::to_version_1_bytes` and `SamplingFrequency::to_version_2_bytes` give the data stage.
- `set_mute`, `get_mute`, `set_volume` and `get_volume` address a feature unit `Entity` and
  channel `channel`, where 0 is the master. `mute_value` and `Volume::to_le_bytes` give the data
  stage.
- An `Entity` is a unit, terminal or clock ID and the number of the control interface it lives
  under. A request to one carries the ID in the high byte of `wIndex` and the interface in the
  low byte, as OpenBSD's `uaudio_req` builds it; `AudioFunction::entity` gives one for a
  function's own interface.
- Version 2.0 reads the current value with `CUR` (0x01), its direction in `bmRequestType`, where
  version 1.0 uses `GET_CUR` (0x81). The read functions take the version for that reason.

## Bounds

The crate allocates nothing, so `AudioFunction` holds a fixed number of each descriptor: 24
control descriptors, 8 streaming alternate settings, 4 formats and 2 endpoints per alternate
setting. The module refuses a larger function as `AudioFunctionError::TooManyDescriptors` rather than
truncated. The other refusals are `Descriptor` for a malformed configuration or class descriptor,
`NoAudioFunction` for no control interface, and `NoControlHeader` for a control interface with no
header.

## What the module does not do

The module reads descriptors, and it does not select an alternate setting, open a stream or read a
sample. The module reads a version 1.0 format tag and rate list for a Type I format; version 2.0
takes its rates from the clock source. The function's clock topology comes back to the caller, and
the caller chooses a clock. A feature unit's other controls, such as bass and treble, are the
caller's. A version 1.0 function whose header collects no streaming interface, and that sends no
interface association, treats every later streaming interface of the same version as its own.

## Fixtures

`tests/audio.rs` reads two functions. A Logitech microphone, read from the device in the
2026-12-09 bench session, is the version 1.0 fixture, at `tests/fixtures/046d-0ab7`. A Thesycon
M500 digital-to-analog converter, transcribed from a published enumeration, is the version 2.0
fixture, at `tests/fixtures/audio/152a-85dd`; the fixture's README names the source. It holds no
feature unit or mixer, so those parsers meet version 2.0 bytes only in unit tests. The `universal_serial_bus_host_audio` fuzz
target covers both versions and the function match.
