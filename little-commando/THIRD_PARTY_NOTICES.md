# Third-party notices

The Little Commando application code is licensed under the MIT License (see
`LICENSE-MIT`). The package also bundles audio assets under the terms below.

## TimGM6mb SoundFont and derived assets

- Files: `soundfont/TimGM6mb.sf2`, the SoundFont-derived patches
  `soundbank/synth/patches/sf_*.json`, and the converted samples
  `soundbank/synth/samples/016_sample.raw` through `023_sample.raw`.
- `TimGM6mb.sf2` is by Tim Brechbill and is distributed under the GNU General
  Public License version 2. See `LICENSE-GPL-2.0.txt`.
- The `sf_*.json` patches and `016..023` samples were generated from
  `TimGM6mb.sf2` by `soundfont/sf2_to_patches.py` and are distributed under
  the same GPLv2 terms.

## Bundled example waveforms and samples

- AKWF single-cycle waveforms from `00_AKWF_sin.wav` through
  `09_AKWF_overtone_0001.wav` and `AKWF_granular_0001.wav` through
  `AKWF_granular_0044.wav` were created by Kristoffer Ekstrand /
  Adventure Kid and are dedicated to the public domain under CC0 1.0.
  Source: <https://github.com/KristofferKarlAxelEkstrand/AKWF-FREE>.
- The source pack, attribution and license for the remaining bundled
  waveforms (`CONTRA_BASS`, `HST_SLAP_BASS`) and the example samples are not
  yet documented in this repository. Do not redistribute these files until
  that information is confirmed. The original filenames are listed in the
  repository's `examples/soundbank/` README tables.
