# Changelog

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
