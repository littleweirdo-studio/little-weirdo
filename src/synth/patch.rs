//! Patch to config the sounds
extern crate alloc;
use alloc::string::String;

use crate::effects::{delay::DelayConfiguration, flanger::FlangerConfiguration};

use super::effects::bitcrunch::BitcrunchConfiguration;
use super::sample_voice::{BoxedSamples, SampleConfigError, SampleVoiceConfig};
use super::{
    effects::{filter::FilterConfig, overdrive::OverdriveConfiguration},
    envelope::EnvelopConfiguration,
    mixer::MixerConfiguration,
    router::RoutingConfiguration,
    waveform_oscillator::{WaveformLFOConfig, WaveformOscillatorConfig},
    AMOUNT_OF_VOICES,
};
use serde::Deserialize;
use serde::Serialize;

#[derive(Copy, Clone, Serialize, Deserialize, Debug)]
pub struct FmConfiguration {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_modulator_waveform")]
    pub modulator_waveform: u8,
    #[serde(default = "default_modulator_ratio")]
    pub modulator_ratio: u8,
    #[serde(default = "default_modulation_depth_hz")]
    pub modulation_depth_hz: u16,
    #[serde(default = "default_carrier_waveform")]
    pub carrier_waveform: u8,
}

impl Default for FmConfiguration {
    fn default() -> Self {
        Self {
            enabled: false,
            carrier_waveform: default_carrier_waveform(),
            modulator_waveform: default_modulator_waveform(),
            modulator_ratio: default_modulator_ratio(),
            modulation_depth_hz: default_modulation_depth_hz(),
        }
    }
}

fn default_carrier_waveform() -> u8 {
    0
}

fn default_modulator_waveform() -> u8 {
    0
}

fn default_modulator_ratio() -> u8 {
    1
}

fn default_modulation_depth_hz() -> u16 {
    100
}

#[derive(Copy, Clone, PartialEq, Serialize, Deserialize, Debug)]
pub enum SynthMode {
    Mono = 1,
    BiPoly = 2,
    QuadPoly = 4,
    OctoPoly = 8,
}

impl SynthMode {
    pub fn voices_per_note(self) -> usize {
        match self {
            SynthMode::Mono => 8,
            SynthMode::BiPoly => 4,
            SynthMode::QuadPoly => 2,
            SynthMode::OctoPoly => 1,
        }
    }

    pub fn max_active_notes(self) -> usize {
        AMOUNT_OF_VOICES / self.voices_per_note()
    }
}

/// Where a patch gets its raw voice audio from.
///
/// Everything after the voices (envelopes, mixer, filters, effects) is shared.
/// Oscillator-only features (FM, glide, grains, noise, detune and the pitch
/// LFO) have no effect on sampled patches.
#[derive(Copy, Clone, PartialEq, Eq, Serialize, Deserialize, Debug, Default)]
pub enum SoundSource {
    /// Waveform oscillators configured by `voices`.
    #[default]
    Oscillators,
    /// PCM sample playback; `voices` are kept but not played.
    Samples(SampleVoiceConfig),
}

/// Reasons a patch cannot be loaded.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum PatchError {
    /// The patch index is not in the patch bank.
    UnknownPatch(u8),
    /// FM synthesis only works with oscillators.
    FmWithSamples,
    /// The sample source cannot be played with the available samples.
    Sample(SampleConfigError),
}

impl From<SampleConfigError> for PatchError {
    fn from(error: SampleConfigError) -> Self {
        Self::Sample(error)
    }
}

