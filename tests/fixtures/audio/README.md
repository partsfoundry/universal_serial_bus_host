# Audio fixtures

Two audio functions, one per version of the USB Audio Device Class: one read from a device, one
transcribed from a published enumeration. `tests/audio.rs` reads each and checks what
`find_audio_function` answers.

## UAC 1: a Logitech microphone, `046d:0ab7`

The configuration is `../046d-0ab7/configuration.bin`, the same bytes the 2026-12-09 bench session
read from the device and that `tests/real_devices.rs` replays. It is a UAC 1 function with four
interfaces: the audio control interface, two audio streaming interfaces, and a human interface
device for the microphone's mute button. The microphone's terminals, feature units, mixer and
extension unit are all in the control interface, and each streaming interface offers two formats.

## UAC 2: a Thesycon/SMSL M500 DAC, `152a:85dd`

`152a-85dd/configuration.bin` is the first configuration of the SMSL M500 DAC, as the vendor's
USB Device Tree Viewer enumerated it and the published enumeration text records it. The device
offers two configurations; the fixture holds the first, which is the one a host selects.

The bytes were rebuilt from that text field by field and checked against its total length of 291
bytes (0x123). The function is a UAC 2 audio function under an interface association: a control
interface with a clock source and a clock selector, and one streaming interface whose three
alternate settings carry 32-bit, 24-bit and raw 32-bit formats over one isochronous data endpoint
and one feedback endpoint each. The configuration also holds a device firmware upgrade interface
and a human interface device; neither belongs to the audio function, and the interface association
is what keeps them out.

`device.bin` is the device descriptor from the same enumeration text. There is no
`linux-descriptors.bin` for this device: it was not read by Linux in the bench session, so the
directory stays out of the `vid-pid` set `tests/real_devices.rs` walks.

Source: the M500 section of "Why USB Audio cable matters", at
<https://aa-audio.com.my/why-usb-audio-cable-matters>, read 2026-12-11 (UTC).
