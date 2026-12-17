# Little Commando

Little Commando is a terminal synthesizer and MIDI monitor for
[Little Weirdo](https://github.com/littleweirdo-studio/little-weirdo).
The bundled waveforms, samples and patches are embedded in the binary.

![Little Commando running in a terminal](https://raw.githubusercontent.com/littleweirdo-studio/little-weirdo/main/terminal_example.png)

## Install and run

### Download a prebuilt executable

Download the archive for your system and `SHA256SUMS.txt` from
[GitHub Releases](https://github.com/littleweirdo-studio/little-weirdo/releases):

| System | Archive target |
| --- | --- |
| Linux x86-64 | `x86_64-unknown-linux-gnu` |
| Linux ARM64 | `aarch64-unknown-linux-gnu` |
| macOS Intel | `x86_64-apple-darwin` |
| macOS Apple Silicon | `aarch64-apple-darwin` |
| Windows x86-64 | `x86_64-pc-windows-msvc` |

Compare the archive's SHA-256 hash with its entry in `SHA256SUMS.txt` before extracting
it. On Linux and macOS, run `shasum -a 256 <archive>`; on Windows PowerShell, run
`Get-FileHash <archive> -Algorithm SHA256`. Extract the archive and run
`./little-commando` from the extracted directory (or `.\little-commando.exe` in
PowerShell). The application requires an interactive terminal and an audio output
device. MIDI input is optional; use the **DEVICES** tab to choose audio and MIDI devices.

Linux binaries are built on Ubuntu 24.04 and require glibc 2.39 or newer and the ALSA
runtime library (for example, `libasound2t64` on Ubuntu 24.04). Audio must be configured
on the host. macOS binaries are built on macOS 15; Windows binaries use the MSVC runtime.
The macOS and Windows executables are unsigned and may trigger security warnings.

### Install with Cargo

```bash
cargo install little-commando
little-commando
```

To run from a repository checkout or prepare a release, see
[Development and releases](DEVELOPMENT.md).

## Controls

- `Tab`: switch between FM, voices, effects, envelope, routing, mixer, live audio,
  devices and patches.
- `Up` / `Down`: select a parameter.
- `Left` / `Right`: change the selected value.
- `1`–`8`: play or toggle notes; `+` / `-`: shift the keyboard octave.
- `m`: switch between Hold and Toggle note modes when key-up events are supported.
- `s`: save the current patch as JSON.
- `q` / `Esc`: quit.

Terminals that report key releases start in Hold mode. Press `m` to switch to Toggle mode,
where a second press stops the note. Terminals without key-release support start in Toggle
mode. Tap note keys in Toggle mode; legacy terminals may repeat a key while it is held.

In `ADD/SUB VOICE`, select the synth mode and an edit layer. Mono has eight layers per
note, Bi has four, Quad has two, and Octo has one. Choose `All` to edit every layer
together. The layer selector is shared with `ENVELOPE`. `mixed` means the selected
layers have different values; editing a mixed value sets the whole selection. `Reverse`
inverts the selected envelopes while keeping idle layers silent. `Curve` selects linear
or logarithmic attack, decay and release. Changing the mode stops active notes.

FM fixes the mode to Quad and uses its own waveform controls. Sample patches, including
SoundFont-derived patches, disable oscillator-only controls; their mode, envelopes and
gain remain editable. In `EFFECTS`, Bitcrunch has an enable switch, a quantization step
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
