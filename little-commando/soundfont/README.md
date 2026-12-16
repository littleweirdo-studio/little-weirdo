# SoundFont patches

`sf2_to_patches.py` converts General MIDI presets from `TimGM6mb.sf2` into Little Weirdo
sample patches (`sf_*.json` in `../soundbank/synth/patches`) and appends their samples
(`016..023_sample.raw`) to `../soundbank/synth/samples`.

- One sample per patch: the zone covering middle C. Key zones, velocity layers, stereo,
  filters, tuning corrections and modulators are ignored.
- Samples are resampled to 44.1 kHz mono; root key, loop points and the volume envelope
  (attack, decay, sustain, release) are kept.
- Run `python3 sf2_to_patches.py [first_sample_id]` to regenerate; edit `PRESETS` to pick
  other General MIDI programs.

## License

`TimGM6mb.sf2` is by Tim Brechbill and is distributed under the GNU General Public
License version 2 (`../LICENSE-GPL-2.0.txt`). The generated `sf_*.json` patches and
`016..023_sample.raw` samples are derived from it and are distributed under the same
terms. See `../THIRD_PARTY_NOTICES.md`.