#[derive(Copy, Clone, Serialize, Deserialize, Debug)]
pub struct SynthConfiguration {
    pub mode: SynthMode,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Patch {
    pub name: String,
    pub voices: [WaveformOscillatorConfig; AMOUNT_OF_VOICES],
    pub envelops: [EnvelopConfiguration; AMOUNT_OF_VOICES],
    pub lfos: [WaveformLFOConfig; AMOUNT_OF_VOICES / 2],
    pub filter_config: FilterConfig,
    pub mixer_config: MixerConfiguration,
    pub overdrive_config: OverdriveConfiguration,
    pub bitcrunch_config: BitcrunchConfiguration,
    pub delay_config: DelayConfiguration,
    pub routering_config: RoutingConfiguration,
    pub synth_config: SynthConfiguration,
    #[serde(default)]
    pub flanger_config: FlangerConfiguration,
    #[serde(default)]
    pub fm_config: FmConfiguration,
    /// Select which filter is edited by the controls.
    #[serde(default)]
    pub external_filter: bool,
    /// Digital output gain as a percentage; 100 is unity.
    #[serde(default = "default_digital_gain")]
    pub digital_gain: u16,
    /// External filter settings. Missing in legacy patches that used one filter.
    #[serde(default)]
    pub external_filter_config: Option<FilterConfig>,
    /// Bit mask of envelopes with inverted ADSR output.
    #[serde(default)]
    pub reversed_envelopes: u8,
    /// Oscillators (default) or sample playback.
    #[serde(default)]
    pub source: SoundSource,
}

#[derive(Deserialize)]
struct LegacyPatch {
    name: String,
    voices: [WaveformOscillatorConfig; AMOUNT_OF_VOICES],
    envelops: [EnvelopConfiguration; AMOUNT_OF_VOICES],
    lfos: [WaveformLFOConfig; AMOUNT_OF_VOICES / 2],
    filter_config: FilterConfig,
    mixer_config: MixerConfiguration,
    overdrive_config: OverdriveConfiguration,
    bitcrunch_config: BitcrunchConfiguration,
    delay_config: DelayConfiguration,
    routering_config: RoutingConfiguration,
    synth_config: SynthConfiguration,
    flanger_config: FlangerConfiguration,
    fm_config: FmConfiguration,
    external_filter: bool,
    digital_gain: u16,
    external_filter_config: Option<FilterConfig>,
}

impl From<LegacyPatch> for Patch {
    fn from(patch: LegacyPatch) -> Self {
        Self {
            name: patch.name,
            voices: patch.voices,
            envelops: patch.envelops,
            lfos: patch.lfos,
            filter_config: patch.filter_config,
            mixer_config: patch.mixer_config,
            overdrive_config: patch.overdrive_config,
            bitcrunch_config: patch.bitcrunch_config,
            delay_config: patch.delay_config,
            routering_config: patch.routering_config,
            synth_config: patch.synth_config,
            flanger_config: patch.flanger_config,
            fm_config: patch.fm_config,
            external_filter: patch.external_filter,
            digital_gain: patch.digital_gain,
            external_filter_config: patch.external_filter_config,
            reversed_envelopes: 0,
            source: SoundSource::Oscillators,
        }
    }
}

fn default_digital_gain() -> u16 {
    100
}

impl Patch {
    /// Checks that the patch can be played with the given sample collection.
    pub fn validate(&self, samples: &BoxedSamples) -> Result<(), PatchError> {
        if let SoundSource::Samples(config) = self.source {
            if self.fm_config.enabled {
                return Err(PatchError::FmWithSamples);
            }
            config.validate(samples)?;
        }
        Ok(())
    }

    /// Return independent internal and external settings, preserving legacy routing.
    pub fn filter_configs(&self) -> (FilterConfig, FilterConfig) {
        if let Some(external) = self.external_filter_config {
            return (self.filter_config, external);
        }
        let mut inactive = self.filter_config;
        inactive.enabled = false;
        if self.external_filter {
            (inactive, self.filter_config)
        } else {
            (self.filter_config, inactive)
        }
    }

    /// Convert legacy single-filter settings to independent settings.
    pub fn normalize_filter_configs(&mut self) {
        let (internal, external) = self.filter_configs();
        self.filter_config = internal;
        self.external_filter_config = Some(external);
    }

    /// Decode a Postcard patch, accepting older patches without trailing fields.
    pub fn from_postcard(bytes: &[u8]) -> Result<Self, postcard::Error> {
        match postcard::from_bytes(bytes) {
            Err(error @ postcard::Error::DeserializeUnexpectedEnd) => {
                // Patches written before sample sources end at `reversed_envelopes`;
                // the oscillator source is variant zero.
                let mut with_source = alloc::vec::Vec::with_capacity(bytes.len() + 1);
                with_source.extend_from_slice(bytes);
                with_source.push(0);
                if let Ok(patch) = postcard::from_bytes::<Self>(&with_source) {
                    return Ok(patch);
                }
                for (suffix, require_no_external, require_default_gain, require_internal) in [
                    (&[][..], false, false, false),
                    (&[0][..], true, false, false),
                    (&[100, 0][..], true, true, false),
                    (&[0, 100, 0][..], true, true, true),
                ] {
                    let mut legacy = alloc::vec::Vec::with_capacity(bytes.len() + suffix.len());
                    legacy.extend_from_slice(bytes);
                    legacy.extend_from_slice(suffix);
                    if let Ok((patch, [])) = postcard::take_from_bytes::<LegacyPatch>(&legacy) {
                        if (!require_no_external || patch.external_filter_config.is_none())
                            && (!require_default_gain
                                || patch.digital_gain == default_digital_gain())
                            && (!require_internal || !patch.external_filter)
                        {
                            return Ok(patch.into());
                        }
                    }
                }
                Err(error)
            }
            result => result,
        }
    }
}
