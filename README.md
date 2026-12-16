```
 ⡇ ⡇⢹⠁⢹⠁⡇ ⣏⡉ ⡇⢸⣏⡉⡇⣏⡱⡏⢱⡎⢱
 ⠧⠤⠇⠸ ⠸ ⠧⠤⠧⠤ ⠟⠻⠧⠤⠇⠇⠱⠧⠜⠣⠜
```

[![CI](https://img.shields.io/github/actions/workflow/status/littleweirdo-studio/little-weirdo/rust.yml?branch=main)](https://github.com/littleweirdo-studio/little-weirdo/actions/workflows/rust.yml)
[![crates.io](https://img.shields.io/crates/v/little_weirdo)](https://crates.io/crates/little_weirdo)
[![docs.rs](https://img.shields.io/docsrs/little_weirdo)](https://docs.rs/little_weirdo)
[![License](https://img.shields.io/github/license/littleweirdo-studio/little-weirdo)](https://github.com/littleweirdo-studio/little-weirdo/blob/main/LICENSE)

A `no_std` wavetable and sample synthesizer library for embedded devices.

> Little Weirdo is pre-1.0. APIs and the Postcard patch format may change in minor
> releases. Load saved Postcard patches with `Patch::from_postcard` to support older
> patch layouts.

## Features

- `no_std` library with integer-only DSP
- Wavetable oscillators with additive, subtractive and granular-style waveforms
- Sample playback, including looping, pitched samples and one-shot drum patches
- Two-operator FM synthesis
- Overdrive, bitcrunch, delay, flanger, and low/high/band/notch/shelf filters
- Reversed and logarithmic envelope curves, LFO routing, mixer and voice controls
- JSON patches for development and compact Postcard patches for embedded targets
- Live parameter control through `SynthControl`

## Installation

```bash
cargo add little_weirdo
```

## Quick start

```rust
use little_weirdo::synth::{
    self,
    data::{
        patches::{BoxedPatch, BoxedPatches},
        waveforms::{BoxedWaveform, BoxedWaveforms},
    },
};
use std::{fs, sync::Arc};

const SAMPLE_RATE: u16 = 44_100;

fn main() {
    let mut waveforms = BoxedWaveforms::new();
    for id in 0..10 {
        let filename = format!("examples/soundbank/synth/waveforms/src/{id:03}_sample.raw");
        waveforms.add(BoxedWaveform::new(&fs::read(filename).unwrap()));
    }

    let mut patches = BoxedPatches::new();
    let patch_data = fs::read("examples/soundbank/synth/patches/original/bass.json").unwrap();
    let patch = serde_json::from_slice(&patch_data).unwrap();
    patches.add(BoxedPatch::new(patch));

    let mut synth = synth::Synth::new(
        SAMPLE_RATE,
        0,
        Arc::new(patches),
        Arc::new(waveforms),
    );

    synth.note_on(60, 100);
    for _ in 0..400 {
        let sample: [i16; 2] = synth.clock_and_output();
        println!("sample = {sample:?}");
    }
}
```

The snippet uses the example soundbank and needs `serde_json` in your project. A
complete runnable version is in
[examples/little_weirdo_example.rs](https://github.com/littleweirdo-studio/little-weirdo/blob/main/examples/little_weirdo_example.rs):
`cargo run --example little_weirdo_example`.

## Little Commando

[Little Commando](https://github.com/littleweirdo-studio/little-weirdo/blob/main/little-commando/README.md)
is a terminal synthesizer and MIDI monitor for playing and editing patches. Download a
prebuilt executable from [GitHub Releases](https://github.com/littleweirdo-studio/little-weirdo/releases)
or install it with Cargo:

```bash
cargo install little-commando
little-commando
```

From a repository checkout, use `cargo run -p little-commando` instead.

![Little Commando terminal UI](https://raw.githubusercontent.com/littleweirdo-studio/little-weirdo/main/terminal_example.png)

## Examples

- [little_weirdo_example.rs](https://github.com/littleweirdo-studio/little-weirdo/blob/main/examples/little_weirdo_example.rs) — load waveforms and a patch, then render audio.
- [little_weirdo_patch_tester.rs](https://github.com/littleweirdo-studio/little-weirdo/blob/main/examples/little_weirdo_patch_tester.rs) — render bundled patches to WAV files and check for clipping.
- [little_weirdo_json_to_postcard.rs](https://github.com/littleweirdo-studio/little-weirdo/blob/main/examples/little_weirdo_json_to_postcard.rs) — convert JSON patches to Postcard.
- [little_weirdo_generate_soundbanks.rs](https://github.com/littleweirdo-studio/little-weirdo/blob/main/examples/little_weirdo_generate_soundbanks.rs) — convert WAV waveforms and samples to raw soundbank files.

## Patches

Patches describe voices, envelopes, LFOs, filters, effects, mixer and routing. Use JSON
for development and Postcard for embedded targets. Load patches from current or older
formats with `Patch::from_postcard`; direct `postcard::from_bytes::<Patch>` is only safe
for patches written by the same format version.

- [Patch format](https://github.com/littleweirdo-studio/little-weirdo/blob/main/docs/patch.adoc)
- [Example patches](https://github.com/littleweirdo-studio/little-weirdo/blob/main/examples/soundbank/synth/patches/original)
- [Patch schema](https://github.com/littleweirdo-studio/little-weirdo/blob/main/examples/soundbank/synth/patches/original/schema/lw_patch.json)

## Performance

Embedded measurements are available in
[Little Weirdo ESP32](https://github.com/hi-squeaky-things/little-weirdo-esp32). Host
benchmarks and filter coefficient cache notes are in
[benches/PERFORMANCE.md](https://github.com/littleweirdo-studio/little-weirdo/blob/main/benches/PERFORMANCE.md).

## License

Library code and project-owned example audio assets are licensed under the
[MIT License](LICENSE). Bundled AKWF waveforms are CC0 1.0. SoundFont-derived assets in
Little Commando are GPLv2; see
[THIRD_PARTY_NOTICES.md](https://github.com/littleweirdo-studio/little-weirdo/blob/main/THIRD_PARTY_NOTICES.md)
and the [Little Commando notices](https://github.com/littleweirdo-studio/little-weirdo/blob/main/little-commando/THIRD_PARTY_NOTICES.md)
for details.
