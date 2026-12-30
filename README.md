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

- `no_std` with integer-only DSP for embedded targets
- Eight oscillator voices allocated across 1, 2, 4, or 8 simultaneous notes
- Wavetable oscillators for additive, subtractive, and granular-style waveforms, with grain sequencing, noise, glide, and pitch detune
- Two-operator FM synthesis
- 16-bit PCM sample playback with pitch tracking, loop points, one-shot playback, note-mapped drum samples, and samples swapped in on demand
- Banked waveform and sample slots for voices, LFOs, FM operators, and drum kits
- Eight ADSR envelopes with reversible output and linear or logarithmic curves; four LFOs route to voice levels, pitch, filter cutoff, and stereo balance
- Overdrive, bitcrunch, delay, and flanger effects, plus low-, high-, band-, notch-, and shelf filters with 12 or 24 dB slopes
- Independent input and synth noise gates, external mono input mixing through the effects chain, per-voice and main output gain, stereo balance, and live parameter control through `SynthControl`
- JSON patches for editing and compact Postcard patches, with backward-compatible loading through `Patch::from_postcard`
- Separate sample-rate-driven 16-step sequencer with 10 note lanes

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

Samples can be swapped at runtime with `Synth::set_samples`; the next `load_patch` rebuilds
the sample players from the new set.

## External input and noise gates

With the `synth` from the quick start, mix a mono input through the effects, output gain
and panning, and optionally gate the stereo input first:

```rust
synth.control().set_noise_gate_settings(
    little_weirdo::effects::noise_gate::NoiseGateConfiguration {
        input_enabled: true,
        synth_enabled: false,
        threshold_db: 48,
    },
);

let gated = synth.gate_input([1_000, -1_000]);
let mono_input = gated[0] / 2 + gated[1] / 2;
let sample: [i16; 2] = synth.clock_and_output_with_input(mono_input);
```

Patches carry the same gate settings in the `noise_gate` field, and `synth_enabled` gates
the voices before the shared effects.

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

- [little_weirdo_example.rs](https://github.com/littleweirdo-studio/little-weirdo/blob/main/examples/little_weirdo_example.rs): load waveforms and a patch, then render audio.
- [little_weirdo_patch_tester.rs](https://github.com/littleweirdo-studio/little-weirdo/blob/main/examples/little_weirdo_patch_tester.rs): render bundled patches to WAV files and check for clipping.
- [little_weirdo_json_to_postcard.rs](https://github.com/littleweirdo-studio/little-weirdo/blob/main/examples/little_weirdo_json_to_postcard.rs): convert JSON patches to Postcard.
- [little_weirdo_generate_soundbanks.rs](https://github.com/littleweirdo-studio/little-weirdo/blob/main/examples/little_weirdo_generate_soundbanks.rs): convert WAV waveforms and samples to raw soundbank files.

## Patches

Patches describe voices, envelopes, LFOs, filters, effects, mixer and routing. Use JSON
for development and Postcard for embedded targets. Load saved Postcard patches with
`Patch::from_postcard`, which accepts current and older layouts; direct
`postcard::from_bytes::<Patch>` only reads the full current layout.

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
