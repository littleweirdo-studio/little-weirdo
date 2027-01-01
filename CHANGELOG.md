# Changelog

## Unreleased

### `little_weirdo`

- Made the shelf filters cheaper on 32-bit targets by replacing the overflow-checked
  64-bit multiply with two 32-bit multiplies. The output is unchanged.

## 0.1.7

### `little_weirdo`

- Added external mono input mixing through `Synth::clock_and_output_with_input`, with the
  input sharing the synth effects, output gain and panning.
- Added independent input and synth noise gates (`NoiseGateConfiguration`, patch field
  `noise_gate`), plus `Synth::gate_input`, `Synth::reset_input_gate` and live controls
  through `SynthControl`.
- Added waveform banks for voices, LFOs and FM operators (`waveform_banks` patch field),
  with sparse waveform and sample insertion, banked live controls, bank-aware drum notes
  and validation for missing banked waveforms.
- Added `Synth::set_samples` for loading samples on demand.
- Optimized the filter hot path and added filter benchmark results to
  `benches/PERFORMANCE.md`.

Source compatibility: `Patch` has new `waveform_banks` and `noise_gate` fields; struct
literals must set them or use deserialization. `PatchError` has new
`UnknownBankedWaveform` and `InvalidNoiseGateThreshold` variants. Older software cannot
read patches written with the newer Postcard layout. Use `Patch::from_postcard` instead
of direct `postcard::from_bytes` when loading saved patches.

### `little-commando`

- Updated the `little_weirdo` dependency to 0.1.7.

## 0.1.6

### `little_weirdo`

- Updated the README feature list to cover sample playback, modulation, effects, filters,
  live controls and the step sequencer.

### `little-commando`

- Added terminal-aware Hold and Toggle note input modes for the computer keyboard.
- Added a current CLI screenshot and moved development and release instructions into
  `little-commando/DEVELOPMENT.md`.

## 0.1.5

### `little_weirdo`

- Added unified sample playback through `Synth::with_samples` and sample patches,
  including pitched samples, loops, one-shot drum maps and retrigger fades. The former
  separate wavetable/sampler API is replaced by `Synth`.
- Added two-operator FM configuration and live FM controls.
- Added reversed envelopes, linear/logarithmic envelope curves and the
  `logarithmic_envelopes` patch bitmask.
- Added low-shelf and high-shelf filters, independent internal/external filter settings,
  a shared filter LFO with configurable symmetric depth (`lfo_to_filter_amount`), and an
  optional filter coefficient cache.
- Added Bitcrunch configuration controls, the Flanger effect and digital output gain.
- Added live `SynthControl` access for voices, envelopes, LFO routing, mixer, filters and
  effects, plus patch validation errors.
- Added `Patch::from_postcard` for reading current and older Postcard patch layouts.

Source compatibility: `Patch` has new fields; struct literals must set them or use
`Default`/deserialization. Older software cannot read patches written with the newer
Postcard layout. Use `Patch::from_postcard` instead of direct `postcard::from_bytes` when
loading saved patches.

### `little-commando`

- First crates.io release.
- Bundled soundbank assets are embedded in the binary, so installed copies run outside a
  source checkout. Saved patches go to the platform user data directory by default, or to
  `LITTLE_COMMANDO_PATCH_DIR` when set; the saved path is shown in the status bar.
- Added mode-aware voice/layer editing, reverse and curve envelope controls, Bitcrunch
  controls, mixer/routing pages, live audio display and device selection.
