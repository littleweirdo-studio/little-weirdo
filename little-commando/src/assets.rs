//! Bundled soundbank, patches and the writable directory for saved patches.

use anyhow::Context;
use little_weirdo::synth::data::patches::{BoxedPatch, BoxedPatches};
use little_weirdo::synth::data::waveforms::{BoxedWaveform, BoxedWaveforms};
use little_weirdo::synth::patch::Patch;
use little_weirdo::synth::sample_voice::{BoxedSample, BoxedSamples};
use std::path::PathBuf;

include!(concat!(env!("OUT_DIR"), "/embedded_assets.rs"));

pub(crate) fn waveforms() -> BoxedWaveforms {
    let mut waveforms = BoxedWaveforms::new();
    for (_, bytes) in WAVEFORMS {
        waveforms.add(BoxedWaveform::new(bytes));
    }
    waveforms
}

pub(crate) fn samples() -> BoxedSamples {
    let mut samples = BoxedSamples::new();
    for (_, bytes) in SAMPLES {
        samples.add(BoxedSample::new(bytes.to_vec()));
    }
    samples
}

pub(crate) fn patches() -> anyhow::Result<BoxedPatches> {
    let mut patches = BoxedPatches::new();
    for (name, json) in PATCHES {
        let patch: Patch = serde_json::from_str(json)
            .with_context(|| format!("failed to parse bundled patch {name}"))?;
        patches.add(BoxedPatch::new(patch));
    }
    Ok(patches)
}

/// Directory where the TUI writes saved patches.
///
/// Uses the platform user data directory by default; set
/// `LITTLE_COMMANDO_PATCH_DIR` to choose another location.
pub(crate) fn patch_output_directory() -> PathBuf {
    if let Some(path) =
        std::env::var_os("LITTLE_COMMANDO_PATCH_DIR").filter(|path| !path.is_empty())
    {
        return PathBuf::from(path);
    }
    default_patch_output_directory()
}

fn default_patch_output_directory() -> PathBuf {
    #[cfg(windows)]
    if let Some(appdata) = std::env::var_os("APPDATA").filter(|path| !path.is_empty()) {
        return PathBuf::from(appdata)
            .join("little-commando")
            .join("patches");
    }

    #[cfg(target_os = "macos")]
    if let Some(home) = std::env::var_os("HOME").filter(|path| !path.is_empty()) {
        return PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("little-commando")
            .join("patches");
    }

    if let Some(data_home) = std::env::var_os("XDG_DATA_HOME").filter(|path| !path.is_empty()) {
        return PathBuf::from(data_home)
            .join("little-commando")
            .join("patches");
    }
    if let Some(home) = std::env::var_os("HOME").filter(|path| !path.is_empty()) {
        return PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("little-commando")
            .join("patches");
    }

    PathBuf::from("little-commando-patches")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_assets_are_present_in_filename_order() {
        assert!(!WAVEFORMS.is_empty());
        assert!(!SAMPLES.is_empty());
        assert!(!PATCHES.is_empty());
        assert!(WAVEFORMS.windows(2).all(|pair| pair[0].0 < pair[1].0));
        assert!(SAMPLES.windows(2).all(|pair| pair[0].0 < pair[1].0));
        assert!(PATCHES.windows(2).all(|pair| pair[0].0 < pair[1].0));
        assert!(!waveforms().is_empty());
        assert!(!samples().is_empty());
        assert!(!patches().unwrap().data.is_empty());
        assert!(!patch_output_directory().as_os_str().is_empty());
    }
}
