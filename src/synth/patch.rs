//! Patch to config the sounds
extern crate alloc;
use alloc::string::String;

use crate::effects::{delay::DelayConfiguration, flanger::FlangerConfiguration};
use crate::effects::noise_gate::NoiseGateConfiguration;

use super::effects::bitcrunch::BitcrunchConfiguration;
use super::sample_voice::{BoxedSamples, SampleConfigError, SampleVoiceConfig};
use super::{
    data::waveforms::BoxedWaveforms,
    effects::{filter::FilterConfig, overdrive::OverdriveConfiguration},
    envelope::EnvelopConfiguration,
    mixer::MixerConfiguration,
    noise::NoiseKind,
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
    /// A waveform index in the patch is not in the waveform bank.
    UnknownWaveform(u8),
    /// A banked waveform reference is invalid or missing.
    UnknownBankedWaveform { bank: u8, slot: u8 },
    /// A routing value points outside the available voices or LFOs.
    InvalidRouting,
    /// Glide is enabled with a rate of zero, which cannot be stepped.
    InvalidGlideRate,
    /// The overdrive threshold must fit in a signed 16-bit sample.
    InvalidOverdriveThreshold,
    /// The filter LFO depth must be a percentage from 0 to 100.
    InvalidLfoFilterAmount,
    /// Noise-gate threshold must be 0..=90 dB in 3 dB steps.
    InvalidNoiseGateThreshold,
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

#[derive(Clone, Deserialize)]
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
    /// Bit mask of envelopes using the logarithmic phase curve.
    #[serde(default)]
    pub logarithmic_envelopes: u8,
    /// Filter cutoff modulation depth as a percentage of the full LFO sweep.
    #[serde(default = "default_lfo_to_filter_amount")]
    pub lfo_to_filter_amount: u8,
    /// Bank selections for voices, LFOs and FM waveforms.
    #[serde(default)]
    pub waveform_banks: WaveformBanks,
    /// Independent input and synth noise-gate settings.
    #[serde(default)]
    pub noise_gate: NoiseGateConfiguration,
}

/// Waveform banks associated with the slot numbers stored in a patch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaveformBanks {
    pub voices: [u8; AMOUNT_OF_VOICES],
    pub lfos: [u8; AMOUNT_OF_VOICES / 2],
    pub fm_carrier: u8,
    pub fm_modulator: u8,
}

impl Serialize for Patch {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        // Postcard fields are positional: the banks must precede any gate data.
        // Keep the historical short encoding when both extensions are default.
        let gate_present = self.noise_gate != NoiseGateConfiguration::default();
        let banks_present = self.waveform_banks != WaveformBanks::default() || gate_present;
        let mut state = serializer.serialize_struct(
            "Patch",
            20 + usize::from(banks_present) + usize::from(gate_present),
        )?;
        state.serialize_field("name", &self.name)?;
        state.serialize_field("voices", &self.voices)?;
        state.serialize_field("envelops", &self.envelops)?;
        state.serialize_field("lfos", &self.lfos)?;
        state.serialize_field("filter_config", &self.filter_config)?;
        state.serialize_field("mixer_config", &self.mixer_config)?;
        state.serialize_field("overdrive_config", &self.overdrive_config)?;
        state.serialize_field("bitcrunch_config", &self.bitcrunch_config)?;
        state.serialize_field("delay_config", &self.delay_config)?;
        state.serialize_field("routering_config", &self.routering_config)?;
        state.serialize_field("synth_config", &self.synth_config)?;
        state.serialize_field("flanger_config", &self.flanger_config)?;
        state.serialize_field("fm_config", &self.fm_config)?;
        state.serialize_field("external_filter", &self.external_filter)?;
        state.serialize_field("digital_gain", &self.digital_gain)?;
        state.serialize_field("external_filter_config", &self.external_filter_config)?;
        state.serialize_field("reversed_envelopes", &self.reversed_envelopes)?;
        state.serialize_field("source", &self.source)?;
        state.serialize_field("logarithmic_envelopes", &self.logarithmic_envelopes)?;
        state.serialize_field("lfo_to_filter_amount", &self.lfo_to_filter_amount)?;
        if banks_present {
            state.serialize_field("waveform_banks", &self.waveform_banks)?;
        }
        if gate_present {
            state.serialize_field("noise_gate", &self.noise_gate)?;
        }
        state.end()
    }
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

