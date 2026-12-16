```
 ⡇ ⡇⢹⠁⢹⠁⡇ ⣏⡉ ⡇⢸⣏⡉⡇⣏⡱⡏⢱⡎⢱
 ⠧⠤⠇⠸ ⠸ ⠧⠤⠧⠤ ⠟⠻⠧⠤⠇⠇⠱⠧⠜⠣⠜
```
![GitHub Actions Workflow Status](https://img.shields.io/github/actions/workflow/status/hi-squeaky-things/little-weirdo/rust.yml?branch=main)
![GitHub License](https://img.shields.io/github/license/hi-squeaky-things/little-weirdo)
![Deps.rs Crate Dependencies (specific version)](https://img.shields.io/deps-rs/little_weirdo/0.1.5)
![docs.rs (with version)](https://img.shields.io/docsrs/little_weirdo/0.1.5?style=flat)

A Rust #no-std optimized wave table synthesizer for embedded devices.

Our first project is launching soon using the LttL Weirdo: our LttL Squeaky Machine! Put yourself on the list to get notified when we are ready to ship. 
We are iteration on revision 3.0. Soon to be released.

[Join the waitinglist](https://www.hi-squeaky-things.nl/waiting-list)

<img src="https://www.hi-squeaky-things.nl/web/image/1400-5c54f567/Jouw%20alineatekst%20%281%29.webp" width="300">

[See Little Squeaky Machine Hardware!](https://github.com/hi-squeaky-things/little-squeaky-machine-hardware)

> [!CAUTION]
> This project is actively being developed with frequent breaking changes. APIs may shift, features are incomplete, and stability is not guaranteed. Use at your own risk and expect regular updates that might require code adjustments. Have fun!

> [!IMPORTANT]
> **Hi Squeaky Things** can happen at any time. _Little Weirdo_ is ready to squeak, squuuueak, squeeeeeaak, squeaaaaaaaaak!

## Features

- ✅ `no_std` library optimized for embedded devices
- ✅ Lightweight and efficient (no floating point calculations)
- ✅ WAVEFORM (table) based additive/subtractive and granular (sort-of) synthesizer.
- ✅ SAMPLER (sound-font-a-like) patches, playable by the same synth as the oscillator patches
- ✅ Customizable patches
- ✅ Real-time audio processing (distortion/overdrive, filter, delay, bit-crunch, lfo, ring-modulation)
- ✅ Modular architecture for easy extension

## Installation

Add the library to your project:

```bash
cargo add little_weirdo
```
## Test the sounds

Just run the [Little Commando](little-commando/) terminal application with `cargo run -p little-commando`!

In **ADD/SUB VOICE**, select the synth mode and an edit layer with the arrow keys.
Mono has eight layers per note, Bi has four, Quad has two, and Octo has one.
Choose **All** to edit every layer together. Voice gain is in **ADD/SUB VOICE**;
the same layer selector is also available in **ENVELOPE**. The selection is
shared between both screens. `mixed` means the selected voices have different
values. Editing a mixed value sets it for the entire selection. The **Reverse**
toggle inverts the selected envelopes while keeping idle voices silent. **Curve**
selects linear or logarithmic attack, decay and release for each layer. The
integer-only envelope chart previews the first voice when values differ and
shows the ideal shape; the synth smooths reverse-envelope note edges. Changing
the mode stops active notes.

Envelope curves use fixed-point integer arithmetic; existing patches default to
linear. Use `Patch::from_postcard` to load older Postcard patches, which may not
be accepted by direct `postcard::from_bytes::<Patch>` after format extensions.
Code constructing `Patch` with a struct literal must include the new
`logarithmic_envelopes` bitmask (zero selects linear for all envelopes).

FM fixes the mode to Quad and uses its own waveform controls. Sample-based
patches, including SoundFont-derived patches, disable oscillator-only controls;
their mode, envelopes and gain remain editable. Press `s` to save a patch.
In **EFFECTS**, Bitcrunch has an enable switch, a quantization step (doubled or
halved with the arrow keys) and a sample-hold interval in samples.

![](terminal_example.png)


## Quick Start

Here's a basic example to get you started:

``` rust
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
    // Create a collection of waveforms and load them from files.
    let mut oscillator_waveforms = BoxedWaveforms::new();
    for id in 0..10 {
        let filename = format!("examples/soundbank/synth/waveforms/src/{:03}_sample.raw", id);
        let contents = fs::read(filename).unwrap();
        oscillator_waveforms.add(BoxedWaveform::new(&contents));
    }
    let oscillator_waveforms_on_heap = Arc::new(oscillator_waveforms);

    // Load a synth patch into the boxed patch collection used by the library.
    let mut patches = BoxedPatches::new();
    let patch_data = fs::read("examples/soundbank/synth/patches/original/bass.json").unwrap();
    let patch = serde_json::from_slice(&patch_data).unwrap();
    patches.add(BoxedPatch::new(patch));
    let patches = Arc::new(patches);

    // Create a new synthesizer instance with the patch index and wavetable set.
    let mut synth: synth::Synth = synth::Synth::new(
        SAMPLE_RATE,
        0,
        patches,
        Arc::clone(&oscillator_waveforms_on_heap),
    );

    // Trigger a note.
    synth.note_on(60, 100);

    for _ in 0..400 {
        let sample: [i16; 2] = synth.clock_and_output();
        println!("sample = {:?}", sample);
    }
}
```

## Examples

- **[Little Commando](little-commando/)**: Terminal synthesizer and MIDI monitor (`cargo run -p little-commando`).
- **[Little Weirdo Patch Tester](examples/little_weirdo_patch_tester.rs)**: Play with patches for Little Weirdo.
- **[Little Weirdo Generate Soundbank](examples/little_weirdo_generate_soundbanks.rs)**: Generate your own Soundbank using Wavetable samples from AKWF.

## Performance

The performance tests on real embedded hardware can be found here [Little Weirdo ESP32](https://github.com/hi-squeaky-things/little-weirdo-esp32)

The internal filter's coefficient cache is disabled by default. To enable it,
call `synth.set_filter_cache_capacity(128)?` after constructing a synth; pass
`0` to disable it again. Standalone filters expose
`set_coefficient_cache_capacity`. Resizing allocates and clears the cache, so
do it outside the audio callback. Allocation failure is returned to the caller
without changing the existing cache. Cache entries are keyed by both cutoff
and resonance; filter state and patch formats are unchanged. Cache performance
and memory costs depend on the target and workload; see
[filter benchmarks](benches/PERFORMANCE.md). The coefficient cache applies to
the state-variable filter types, not the shelf filters.

## Patches

Patches can be fully programmed in Rust or loaded using JSON (Testing) or Postcard (Embedded Devices). 
Filter choices include `LowShelf` and `HighShelf`. For these kinds the existing
`resonance` field is interpreted as shelf gain, from -12 dB to +12 dB in 1 dB
steps; `shelf_gain_control` and `shelf_gain_db` convert between the stored value
and decibels. Switching kinds reinterprets the same value, so gain and
resonance are not stored separately. Both slope choices use cascaded
first-order sections and preserve the selected total shelf gain. Existing
patches remain readable; older software cannot read the new filter kinds.

The internal and external filters have independent settings and can be enabled
together. `external_filter` selects which filter the controls edit; the host
must configure the external filter itself. The routed filter LFO modulates both
enabled filters; `lfo_to_filter_amount` scales a symmetric cutoff sweep around
the configured cutoff from 0 to 100% (default 100), and
`SynthControl::lfo_filter_cutoff` reports the current cutoff for the host. Legacy
patches keep full depth and their selected filter, leaving the other disabled.
Use `Patch::from_postcard` to read current and older patches.
Little Commando can edit both settings, but its audio has no external codec.
- [synth patches](examples/soundbank/synth/patches/original/) for examples.
- Sample patches (`sampler_*.json`) live in the same folder. A patch selects its
  sound with `source`: `"Oscillators"` (default) or `{"Samples": {...}}`
  (`sample_id`, `is_drums`, `loop_start`, `loop_end`, `one_shot`, `base_key`).
  One synth plays both kinds; create it with `Synth::with_samples` and the
  sample set. Loading a patch returns `Result<(), PatchError>`, switching
  between oscillator and sample patches stops active notes, and sample patches
  reject FM and oscillator-only controls (they return `false`). SoundFont files
  and key zones are not supported. Patches saved before `source` existed still
  load through `Patch::from_postcard`.
- The former `wavetable::WavetableSynth` was removed; use `Synth::with_samples`
  with the converted `sampler_*` patches instead.

## Documentation

- [API Documentation](https://docs.rs/little_weirdo/latest/little_weirdo/)

## Contributing

Contributions are welcome! Please open an issue or submit a pull request.

## License

This project is licensed under the [MIT License](LICENSE).


