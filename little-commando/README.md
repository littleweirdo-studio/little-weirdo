# Little Commando

Terminal synthesizer and MIDI monitor for [Little Weirdo](https://github.com/littleweirdo-studio/little-weirdo).
The bundled waveforms, samples and patches are embedded in the binary.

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

### Install from source

```bash
cargo install little-commando
little-commando
```

From a repository checkout, run `cargo run -p little-commando`.

### Publishing a release

1. Update `little-commando/Cargo.toml` to the intended version. If the library version
   changes too, update the root `Cargo.toml` and the exact `little_weirdo` dependency
   version in the application manifest. Update and commit `Cargo.lock` as needed.
2. Merge the changes, including `.github/workflows/release.yml`, into the release commit.
   Run **Release Little Commando** manually from the Actions tab to build and test all
   targets without publishing; inspect the downloadable workflow artifacts.
3. Create and push a new tag matching the application version, for example:
   `git tag v0.1.6` followed by `git push origin v0.1.6`. Existing tags do not trigger
   the workflow retroactively.
4. Check the Actions run and the published release: verify all five archives, their
   checksums, and the link to the exact tagged source. Test the extracted application
   interactively with audio and, where available, MIDI on each supported platform.

The tag-triggered workflow creates a draft until every archive is uploaded, then
publishes it. If publication fails after the draft is created, inspect and remove or
finish that draft before retrying; the workflow will not overwrite an existing release.
ARM64 runners must be available to the repository. Releases with a prerelease version
suffix are marked as prereleases.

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