// Postcard encodes nested structs consecutively, allowing the historical
// trailing fields to be decoded without guessing or padding source payloads.
#[derive(Deserialize)]
struct LegacyReversePatch {
    base: LegacyPatch,
    reversed_envelopes: u8,
}

#[derive(Deserialize)]
struct LegacySourcePatch {
    base: LegacyReversePatch,
    source: SoundSource,
}

#[derive(Deserialize)]
struct LegacyLogPatch {
    base: LegacySourcePatch,
    logarithmic_envelopes: u8,
}

#[derive(Deserialize)]
struct LegacyFilterAmountPatch {
    base: LegacyLogPatch,
    lfo_to_filter_amount: u8,
}

#[derive(Deserialize)]
struct LegacyWaveformPatch {
    base: LegacyFilterAmountPatch,
    waveform_banks: WaveformBanks,
}

impl From<LegacyWaveformPatch> for Patch {
    fn from(patch: LegacyWaveformPatch) -> Self {
        let mut current = Self::from(patch.base);
        current.waveform_banks = patch.waveform_banks;
        current
    }
}

impl From<LegacyFilterAmountPatch> for Patch {
    fn from(patch: LegacyFilterAmountPatch) -> Self {
        let mut current = Self::from(patch.base);
        current.lfo_to_filter_amount = patch.lfo_to_filter_amount;
        current
    }
}

impl From<LegacyReversePatch> for Patch {
    fn from(patch: LegacyReversePatch) -> Self {
        let mut current = Self::from(patch.base);
        current.reversed_envelopes = patch.reversed_envelopes;
        current
    }
}

impl From<LegacySourcePatch> for Patch {
    fn from(patch: LegacySourcePatch) -> Self {
        let mut current = Self::from(patch.base);
        current.source = patch.source;
        current
    }
}

impl From<LegacyLogPatch> for Patch {
    fn from(patch: LegacyLogPatch) -> Self {
        let mut current = Self::from(patch.base);
        current.logarithmic_envelopes = patch.logarithmic_envelopes;
        current
    }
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
            logarithmic_envelopes: 0,
            lfo_to_filter_amount: default_lfo_to_filter_amount(),
            waveform_banks: WaveformBanks::default(),
            noise_gate: NoiseGateConfiguration::default(),
        }
    }
}

fn default_digital_gain() -> u16 {
    100
}

fn default_lfo_to_filter_amount() -> u8 {
    100
}

impl Patch {
    /// Checks that the patch can be played with the given samples and waveforms.
    pub fn validate(
        &self,
        samples: &BoxedSamples,
        waveforms: &BoxedWaveforms,
    ) -> Result<(), PatchError> {
        self.validate_routing()?;
        if self.overdrive_config.threshold > i16::MAX as u16 {
            return Err(PatchError::InvalidOverdriveThreshold);
        }
        if self.noise_gate.threshold_db > 90 || self.noise_gate.threshold_db % 3 != 0 {
            return Err(PatchError::InvalidNoiseGateThreshold);
        }
        match self.source {
            SoundSource::Samples(config) => {
                if self.fm_config.enabled {
                    return Err(PatchError::FmWithSamples);
                }
                config.validate(samples)?;
            }
            SoundSource::Oscillators => {
                self.validate_oscillators(waveforms)?;
                for (index, lfo) in self.lfos.iter().enumerate() {
                    Self::validate_waveform_index(
                        self.waveform_banks.lfos[index],
                        lfo.soundbank_index,
                        waveforms,
                    )?;
                }
            }
        }
        Ok(())
    }

