# Little Commando

Terminal synthesizer and MIDI monitor for [Little Weirdo](https://github.com/littleweirdo-studio/little-weirdo).
The bundled waveforms, samples and patches are embedded in the binary.

## Install and run

```bash
cargo install little-commando
little-commando
```

From a repository checkout, run `cargo run -p little-commando`.

The app needs an audio output device. MIDI input is optional; use the **DEVICES** tab
to choose audio and MIDI devices.

![Little Commando terminal UI](https://raw.githubusercontent.com/littleweirdo-studio/little-weirdo/main/terminal_example.png)

## Controls

- `Tab`: switch between FM, voices, effects, envelope, routing, mixer, live audio,
  devices and patches.
- `Up` / `Down`: select a parameter.
- `Left` / `Right`: change the selected value.
- `1`–`8`: play notes; `+` / `-`: shift the keyboard octave.
- `s`: save the current patch as JSON.
- `q` / `Esc`: quit.

In **ADD/SUB VOICE**, select the synth mode and an edit layer. Mono has eight layers per
note, Bi has four, Quad has two, and Octo has one. Choose **All** to edit every layer
together. The layer selector is shared with **ENVELOPE**. `mixed` means the selected
layers have different values; editing a mixed value sets the whole selection. **Reverse**
inverts the selected envelopes while keeping idle layers silent. **Curve** selects linear
or logarithmic attack, decay and release. Changing the mode stops active notes.

FM fixes the mode to Quad and uses its own waveform controls. Sample patches, including
SoundFont-derived patches, disable oscillator-only controls; their mode, envelopes and
gain remain editable. In **EFFECTS**, Bitcrunch has an enable switch, a quantization step
and a sample-hold interval.

## Saved patches

Patches are saved as JSON in the platform user data directory:

- Linux: `$XDG_DATA_HOME/little-commando/patches` or `~/.local/share/little-commando/patches`
- macOS: `~/Library/Application Support/little-commando/patches`
- Windows: `%APPDATA%\little-commando\patches`

Set `LITTLE_COMMANDO_PATCH_DIR` to save somewhere else. The full saved path is shown in
the status bar.

## Licensing

The application code and project-owned audio assets are MIT licensed. Bundled
SoundFont-derived samples and patches are GPLv2; the AKWF waveforms are CC0 1.0. See
[THIRD_PARTY_NOTICES.md](https://github.com/littleweirdo-studio/little-weirdo/blob/main/little-commando/THIRD_PARTY_NOTICES.md)
for details.