    fn validate_routing(&self) -> Result<(), PatchError> {
        let routing = &self.routering_config;
        let lfo_count = (AMOUNT_OF_VOICES / 2) as i8;
        let valid_lfo = |index: i8| index == -1 || (0..lfo_count).contains(&index);

        if routing
            .voices_to_envelop
            .iter()
            .any(|route| usize::from(*route) >= AMOUNT_OF_VOICES)
        {
            return Err(PatchError::InvalidRouting);
        }
        if routing.lfo_to_voice.iter().any(|index| !valid_lfo(*index))
            || !valid_lfo(routing.lfo_to_filter)
            || !valid_lfo(routing.lfo_to_freq)
            || !valid_lfo(routing.lfo_to_balance)
        {
            return Err(PatchError::InvalidRouting);
        }
        if self.lfo_to_filter_amount > 100 {
            return Err(PatchError::InvalidLfoFilterAmount);
        }
        Ok(())
    }

    fn validate_oscillators(&self, waveforms: &BoxedWaveforms) -> Result<(), PatchError> {
        for (voice_index, voice) in self.voices.iter().enumerate() {
            let bank = self.waveform_banks.voices[voice_index];
            if voice.glide && voice.glide_rate == 0 {
                return Err(PatchError::InvalidGlideRate);
            }
            if voice.noise != NoiseKind::None {
                continue;
            }
            // 255 is the legacy white-noise sentinel, not a waveform index.
            if voice.soundbank_index != 255 {
                Self::validate_waveform_index(bank, voice.soundbank_index, waveforms)?;
            }
            if voice.grains {
                // 255 marks a silent/white-noise grain and is valid in the sequence.
                if let Some(first) = voice
                    .grains_seq
                    .first()
                    .copied()
                    .filter(|index| *index != 255)
                {
                    Self::validate_waveform_index(bank, first, waveforms)?;
                }
                if let Some(index) = voice
                    .grains_seq
                    .iter()
                    .copied()
                    .find(|index| {
                        *index != 255
                            && Self::validate_waveform_index(bank, *index, waveforms).is_err()
                    })
                {
                    return Self::validate_waveform_index(bank, index, waveforms);
                }
            }
        }
        if self.fm_config.enabled {
            Self::validate_waveform_index(
                self.waveform_banks.fm_carrier,
                self.fm_config.carrier_waveform,
                waveforms,
            )?;
            Self::validate_waveform_index(
                self.waveform_banks.fm_modulator,
                self.fm_config.modulator_waveform,
                waveforms,
            )?;
        }
        Ok(())
    }

    fn validate_waveform_index(
        bank: u8,
        index: u8,
        waveforms: &BoxedWaveforms,
    ) -> Result<(), PatchError> {
        if bank < 5
            && index < 100
            && waveforms.get(u16::from(bank) * 100 + u16::from(index)).is_some()
        {
            Ok(())
        } else if bank == 0 {
            Err(PatchError::UnknownWaveform(index))
        } else {
            Err(PatchError::UnknownBankedWaveform { bank, slot: index })
        }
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
    ///
    /// Use this instead of direct `postcard::from_bytes` to load historical
    /// patches; missing envelope curves default to linear.
    ///
    /// # Errors
    /// Returns a Postcard decoding error if the bytes do not represent a patch.
    pub fn from_postcard(bytes: &[u8]) -> Result<Self, postcard::Error> {
        match postcard::from_bytes(bytes) {
            Err(error @ postcard::Error::DeserializeUnexpectedEnd) => {
                if let Ok((patch, [])) = postcard::take_from_bytes::<LegacyWaveformPatch>(bytes) {
                    return Ok(patch.into());
                }
                if let Ok((patch, [])) = postcard::take_from_bytes::<LegacyFilterAmountPatch>(bytes) {
                    return Ok(patch.into());
                }
                if let Ok((patch, [])) = postcard::take_from_bytes::<LegacyLogPatch>(bytes) {
                    return Ok(patch.into());
                }
                if let Ok((patch, [])) = postcard::take_from_bytes::<LegacySourcePatch>(bytes) {
                    return Ok(patch.into());
                }
                if let Ok((patch, [])) = postcard::take_from_bytes::<LegacyReversePatch>(bytes) {
                    return Ok(patch.into());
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
