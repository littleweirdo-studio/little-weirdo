//! Live parameter controls for [`super::Synth`].
//!
//! Audio rendering and note events remain on `Synth`; callers can use
//! [`Synth::control`](super::Synth::control) to access live adjustments through
//! this separate interface.

use super::{Synth, AMOUNT_OF_VOICES};
use crate::{
    effects::{
        filter::{shelf_gain_control, shelf_gain_db, FilterConfig, FilterSlope, KindOfFilter},
        overdrive::{KindOfOverdrive, OverdriveConfiguration},
    },
    synth::{
        noise::NoiseKind,
        patch::{Patch, SoundSource, SynthConfiguration, SynthMode},
    },
};
extern crate alloc;

/// Physical oscillators affected by a voice parameter adjustment.
///
/// In FM mode, oscillator configuration changes skip modulators, even when
/// their group is selected. Mixer gain changes still affect the whole group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoiceGroup {
    /// All eight oscillators.
    All,
    /// The first oscillator in each consecutive pair (1, 3, 5, 7).
    First,
    /// The second oscillator in each consecutive pair (2, 4, 6, 8).
    Second,
    /// The first oscillator in each four-oscillator note (1, 5).
    BiFirst,
    /// The second oscillator in each four-oscillator note (2, 6).
    BiSecond,
    /// The third oscillator in each four-oscillator note (3, 7).
    BiThird,
    /// The fourth oscillator in each four-oscillator note (4, 8).
    BiFourth,
    /// The first oscillator in a mono note.
    MonoFirst,
    /// The second oscillator in a mono note.
    MonoSecond,
    /// The third oscillator in a mono note.
    MonoThird,
    /// The fourth oscillator in a mono note.
    MonoFourth,
    /// The fifth oscillator in a mono note.
    MonoFifth,
    /// The sixth oscillator in a mono note.
    MonoSixth,
    /// The seventh oscillator in a mono note.
    MonoSeventh,
    /// The eighth oscillator in a mono note.
    MonoEighth,
}

impl VoiceGroup {
    /// Index of the first oscillator in the group.
    pub const fn representative_index(self) -> usize {
        match self {
            Self::All | Self::First | Self::BiFirst | Self::MonoFirst => 0,
            Self::Second | Self::BiSecond | Self::MonoSecond => 1,
            Self::BiThird | Self::MonoThird => 2,
            Self::BiFourth | Self::MonoFourth => 3,
            Self::MonoFifth => 4,
            Self::MonoSixth => 5,
            Self::MonoSeventh => 6,
            Self::MonoEighth => 7,
        }
    }

    pub(super) fn contains(self, index: usize) -> bool {
        match self {
            Self::All => true,
            Self::First => index.is_multiple_of(2),
            Self::Second => index % 2 == 1,
            Self::BiFirst => index.is_multiple_of(4),
            Self::BiSecond => index % 4 == 1,
            Self::BiThird => index % 4 == 2,
            Self::BiFourth => index % 4 == 3,
            Self::MonoFirst
            | Self::MonoSecond
            | Self::MonoThird
            | Self::MonoFourth
            | Self::MonoFifth
            | Self::MonoSixth
            | Self::MonoSeventh
            | Self::MonoEighth => index == self.representative_index(),
        }
    }
}

/// A live-control interface borrowing a synthesizer mutably.
///
/// Obtain this handle with [`Synth::control`](super::Synth::control). The
/// handle does not own the synthesizer and can be dropped before audio
/// rendering resumes.
pub struct SynthControl<'a> {
    synth: &'a mut Synth,
}

impl<'a> SynthControl<'a> {
    pub(super) fn new(synth: &'a mut Synth) -> Self {
        Self { synth }
    }

    pub fn get_current_patch(&mut self) -> Patch {
        Patch {
            name: self.synth.patch_name.clone(),
            voices: core::array::from_fn(|i| {
                if self.synth.fm_config.enabled && i % 2 == 1 {
                    self.synth.non_fm_voices[i]
                } else {
                    let mut voice = self.synth.voices[i].config;
                    if self.synth.fm_config.enabled {
                        voice.soundbank_index = self.synth.non_fm_voices[i].soundbank_index;
                    }
                    voice
                }
            }),
            envelops: [
                self.synth.envelops[0].configuration,
                self.synth.envelops[1].configuration,
                self.synth.envelops[2].configuration,
                self.synth.envelops[3].configuration,
                self.synth.envelops[4].configuration,
                self.synth.envelops[5].configuration,
                self.synth.envelops[6].configuration,
                self.synth.envelops[7].configuration,
            ],
            lfos: [
                self.synth.lfo[0].get_lfo_config(),
                self.synth.lfo[1].get_lfo_config(),
                self.synth.lfo[2].get_lfo_config(),
                self.synth.lfo[3].get_lfo_config(),
            ],
            filter_config: self.synth.internal_filter_config,
            mixer_config: self.synth.mixer.config,
            overdrive_config: self.synth.overdrive.config,
            bitcrunch_config: self.synth.bitcrunch.config,
            delay_config: self.synth.delay.config,
            routering_config: self.synth.router.config,
            synth_config: SynthConfiguration {
                mode: self.synth.mode,
            },
            flanger_config: self.synth.flanger.config,
            fm_config: self.synth.fm_config,
            external_filter: self.synth.external_filter,
            digital_gain: self.synth.digital_gain,
            external_filter_config: Some(self.synth.external_filter_config),
            source: self.synth.source,
            reversed_envelopes: self
                .synth
                .envelops
                .iter()
                .enumerate()
                .fold(0, |mask, (index, envelope)| {
                    mask | (u8::from(envelope.reversed) << index)
                }),
        }
    }

    /// Changes voice allocation, stopping active notes. FM always uses QuadPoly.
    pub fn set_mode(&mut self, mode: SynthMode) {
        if !self.synth.fm_config.enabled && self.synth.mode != mode {
            self.synth.all_note_off();
            self.synth.mode = mode;
        }
    }

    /// Whether the active patch plays oscillators or samples.
    pub fn source(&self) -> SoundSource {
        self.synth.source
    }

    /// Replaces a stored patch, returning `false` if it does not exist or
    /// cannot be played with this synth's samples.
    pub fn replace_stored_patch(&mut self, index: u8, patch: Patch) -> bool {
        if patch
            .validate(&self.synth.samples, &self.synth.waveforms)
            .is_err()
        {
            return false;
        }
        let patches = alloc::sync::Arc::make_mut(&mut self.synth.patches);
        let Some(stored_patch) = patches.data.get_mut(index as usize) else {
            return false;
        };
        *stored_patch.data = patch;
        true
    }

    /// Change the waveform of all oscillators.
    ///
    /// Oscillator controls return `false` without changes while a sample
    /// patch is active.
    pub fn change_all_voices(&mut self, voice_id: u8) -> bool {
        self.change_voices(VoiceGroup::All, voice_id)
    }

    /// Change the waveform of the selected oscillator group, or all FM carriers.
    pub fn change_voices(&mut self, group: VoiceGroup, voice_id: u8) -> bool {
        if self.synth.sample_voices.is_some() {
            return false;
        }
        if self.synth.fm_config.enabled {
            self.synth.fm_config.carrier_waveform = voice_id;
            for voice in self.synth.voices.iter_mut().step_by(2) {
                voice.change_waveform(voice_id);
            }
            return true;
        }
        for i in 0..AMOUNT_OF_VOICES {
            if !group.contains(i) || (self.synth.fm_config.enabled && i % 2 == 1) {
                continue;
            }
            let mut config = self.synth.voices[i].config;
            config.soundbank_index = voice_id;
            self.synth.voices[i].reload(config);
        }
        true
    }

    pub fn change_all_voices_noise(&mut self, noise: NoiseKind) -> bool {
        self.change_voices_noise(VoiceGroup::All, noise)
    }

    /// Change the noise source of the selected oscillator group.
    pub fn change_voices_noise(&mut self, group: VoiceGroup, noise: NoiseKind) -> bool {
        if self.synth.sample_voices.is_some() {
            return false;
        }
        for i in 0..AMOUNT_OF_VOICES {
            if !group.contains(i) || (self.synth.fm_config.enabled && i % 2 == 1) {
                continue;
            }

            let mut config = self.synth.voices[i].config;
            config.noise = noise;
            self.synth.voices[i].reload(config);
        }
        true
    }

    /// Set semitone detuning for the selected oscillator group.
    pub fn set_voices_detune(&mut self, group: VoiceGroup, detune: i8) -> bool {
        if self.synth.sample_voices.is_some() {
            return false;
        }
        for i in 0..AMOUNT_OF_VOICES {
            if group.contains(i) && !(self.synth.fm_config.enabled && i % 2 == 1) {
                self.synth.voices[i].config.detune = detune;
            }
        }
        self.synth.retune_active_voices(group);
        true
    }

    /// Set frequency detuning in hertz for the selected oscillator group.
    pub fn set_voices_freq_detune(&mut self, group: VoiceGroup, detune: i8) -> bool {
        if self.synth.sample_voices.is_some() {
            return false;
        }
        for i in 0..AMOUNT_OF_VOICES {
            if group.contains(i) && !(self.synth.fm_config.enabled && i % 2 == 1) {
                self.synth.voices[i].config.freq_detune = detune;
            }
        }
        self.synth.retune_active_voices(group);
        true
    }

    pub fn change_lfo(&mut self, id: u8, waveform: u8, timing: u16) {
        let lfo = &mut self.synth.lfo[id as usize];
        let mut config = lfo.get_lfo_config();
        config.soundbank_index = waveform;
        config.time = timing;
        lfo.reload_lfo(config);
    }

    pub fn change_all_voices_volume(&mut self, volume: u8) {
        self.change_voices_volume(VoiceGroup::All, volume);
    }

    /// Change the mixer gain of the selected oscillator group.
    pub fn change_voices_volume(&mut self, group: VoiceGroup, volume: u8) {
        let mut config = self.synth.mixer.config;
        for (i, gain) in config.gain_voices.iter_mut().enumerate() {
            if group.contains(i) {
                *gain = volume;
            }
        }
        self.synth.mixer.reload(config);
    }

    pub fn change_lfo_routing(&mut self, lfo_filter: i8, lfo_freq: i8, lfo_freq_amount: u16) {
        let mut routing = self.synth.router.config;
        routing.lfo_to_filter = lfo_filter;
        routing.lfo_to_freq = lfo_freq;
        if routing.lfo_to_freq != -1 {
            routing.lfo_to_freq_amount = lfo_freq_amount;
        } else {
            routing.lfo_to_freq_amount = 0;
        }

        self.synth.router.reload(routing);
    }

    /// Set LFO destinations (-1 for off, 0..=3 for LFOs) and frequency depth in Hz.
    /// The depth is retained even while frequency routing is off.
    pub fn set_lfo_routing(
        &mut self,
        lfo_filter: i8,
        lfo_freq: i8,
        lfo_freq_amount: u16,
        lfo_balance: i8,
    ) {
        let mut routing = self.synth.router.config;
        routing.lfo_to_filter = lfo_filter;
        routing.lfo_to_freq = lfo_freq;
        routing.lfo_to_freq_amount = lfo_freq_amount;
        routing.lfo_to_balance = lfo_balance;
        self.synth.router.reload(routing);
    }

    /// Change the settings of all envelopes
    ///
    pub fn change_all_envelopes(
        &mut self,
        attack: Option<u16>,
        decay: Option<u16>,
        sustain: Option<i16>,
        release: Option<u16>,
    ) {
        let mut routing = self.synth.router.config;
        for (i, route) in routing.voices_to_envelop.iter_mut().enumerate() {
            *route = i as u8;
        }
        self.synth.router.reload(routing);
        self.update_envelopes(VoiceGroup::All, attack, decay, sustain, release);
    }

    /// Edit one oscillator group's envelopes, preserving the other group's settings.
    ///
    /// Shared envelope routes are split into per-oscillator routes, retaining their
    /// current configuration and phase. Intended for non-FM voice groups.
    pub fn change_group_envelopes(
        &mut self,
        group: VoiceGroup,
        attack: Option<u16>,
        decay: Option<u16>,
        sustain: Option<i16>,
        release: Option<u16>,
    ) {
        if group == VoiceGroup::All {
            self.change_all_envelopes(attack, decay, sustain, release);
            return;
        }
        self.split_envelope_routes();
        self.update_envelopes(group, attack, decay, sustain, release);
    }

    /// Set the envelope output shape for an oscillator group.
    pub fn set_group_envelopes_reversed(&mut self, group: VoiceGroup, reversed: bool) {
        if group != VoiceGroup::All {
            self.split_envelope_routes();
        }
        for (index, envelope) in self.synth.envelops.iter_mut().enumerate() {
            if group.contains(index) {
                envelope.reversed = reversed;
            }
        }
    }

    pub(super) fn split_envelope_routes(&mut self) {
        let mut routing = self.synth.router.config;
        if routing
            .voices_to_envelop
            .iter()
            .enumerate()
            .any(|(i, route)| usize::from(*route) != i)
        {
            let voices_per_note = self.synth.voices_per_note();
            let mut envelopes = core::array::from_fn(|i| {
                self.synth.envelops[usize::from(routing.voices_to_envelop[i])]
            });
            for (i, envelope) in envelopes.iter_mut().enumerate() {
                if self.synth.active_note[i / voices_per_note] == 0 {
                    envelope.close_gate();
                }
                routing.voices_to_envelop[i] = i as u8;
            }
            self.synth.envelops = envelopes;
            self.synth.router.reload(routing);
        }
    }

    fn update_envelopes(
        &mut self,
        group: VoiceGroup,
        attack: Option<u16>,
        decay: Option<u16>,
        sustain: Option<i16>,
        release: Option<u16>,
    ) {
        for (i, envelope) in self.synth.envelops.iter_mut().enumerate() {
            if !group.contains(i) {
                continue;
            }
            let mut config = envelope.configuration;

            if let Some(val) = attack {
                config.attack_time = val;
            }
            if let Some(val) = decay {
                config.decay_time = val;
            }
            if let Some(val) = sustain {
                config.sustain_level = val;
            }
            if let Some(val) = release {
                config.release_time = val;
            }

            envelope.update_configuration(config);
        }
    }

    pub fn overdrive_settings(&self) -> (bool, u8, u16) {
        let kind = match self.synth.overdrive.config.kind {
            KindOfOverdrive::Hard => 0,
            KindOfOverdrive::Soft => 1,
            KindOfOverdrive::Softer => 2,
        };
        (
            self.synth.overdrive.config.enabled,
            kind,
            self.synth.overdrive.config.threshold,
        )
    }

    pub fn toggle_overdrive(&mut self) {
        let mut config = self.synth.overdrive.config;
        config.enabled = !config.enabled;
        self.synth.overdrive.reload(config);
    }

    pub fn cycle_overdrive_kind(&mut self, clockwise: bool) {
        let mut config = self.synth.overdrive.config;
        config.kind = match (config.kind, clockwise) {
            (KindOfOverdrive::Hard, true) | (KindOfOverdrive::Softer, false) => {
                KindOfOverdrive::Soft
            }
            (KindOfOverdrive::Soft, true) => KindOfOverdrive::Softer,
            (KindOfOverdrive::Soft, false) => KindOfOverdrive::Hard,
            (KindOfOverdrive::Softer, true) => KindOfOverdrive::Hard,
            (KindOfOverdrive::Hard, false) => KindOfOverdrive::Softer,
        };
        self.synth.overdrive.reload(config);
    }

    pub fn adjust_overdrive_threshold(&mut self, clockwise: bool) {
        const THRESHOLD_STEP: u16 = 250;
        let mut config: OverdriveConfiguration = self.synth.overdrive.config;
        config.threshold = if clockwise {
            config
                .threshold
                .saturating_add(THRESHOLD_STEP)
                .min(i16::MAX as u16)
        } else {
            config.threshold.saturating_sub(THRESHOLD_STEP)
        };
        self.synth.overdrive.reload(config);
    }

    pub fn delay_settings(&self) -> (bool, u16, u8, u8) {
        (
            self.synth.delay.config.enabled,
            self.synth.delay.config.delay_time,
            self.synth.delay.config.mix_percentage,
            if self.synth.delay.config.feedback {
                self.synth.delay.config.feedback_percentage
            } else {
                0
            },
        )
    }

    pub fn bitcrunch_enabled(&self) -> bool {
        self.synth.bitcrunch.config.enabled
    }

    pub fn bitcrunch_settings(&self) -> (bool, u16, u8) {
        (
            self.synth.bitcrunch.config.enabled,
            self.synth.bitcrunch.config.quantize_step,
            self.synth.bitcrunch.config.sample_hold_interval,
        )
    }

    pub fn toggle_bitcrunch(&mut self) {
        let mut config = self.synth.bitcrunch.config;
        config.enabled = !config.enabled;
        self.synth.bitcrunch.reload(config);
    }

    pub fn set_bitcrunch_quantize_step(&mut self, quantize_step: u16) {
        let mut config = self.synth.bitcrunch.config;
        config.quantize_step = quantize_step.max(1);
        self.synth.bitcrunch.reload(config);
    }

    pub fn set_bitcrunch_sample_hold_interval(&mut self, sample_hold_interval: u8) {
        let mut config = self.synth.bitcrunch.config;
        config.sample_hold_interval = sample_hold_interval.max(1);
        self.synth.bitcrunch.reload(config);
    }

    pub fn flanger_settings(&self) -> (bool, u16, u16, u16, u8) {
        (
            self.synth.flanger.config.enabled,
            self.synth.flanger.config.base_delay_time_ms,
            self.synth.flanger.config.depth_ms,
            self.synth.flanger.config.rate_hz,
            self.synth.flanger.config.mix_percentage,
        )
    }

    pub fn filter_settings(&self) -> (bool, u16, u16, u8) {
        let config = self.filter_config(self.synth.external_filter);
        let kind = match config.kind_of_filter {
            KindOfFilter::Low => 0,
            KindOfFilter::High => 1,
            KindOfFilter::Band => 2,
            KindOfFilter::Notch => 3,
            KindOfFilter::LowShelf => 4,
            KindOfFilter::HighShelf => 5,
        };
        (
            config.enabled,
            config.cutoff_frequency,
            config.resonance,
            kind,
        )
    }

    /// Cutoff currently driven by the routed LFO, if any.
    pub fn lfo_filter_cutoff(&self) -> Option<u16> {
        self.synth.lfo_filter_cutoff
    }

    /// Return the independent internal or external filter configuration.
    pub fn filter_config(&self, external: bool) -> FilterConfig {
        if external {
            self.synth.external_filter_config
        } else {
            self.synth.internal_filter_config
        }
    }

    fn update_selected_filter(&mut self, config: FilterConfig) {
        if self.synth.external_filter {
            self.synth.external_filter_config = config;
        } else {
            self.synth.internal_filter_config = config;
            let mut effective = config;
            if config.enabled {
                if let Some(cutoff) = self.synth.lfo_filter_cutoff {
                    effective.cutoff_frequency = cutoff;
                }
            }
            self.synth.filter.reload(effective);
        }
    }

    /// Select which filter the controls edit without changing either enable state.
    pub fn set_external_filter(&mut self, external: bool) {
        self.synth.external_filter = external;
    }

    pub fn filter_slope(&self) -> FilterSlope {
        self.filter_config(self.synth.external_filter).slope
    }

    pub fn toggle_filter(&mut self) {
        let mut config = self.filter_config(self.synth.external_filter);
        config.enabled = !config.enabled;
        self.update_selected_filter(config);
    }

    pub fn adjust_filter_cutoff(&mut self, clockwise: bool) {
        let mut config = self.filter_config(self.synth.external_filter);
        config.cutoff_frequency = if clockwise {
            config.cutoff_frequency.saturating_add(500)
        } else {
            config.cutoff_frequency.saturating_sub(500)
        };
        self.update_selected_filter(config);
    }

    pub fn adjust_filter_resonance(&mut self, clockwise: bool) {
        let mut config = self.filter_config(self.synth.external_filter);
        config.resonance = if matches!(
            config.kind_of_filter,
            KindOfFilter::LowShelf | KindOfFilter::HighShelf
        ) {
            let gain = shelf_gain_db(config.resonance);
            shelf_gain_control(if clockwise { gain + 1 } else { gain - 1 })
        } else if clockwise {
            config.resonance.saturating_add(500)
        } else {
            config.resonance.saturating_sub(500)
        };
        self.update_selected_filter(config);
    }

    pub fn cycle_filter_kind(&mut self, clockwise: bool) {
        let mut config = self.filter_config(self.synth.external_filter);
        let kind = match (config.kind_of_filter, clockwise) {
            (KindOfFilter::Low, true) => KindOfFilter::High,
            (KindOfFilter::Low, false) => KindOfFilter::HighShelf,
            (KindOfFilter::High, true) => KindOfFilter::Band,
            (KindOfFilter::High, false) => KindOfFilter::Low,
            (KindOfFilter::Band, true) => KindOfFilter::Notch,
            (KindOfFilter::Band, false) => KindOfFilter::High,
            (KindOfFilter::Notch, true) => KindOfFilter::LowShelf,
            (KindOfFilter::Notch, false) => KindOfFilter::Band,
            (KindOfFilter::LowShelf, true) => KindOfFilter::HighShelf,
            (KindOfFilter::LowShelf, false) => KindOfFilter::Notch,
            (KindOfFilter::HighShelf, true) => KindOfFilter::Low,
            (KindOfFilter::HighShelf, false) => KindOfFilter::LowShelf,
        };
        config.kind_of_filter = kind;
        self.update_selected_filter(config);
    }

    pub fn cycle_filter_slope(&mut self) {
        let mut config = self.filter_config(self.synth.external_filter);
        let slope = match config.slope {
            FilterSlope::Db12 => FilterSlope::Db24,
            FilterSlope::Db24 => FilterSlope::Db12,
        };
        config.slope = slope;
        self.update_selected_filter(config);
    }

    pub fn toggle_flanger(&mut self) {
        let mut config = self.synth.flanger.config;
        config.enabled = !config.enabled;
        self.synth.flanger.reload(config, self.synth.sample_rate);
    }

    pub fn adjust_flanger_base_delay(&mut self, clockwise: bool) {
        let mut config = self.synth.flanger.config;
        config.base_delay_time_ms = if clockwise {
            config.base_delay_time_ms.saturating_add(1).min(2000)
        } else {
            config.base_delay_time_ms.saturating_sub(1)
        };
        self.synth.flanger.reload(config, self.synth.sample_rate);
    }

    pub fn adjust_flanger_depth(&mut self, clockwise: bool) {
        let mut config = self.synth.flanger.config;
        config.depth_ms = if clockwise {
            config.depth_ms.saturating_add(1).min(2000)
        } else {
            config.depth_ms.saturating_sub(1)
        };
        self.synth.flanger.reload(config, self.synth.sample_rate);
    }

    pub fn adjust_flanger_rate(&mut self, clockwise: bool) {
        let mut config = self.synth.flanger.config;
        config.rate_hz = if clockwise {
            config.rate_hz.saturating_add(1).min(100)
        } else {
            config.rate_hz.saturating_sub(1)
        };
        self.synth.flanger.reload(config, self.synth.sample_rate);
    }

    pub fn adjust_flanger_mix(&mut self, clockwise: bool) {
        let mut config = self.synth.flanger.config;
        config.mix_percentage = if clockwise {
            config.mix_percentage.saturating_add(1).min(100)
        } else {
            config.mix_percentage.saturating_sub(1)
        };
        self.synth.flanger.reload(config, self.synth.sample_rate);
    }

    pub fn fm_settings(&self) -> (bool, u8, u8, u16) {
        (
            self.synth.fm_config.enabled,
            self.synth.fm_config.modulator_waveform,
            self.synth.fm_config.modulator_ratio,
            self.synth.fm_config.modulation_depth_hz,
        )
    }

    /// Enable or disable FM, stopping active notes and retaining non-FM oscillator settings.
    /// Enabling FM selects QuadPoly; disabling it leaves QuadPoly selected.
    ///
    /// Returns `false` without changes while a sample patch is active.
    pub fn set_fm_enabled(&mut self, enabled: bool) -> bool {
        if self.synth.sample_voices.is_some() {
            return false;
        }
        if self.synth.fm_config.enabled == enabled {
            return true;
        }
        let voices = self.get_current_patch().voices;
        self.synth.all_note_off();
        self.synth.non_fm_voices = voices;
        self.synth.fm_config.enabled = enabled;
        if enabled {
            self.synth.mode = SynthMode::QuadPoly;
        }
        for (index, voice) in self.synth.voices.iter_mut().enumerate() {
            let config = if enabled && index % 2 == 1 {
                Synth::fm_modulator_config(self.synth.fm_config)
            } else if enabled {
                Synth::fm_carrier_config(self.synth.fm_config, voices[index])
            } else {
                voices[index]
            };
            voice.reload(config);
        }
        if !enabled {
            self.split_envelope_routes();
        }
        true
    }

    pub fn adjust_fm_modulator_waveform(&mut self, clockwise: bool) {
        if !self.synth.fm_config.enabled || self.synth.waveform_count == 0 {
            return;
        }

        let waveform_count = self.synth.waveform_count.min(u8::MAX as usize + 1);
        let current = self.synth.fm_config.modulator_waveform as usize % waveform_count;
        self.synth.fm_config.modulator_waveform = if clockwise {
            ((current + 1) % waveform_count) as u8
        } else {
            ((current + waveform_count - 1) % waveform_count) as u8
        };

        for index in (1..self.synth.voices.len()).step_by(2) {
            self.synth.voices[index].change_waveform(self.synth.fm_config.modulator_waveform);
        }
    }

    pub fn fm_carrier_waveform(&self) -> u8 {
        self.synth.fm_config.carrier_waveform
    }

    pub fn adjust_fm_carrier_waveform(&mut self, clockwise: bool) {
        if !self.synth.fm_config.enabled || self.synth.waveform_count == 0 {
            return;
        }

        let waveform_count = self.synth.waveform_count.min(u8::MAX as usize + 1);
        let current = self.synth.fm_config.carrier_waveform as usize % waveform_count;
        self.synth.fm_config.carrier_waveform = if clockwise {
            ((current + 1) % waveform_count) as u8
        } else {
            ((current + waveform_count - 1) % waveform_count) as u8
        };

        for index in (0..self.synth.voices.len()).step_by(2) {
            self.synth.voices[index].change_waveform(self.synth.fm_config.carrier_waveform);
        }
    }

    pub fn adjust_fm_modulator_ratio(&mut self, clockwise: bool) {
        if !self.synth.fm_config.enabled {
            return;
        }

        self.synth.fm_config.modulator_ratio = if clockwise {
            self.synth
                .fm_config
                .modulator_ratio
                .max(1)
                .saturating_add(1)
        } else {
            self.synth
                .fm_config
                .modulator_ratio
                .max(1)
                .saturating_sub(1)
                .max(1)
        };

        let voices_per_note = self.synth.voices_per_note();
        for note_index in 0..self.synth.max_active_notes() {
            let note = self.synth.active_note[note_index];
            if note == 0 {
                continue;
            }
            for offset in (0..voices_per_note).step_by(2) {
                let carrier = note_index * voices_per_note + offset;
                if let Some(frequency) = self.synth.tuned_frequency(carrier, note) {
                    let modulator_frequency = (u32::from(frequency)
                        * u32::from(self.synth.fm_config.modulator_ratio.max(1)))
                    .min(u32::from(u16::MAX)) as u16;
                    self.synth.voices[carrier + 1].change_freq(modulator_frequency);
                }
            }
        }
    }

    pub fn adjust_fm_modulation_depth(&mut self, clockwise: bool) {
        if !self.synth.fm_config.enabled {
            return;
        }

        self.synth.fm_config.modulation_depth_hz = if clockwise {
            self.synth.fm_config.modulation_depth_hz.saturating_add(10)
        } else {
            self.synth.fm_config.modulation_depth_hz.saturating_sub(10)
        };
    }

    pub fn set_glide_enabled(&mut self, enabled: bool) -> bool {
        self.set_voices_glide_enabled(VoiceGroup::All, enabled)
    }

    /// Enable or disable glide for the selected oscillator group.
    pub fn set_voices_glide_enabled(&mut self, group: VoiceGroup, enabled: bool) -> bool {
        if self.synth.sample_voices.is_some() {
            return false;
        }
        for i in 0..AMOUNT_OF_VOICES {
            if !group.contains(i) || (self.synth.fm_config.enabled && i % 2 == 1) {
                continue;
            }
            let mut config = self.synth.voices[i].config;
            config.glide = enabled;
            config.glide_rate = 10;
            self.synth.voices[i].reload(config);
        }
        true
    }

    pub fn set_glide_time(&mut self, time: u8) -> bool {
        self.set_voices_glide_time(VoiceGroup::All, time)
    }

    /// Set the glide time for the selected oscillator group; zero leaves it unchanged.
    pub fn set_voices_glide_time(&mut self, group: VoiceGroup, time: u8) -> bool {
        if self.synth.sample_voices.is_some() {
            return false;
        }
        if time == 0 {
            return true;
        }

        for i in 0..AMOUNT_OF_VOICES {
            if !group.contains(i) || (self.synth.fm_config.enabled && i % 2 == 1) {
                continue;
            }
            let mut config = self.synth.voices[i].config;
            config.glide_rate = time;
            self.synth.voices[i].reload(config);
        }
        true
    }

    pub fn toggle_delay(&mut self) {
        let mut config = self.synth.delay.config;
        config.enabled = !config.enabled;
        self.synth.delay.reload(config, self.synth.sample_rate);
    }

    pub fn adjust_delay_time(&mut self, clockwise: bool) {
        const DELAY_TIME_STEP_MS: u16 = 10;
        let mut config = self.synth.delay.config;
        config.delay_time = if clockwise {
            config
                .delay_time
                .saturating_add(DELAY_TIME_STEP_MS)
                .min(5000)
        } else {
            config
                .delay_time
                .saturating_sub(DELAY_TIME_STEP_MS)
                .max(DELAY_TIME_STEP_MS)
        };
        self.synth.delay.reload(config, self.synth.sample_rate);
    }

    pub fn adjust_delay_mix(&mut self, clockwise: bool) {
        let mut config = self.synth.delay.config;
        config.mix_percentage = if clockwise {
            config.mix_percentage.saturating_add(1).min(100)
        } else {
            config.mix_percentage.saturating_sub(1)
        };
        self.synth.delay.reload(config, self.synth.sample_rate);
    }

    pub fn adjust_delay_feedback(&mut self, clockwise: bool) {
        let mut config = self.synth.delay.config;
        let current_feedback = if config.feedback {
            config.feedback_percentage
        } else {
            0
        };
        config.feedback_percentage = if clockwise {
            current_feedback.saturating_add(1).min(100)
        } else {
            current_feedback.saturating_sub(1)
        };
        config.feedback = config.feedback_percentage != 0;
        self.synth.delay.reload(config, self.synth.sample_rate);
    }

    /// Change the main volume of the synthesizer
    pub fn change_main_volume(&mut self, velocity: u8) {
        self.synth.mixer.config.gain_main = velocity;
    }

    /// Set digital output gain as a percentage (100 is unity).
    pub fn set_digital_gain(&mut self, gain: u16) {
        self.synth.digital_gain = gain;
    }

    /// Change the filter cutoff frequency
    pub fn change_cutoff(&mut self, velocity: u8) {
        let mut config = self.filter_config(self.synth.external_filter);
        config.cutoff_frequency = velocity as u16 * 255;
        self.update_selected_filter(config);
    }

    /// Change the filter resonance
    pub fn change_resonance(&mut self, velocity: u8) {
        let mut config = self.filter_config(self.synth.external_filter);
        config.resonance = velocity as u16 * 255;
        self.update_selected_filter(config);
    }
}

#[cfg(test)]
mod mode_tests {
    use super::super::Arc;
    use super::{Patch, Synth, SynthMode, VoiceGroup};
    use crate::synth::data::{
        patches::{BoxedPatch, BoxedPatches},
        waveforms::{BoxedWaveform, BoxedWaveforms},
    };
    use crate::synth::noise::NoiseKind;

    #[test]
    fn fm_toggle_preserves_voice_settings_and_round_trips_patches() {
        let mut patch: Patch = serde_json::from_slice(include_bytes!(
            "../../examples/soundbank/synth/patches/original/bass.json"
        ))
        .unwrap();
        patch.synth_config.mode = SynthMode::BiPoly;
        patch.fm_config.enabled = false;
        patch.fm_config.carrier_waveform = 1;
        patch.fm_config.modulator_waveform = 0;
        for (i, voice) in patch.voices.iter_mut().enumerate() {
            voice.soundbank_index = (i % 2) as u8;
            voice.detune = i as i8;
        }
        let mut patches = BoxedPatches::new();
        patches.add(BoxedPatch::new(patch));
        let mut waveforms = BoxedWaveforms::new();
        for _ in 0..55 {
            waveforms.add(BoxedWaveform::new(include_bytes!(
                "../../examples/soundbank/synth/waveforms/src/000_sample.raw"
            )));
        }
        let mut synth = Synth::new(44_100, 0, Arc::new(patches), Arc::new(waveforms));
        synth.note_on(60, 127);
        synth.control().set_fm_enabled(true);
        assert_eq!(synth.active_note, [0; 8]);
        assert_eq!(
            synth.control().get_current_patch().synth_config.mode,
            SynthMode::QuadPoly
        );
        for (i, voice) in synth.voices.iter().enumerate() {
            assert_eq!(voice.config.soundbank_index, if i % 2 == 0 { 1 } else { 0 });
        }
        synth.control().set_voices_detune(VoiceGroup::All, 8);
        synth.control().change_voices(VoiceGroup::All, 0);
        let saved = synth.control().get_current_patch();
        assert!(saved.fm_config.enabled);
        assert_eq!(saved.fm_config.carrier_waveform, 0);
        for (i, voice) in saved.voices.iter().enumerate() {
            assert_eq!(voice.soundbank_index, (i % 2) as u8);
            assert_eq!(voice.detune, if i % 2 == 0 { 8 } else { i as i8 });
        }
        let mut bytes = [0; 1024];
        let encoded = postcard::to_slice(&saved, &mut bytes).unwrap();
        let restored: Patch = postcard::from_bytes(encoded).unwrap();
        assert!(synth.control().replace_stored_patch(0, restored));
        synth.note_on(64, 127);
        synth.control().set_fm_enabled(false);
        assert_eq!(synth.active_note, [0; 8]);
        assert_eq!(
            synth.control().get_current_patch().synth_config.mode,
            SynthMode::QuadPoly
        );
        for (i, voice) in synth.voices.iter().enumerate() {
            assert_eq!(voice.config.soundbank_index, (i % 2) as u8);
            assert_eq!(voice.config.detune, if i % 2 == 0 { 8 } else { i as i8 });
        }
        synth.load_patch(0).unwrap();
        assert!(synth.control().fm_settings().0);
        assert_eq!(synth.control().fm_carrier_waveform(), 0);
        synth.control().set_fm_enabled(false);
        for (i, voice) in synth.voices.iter().enumerate() {
            assert_eq!(voice.config.soundbank_index, (i % 2) as u8);
            assert_eq!(voice.config.detune, if i % 2 == 0 { 8 } else { i as i8 });
        }
    }

    #[test]
    fn legacy_fm_patch_modes_are_normalized_on_creation_and_load() {
        let mut patch: Patch = serde_json::from_slice(include_bytes!(
            "../../examples/soundbank/synth/patches/original/bass.json"
        ))
        .unwrap();
        patch.fm_config.enabled = true;
        patch.synth_config.mode = SynthMode::OctoPoly;
        let mut patches = BoxedPatches::new();
        patches.add(BoxedPatch::new(patch));
        let mut waveforms = BoxedWaveforms::new();
        for _ in 0..55 {
            waveforms.add(BoxedWaveform::new(include_bytes!(
                "../../examples/soundbank/synth/waveforms/src/000_sample.raw"
            )));
        }
        let mut synth = Synth::new(44_100, 0, Arc::new(patches), Arc::new(waveforms));
        assert_eq!(
            synth.control().get_current_patch().synth_config.mode,
            SynthMode::QuadPoly
        );
        synth.load_patch(0).unwrap();
        assert_eq!(
            synth.control().get_current_patch().synth_config.mode,
            SynthMode::QuadPoly
        );
    }

    #[test]
    fn fm_toggle_plays_all_four_notes_with_a_single_voice_patch() {
        let mut patch: Patch = serde_json::from_slice(include_bytes!(
            "../../examples/soundbank/synth/patches/original/bass.json"
        ))
        .unwrap();
        patch.fm_config.enabled = false;
        patch.flanger_config.enabled = false;
        for lfo in &mut patch.lfos {
            lfo.soundbank_index = 0;
        }
        let original_gains = patch.mixer_config.gain_voices;
        let mut patches = BoxedPatches::new();
        patches.add(BoxedPatch::new(patch));
        let mut waveforms = BoxedWaveforms::new();
        for _ in 0..55 {
            waveforms.add(BoxedWaveform::new(include_bytes!(
                "../../examples/soundbank/synth/waveforms/src/000_sample.raw"
            )));
        }
        let mut synth = Synth::new(44_100, 0, Arc::new(patches), Arc::new(waveforms));
        synth.control().set_fm_enabled(true);
        for note in 60..64 {
            synth.note_on(note, 127);
        }
        let velocities = synth.voice_velocities;
        for carrier in (0..8).step_by(2) {
            synth.voice_velocities.fill(0);
            synth.voice_velocities[carrier] = velocities[carrier];
            assert!(
                (0..4000).any(|_| synth.clock_and_output() != [0, 0]),
                "carrier {carrier} is silent"
            );
        }
        synth.control().set_fm_enabled(false);
        assert_eq!(
            synth.control().get_current_patch().mixer_config.gain_voices,
            original_gains
        );
    }

    #[test]
    fn fm_ratio_and_depth_controls_change_the_rendered_sound() {
        let mut patch: Patch = serde_json::from_slice(include_bytes!(
            "../../examples/soundbank/synth/patches/original/bass.json"
        ))
        .unwrap();
        patch.flanger_config.enabled = false;
        for lfo in &mut patch.lfos {
            lfo.soundbank_index = 0;
        }
        let mut patches = BoxedPatches::new();
        patches.add(BoxedPatch::new(patch));
        let mut waveforms = BoxedWaveforms::new();
        for _ in 0..55 {
            waveforms.add(BoxedWaveform::new(include_bytes!(
                "../../examples/soundbank/synth/waveforms/src/000_sample.raw"
            )));
        }
        let patches = Arc::new(patches);
        let waveforms = Arc::new(waveforms);
        let mut original = Synth::new(44_100, 0, Arc::clone(&patches), Arc::clone(&waveforms));
        let mut ratio = Synth::new(44_100, 0, Arc::clone(&patches), Arc::clone(&waveforms));
        let mut depth = Synth::new(44_100, 0, patches, waveforms);
        for synth in [&mut original, &mut ratio, &mut depth] {
            synth.control().set_fm_enabled(true);
            synth.note_on(60, 127);
        }
        ratio.control().adjust_fm_modulator_ratio(true);
        depth.control().adjust_fm_modulation_depth(true);
        let mut ratio_differs = false;
        let mut depth_differs = false;
        for _ in 0..4000 {
            let sample = original.clock_and_output();
            ratio_differs |= sample != ratio.clock_and_output();
            depth_differs |= sample != depth.clock_and_output();
        }
        assert!(ratio_differs);
        assert!(depth_differs);
    }

    #[test]
    fn quad_envelopes_split_shared_routes_without_losing_held_notes_or_patch_values() {
        let mut patch: Patch = serde_json::from_slice(include_bytes!(
            "../../examples/soundbank/synth/patches/original/bass.json"
        ))
        .unwrap();
        patch.synth_config.mode = SynthMode::QuadPoly;
        patch.fm_config.enabled = false;
        patch.routering_config.voices_to_envelop.fill(0);
        patch.envelops[0].attack_time = 0;
        patch.envelops[0].decay_time = 0;
        patch.envelops[0].sustain_level = 100;
        patch.envelops[0].release_time = 1;
        let mut patches = BoxedPatches::new();
        patches.add(BoxedPatch::new(patch));
        let mut waveforms = BoxedWaveforms::new();
        for _ in 0..55 {
            waveforms.add(BoxedWaveform::new(include_bytes!(
                "../../examples/soundbank/synth/waveforms/src/000_sample.raw"
            )));
        }
        let mut synth = Synth::new(44_100, 0, Arc::new(patches), Arc::new(waveforms));
        synth.note_on(60, 127);
        synth.note_on(64, 127);
        for _ in 0..4 {
            for envelope in &mut synth.envelops {
                envelope.clock_fixed();
            }
        }

        synth
            .control()
            .set_group_envelopes_reversed(VoiceGroup::First, true);
        synth
            .control()
            .change_group_envelopes(VoiceGroup::First, Some(250), None, Some(75), None);
        synth
            .control()
            .change_group_envelopes(VoiceGroup::Second, None, Some(300), None, Some(25));
        let saved = synth.control().get_current_patch();
        assert_eq!(saved.reversed_envelopes, 0b0101_0101);
        assert_eq!(
            saved.routering_config.voices_to_envelop,
            [0, 1, 2, 3, 4, 5, 6, 7]
        );
        for (i, env) in saved.envelops.iter().enumerate() {
            assert_eq!(env.attack_time, if i % 2 == 0 { 250 } else { 0 });
            assert_eq!(env.decay_time, if i % 2 == 0 { 0 } else { 300 });
            assert_eq!(env.sustain_level, if i % 2 == 0 { 75 } else { 100 });
            assert_eq!(env.release_time, if i % 2 == 0 { 1 } else { 25 });
        }
        synth
            .control()
            .set_group_envelopes_reversed(VoiceGroup::First, false);
        synth.note_off(60);
        for _ in 0..1_200 {
            for envelope in &mut synth.envelops {
                envelope.clock_fixed();
            }
        }
        assert_eq!(synth.envelops[0].clock_fixed(), 0);
        assert_eq!(synth.envelops[1].clock_fixed(), 0);
        assert!(synth.envelops[2].clock_fixed() > 0);
        assert!(synth.envelops[3].clock_fixed() > 0);
        synth.note_off(64);
        for _ in 0..1_200 {
            for envelope in &mut synth.envelops {
                envelope.clock_fixed();
            }
        }
        for env in &mut synth.envelops {
            assert_eq!(env.clock_fixed(), 0);
        }

        let mut buffer = [0; 512];
        let bytes = postcard::to_slice(&saved, &mut buffer).unwrap();
        let restored: Patch = postcard::from_bytes(bytes).unwrap();
        assert!(synth.control().replace_stored_patch(0, restored));
        synth.load_patch(0).unwrap();
        let loaded = synth.control().get_current_patch();
        assert_eq!(loaded.reversed_envelopes, saved.reversed_envelopes);
        for i in 0..8 {
            assert_eq!(
                loaded.envelops[i].attack_time,
                saved.envelops[i].attack_time
            );
            assert_eq!(loaded.envelops[i].decay_time, saved.envelops[i].decay_time);
            assert_eq!(
                loaded.envelops[i].sustain_level,
                saved.envelops[i].sustain_level
            );
            assert_eq!(
                loaded.envelops[i].release_time,
                saved.envelops[i].release_time
            );
        }
        assert_eq!(
            loaded.routering_config.voices_to_envelop,
            saved.routering_config.voices_to_envelop
        );
    }

    #[test]
    fn quad_voice_groups_edit_independently_and_survive_patch_reload() {
        let mut patch: Patch = serde_json::from_slice(include_bytes!(
            "../../examples/soundbank/synth/patches/original/bass.json"
        ))
        .unwrap();
        patch.synth_config.mode = SynthMode::QuadPoly;
        patch.fm_config.enabled = false;
        for voice in &mut patch.voices {
            voice.soundbank_index = 0;
            voice.noise = NoiseKind::None;
            voice.glide = false;
            voice.glide_rate = 0;
        }
        patch.mixer_config.gain_voices.fill(50);
        let mut patches = BoxedPatches::new();
        patches.add(BoxedPatch::new(patch));
        let mut waveforms = BoxedWaveforms::new();
        for _ in 0..55 {
            waveforms.add(BoxedWaveform::new(include_bytes!(
                "../../examples/soundbank/synth/waveforms/src/000_sample.raw"
            )));
        }
        let mut synth = Synth::new(44_100, 0, Arc::new(patches), Arc::new(waveforms));

        synth.control().change_voices(VoiceGroup::First, 1);
        synth
            .control()
            .change_voices_noise(VoiceGroup::First, NoiseKind::White);
        synth
            .control()
            .set_voices_glide_enabled(VoiceGroup::First, true);
        synth.control().set_voices_glide_time(VoiceGroup::First, 21);
        synth.control().change_voices_volume(VoiceGroup::First, 30);
        let first = synth.control().get_current_patch();
        for i in 0..8 {
            assert_eq!(
                first.voices[i].soundbank_index,
                if i % 2 == 0 { 1 } else { 0 }
            );
            assert_eq!(
                first.voices[i].noise,
                if i % 2 == 0 {
                    NoiseKind::White
                } else {
                    NoiseKind::None
                }
            );
            assert_eq!(first.voices[i].glide, i % 2 == 0);
            assert_eq!(first.voices[i].glide_rate, if i % 2 == 0 { 21 } else { 0 });
            assert_eq!(
                first.mixer_config.gain_voices[i],
                if i % 2 == 0 { 30 } else { 50 }
            );
        }

        synth.control().change_voices(VoiceGroup::Second, 1);
        synth
            .control()
            .change_voices_noise(VoiceGroup::Second, NoiseKind::Pink);
        synth
            .control()
            .set_voices_glide_enabled(VoiceGroup::Second, true);
        synth
            .control()
            .set_voices_glide_time(VoiceGroup::Second, 42);
        synth.control().change_voices_volume(VoiceGroup::Second, 70);
        let saved = synth.control().get_current_patch();
        let mut buffer = [0; 512];
        let encoded = postcard::to_slice(&saved, &mut buffer).unwrap();
        let restored: Patch = postcard::from_bytes(encoded).unwrap();
        assert!(synth.control().replace_stored_patch(0, restored));
        synth.control().change_all_voices_noise(NoiseKind::Brown);
        synth.load_patch(0).unwrap();
        let restored = synth.control().get_current_patch();
        for i in 0..8 {
            assert_eq!(restored.voices[i].soundbank_index, 1);
            assert_eq!(
                restored.voices[i].noise,
                if i % 2 == 0 {
                    NoiseKind::White
                } else {
                    NoiseKind::Pink
                }
            );
            assert!(restored.voices[i].glide);
            assert_eq!(
                restored.voices[i].glide_rate,
                if i % 2 == 0 { 21 } else { 42 }
            );
            assert_eq!(
                restored.mixer_config.gain_voices[i],
                if i % 2 == 0 { 30 } else { 70 }
            );
        }
        for note in 60..64 {
            synth.note_on(note, 127);
        }
        assert_eq!(
            synth.voice_velocities.iter().filter(|v| **v != 0).count(),
            8
        );

        synth
            .control()
            .set_voices_glide_enabled(VoiceGroup::Second, false);
        let changed = synth.control().get_current_patch();
        for (i, voice) in changed.voices.iter().enumerate() {
            assert_eq!(voice.glide, i % 2 == 0);
        }

        synth.control().change_all_voices_noise(NoiseKind::Brown);
        synth.control().change_all_voices_volume(40);
        let all = synth.control().get_current_patch();
        for i in 0..8 {
            assert_eq!(all.voices[i].noise, NoiseKind::Brown);
            assert_eq!(all.mixer_config.gain_voices[i], 40);
        }

        let mut fm_patch = all;
        fm_patch.fm_config.enabled = true;
        assert!(synth.control().replace_stored_patch(0, fm_patch));
        synth.load_patch(0).unwrap();
        let before = synth.control().get_current_patch();
        synth.control().change_all_voices_noise(NoiseKind::White);
        synth.control().set_glide_enabled(true);
        synth.control().change_all_voices_volume(20);
        let fm = synth.control().get_current_patch();
        for i in 0..8 {
            if i % 2 == 0 {
                assert_eq!(fm.voices[i].noise, NoiseKind::White);
                assert!(fm.voices[i].glide);
            } else {
                assert_eq!(fm.voices[i].noise, before.voices[i].noise);
                assert_eq!(fm.voices[i].glide, before.voices[i].glide);
            }
            assert_eq!(fm.mixer_config.gain_voices[i], 20);
        }
    }

    #[test]
    fn bipoly_groups_edit_both_notes_independently_and_survive_reload() {
        let mut patch: Patch = serde_json::from_slice(include_bytes!(
            "../../examples/soundbank/synth/patches/original/bass.json"
        ))
        .unwrap();
        patch.synth_config.mode = SynthMode::BiPoly;
        patch.fm_config.enabled = false;
        patch.routering_config.voices_to_envelop.fill(0);
        for voice in &mut patch.voices {
            voice.soundbank_index = 0;
            voice.glide = false;
            voice.glide_rate = 0;
            voice.noise = NoiseKind::None;
            voice.detune = 0;
            voice.freq_detune = 0;
        }
        for envelope in &mut patch.envelops {
            envelope.attack_time = 0;
            envelope.decay_time = 0;
            envelope.sustain_level = 100;
            envelope.release_time = 1;
        }
        let mut patches = BoxedPatches::new();
        patches.add(BoxedPatch::new(patch));
        let mut waveforms = BoxedWaveforms::new();
        for _ in 0..55 {
            waveforms.add(BoxedWaveform::new(include_bytes!(
                "../../examples/soundbank/synth/waveforms/src/000_sample.raw"
            )));
        }
        let mut synth = Synth::new(44_100, 0, Arc::new(patches), Arc::new(waveforms));
        let groups = [
            VoiceGroup::BiFirst,
            VoiceGroup::BiSecond,
            VoiceGroup::BiThird,
            VoiceGroup::BiFourth,
        ];
        let noises = [
            NoiseKind::None,
            NoiseKind::White,
            NoiseKind::Pink,
            NoiseKind::Brown,
        ];
        for (index, group) in groups.into_iter().enumerate() {
            synth.control().change_voices(group, (index % 2) as u8);
            synth.control().change_voices_noise(group, noises[index]);
            synth
                .control()
                .set_voices_glide_enabled(group, index % 2 != 0);
            synth
                .control()
                .set_voices_glide_time(group, 10 + index as u8);
            synth
                .control()
                .change_voices_volume(group, 30 + index as u8);
            synth.control().set_voices_detune(group, index as i8);
            synth
                .control()
                .set_voices_freq_detune(group, -(index as i8));
        }
        synth.note_on(60, 127);
        synth.note_on(64, 127);
        assert_eq!(&synth.active_note[..2], &[60, 64]);
        assert!(synth.voice_velocities.iter().all(|velocity| *velocity != 0));
        for (i, voice) in synth.voices.iter().enumerate() {
            let note = if i < 4 { 60 } else { 64 };
            let layer = i % 4;
            let expected = i32::from(super::super::MIDI2FREQ[note + layer]) - layer as i32 * 5;
            assert_eq!(voice.test_target_frequency(), expected as u16);
        }
        let before: [u16; 8] = core::array::from_fn(|i| synth.voices[i].test_target_frequency());
        synth.control().set_voices_detune(VoiceGroup::BiThird, 9);
        for (i, voice) in synth.voices.iter().enumerate() {
            if i % 4 == 2 {
                assert_ne!(voice.test_target_frequency(), before[i]);
            } else {
                assert_eq!(voice.test_target_frequency(), before[i]);
            }
        }
        synth.control().set_voices_detune(VoiceGroup::BiThird, 2);
        for _ in 0..4 {
            for envelope in &mut synth.envelops {
                envelope.clock_fixed();
            }
        }
        for (index, group) in groups.into_iter().enumerate() {
            synth.control().change_group_envelopes(
                group,
                Some(100 + index as u16),
                None,
                Some(70 + index as i16),
                None,
            );
        }
        let saved = synth.control().get_current_patch();
        assert_eq!(
            saved.routering_config.voices_to_envelop,
            [0, 1, 2, 3, 4, 5, 6, 7]
        );
        for (i, voice) in saved.voices.iter().enumerate() {
            let layer = i % 4;
            assert_eq!(voice.soundbank_index, (layer % 2) as u8);
            assert_eq!(voice.noise, noises[layer]);
            assert_eq!(voice.glide, layer % 2 != 0);
            assert_eq!(voice.glide_rate, 10 + layer as u8);
            assert_eq!(voice.detune, layer as i8);
            assert_eq!(voice.freq_detune, -(layer as i8));
            assert_eq!(saved.mixer_config.gain_voices[i], 30 + layer as u8);
            assert_eq!(saved.envelops[i].attack_time, 100 + layer as u16);
            assert_eq!(saved.envelops[i].sustain_level, 70 + layer as i16);
        }
        synth.note_off(60);
        for _ in 0..1_200 {
            for envelope in &mut synth.envelops {
                envelope.clock_fixed();
            }
        }
        for i in 0..4 {
            assert_eq!(synth.envelops[i].clock_fixed(), 0);
            assert!(synth.envelops[i + 4].clock_fixed() > 0);
        }
        synth.note_off(64);
        let mut buffer = [0; 512];
        let bytes = postcard::to_slice(&saved, &mut buffer).unwrap();
        let restored: Patch = postcard::from_bytes(bytes).unwrap();
        assert!(synth.control().replace_stored_patch(0, restored));
        synth.load_patch(0).unwrap();
        let loaded = synth.control().get_current_patch();
        for i in 0..8 {
            assert_eq!(
                loaded.voices[i].soundbank_index,
                saved.voices[i].soundbank_index
            );
            assert_eq!(loaded.voices[i].noise, saved.voices[i].noise);
            assert_eq!(loaded.voices[i].glide, saved.voices[i].glide);
            assert_eq!(loaded.voices[i].glide_rate, saved.voices[i].glide_rate);
            assert_eq!(loaded.voices[i].detune, saved.voices[i].detune);
            assert_eq!(loaded.voices[i].freq_detune, saved.voices[i].freq_detune);
            assert_eq!(
                loaded.mixer_config.gain_voices[i],
                saved.mixer_config.gain_voices[i]
            );
            assert_eq!(
                loaded.envelops[i].attack_time,
                saved.envelops[i].attack_time
            );
            assert_eq!(
                loaded.envelops[i].sustain_level,
                saved.envelops[i].sustain_level
            );
        }
    }

    #[test]
    fn mono_layers_edit_one_oscillator_and_envelope_at_a_time() {
        let mut patch: Patch = serde_json::from_slice(include_bytes!(
            "../../examples/soundbank/synth/patches/original/bass.json"
        ))
        .unwrap();
        patch.synth_config.mode = SynthMode::Mono;
        patch.fm_config.enabled = false;
        patch.routering_config.voices_to_envelop.fill(0);
        for voice in &mut patch.voices {
            voice.soundbank_index = 0;
            voice.glide = false;
            voice.detune = 0;
            voice.freq_detune = 0;
        }
        for envelope in &mut patch.envelops {
            envelope.attack_time = 0;
            envelope.decay_time = 0;
            envelope.sustain_level = 100;
            envelope.release_time = 1;
        }
        let mut patches = BoxedPatches::new();
        patches.add(BoxedPatch::new(patch));
        let mut waveforms = BoxedWaveforms::new();
        for _ in 0..55 {
            waveforms.add(BoxedWaveform::new(include_bytes!(
                "../../examples/soundbank/synth/waveforms/src/000_sample.raw"
            )));
        }
        let mut synth = Synth::new(44_100, 0, Arc::new(patches), Arc::new(waveforms));
        synth.note_on(60, 127);
        assert_eq!(synth.active_note[0], 60);
        assert!(synth.voice_velocities.iter().all(|velocity| *velocity != 0));
        for _ in 0..4 {
            for envelope in &mut synth.envelops {
                envelope.clock_fixed();
            }
        }
        let groups = [
            VoiceGroup::MonoFirst,
            VoiceGroup::MonoSecond,
            VoiceGroup::MonoThird,
            VoiceGroup::MonoFourth,
            VoiceGroup::MonoFifth,
            VoiceGroup::MonoSixth,
            VoiceGroup::MonoSeventh,
            VoiceGroup::MonoEighth,
        ];
        let noises = [
            NoiseKind::None,
            NoiseKind::White,
            NoiseKind::Pink,
            NoiseKind::Brown,
        ];
        for (index, group) in groups.into_iter().enumerate() {
            let before: [u16; 8] =
                core::array::from_fn(|i| synth.voices[i].test_target_frequency());
            synth.control().set_voices_detune(group, index as i8 + 1);
            for (i, frequency) in before.into_iter().enumerate() {
                if i == index {
                    assert_ne!(synth.voices[i].test_target_frequency(), frequency);
                } else {
                    assert_eq!(synth.voices[i].test_target_frequency(), frequency);
                }
            }
            synth
                .control()
                .set_voices_freq_detune(group, -(index as i8));
            synth.control().change_voices(group, (index % 2) as u8);
            synth
                .control()
                .change_voices_noise(group, noises[index % 4]);
            synth
                .control()
                .set_voices_glide_enabled(group, index % 2 != 0);
            synth
                .control()
                .set_voices_glide_time(group, 10 + index as u8);
            synth
                .control()
                .change_voices_volume(group, 30 + index as u8);
            synth.control().change_group_envelopes(
                group,
                Some(100 + index as u16),
                None,
                Some(70 + index as i16),
                None,
            );
        }
        let saved = synth.control().get_current_patch();
        assert_eq!(
            saved.routering_config.voices_to_envelop,
            [0, 1, 2, 3, 4, 5, 6, 7]
        );
        for i in 0..8 {
            assert_eq!(saved.voices[i].soundbank_index, (i % 2) as u8);
            assert_eq!(saved.voices[i].noise, noises[i % 4]);
            assert_eq!(saved.voices[i].glide, i % 2 != 0);
            assert_eq!(saved.voices[i].glide_rate, 10 + i as u8);
            assert_eq!(saved.voices[i].detune, i as i8 + 1);
            assert_eq!(saved.voices[i].freq_detune, -(i as i8));
            assert_eq!(saved.mixer_config.gain_voices[i], 30 + i as u8);
            assert_eq!(saved.envelops[i].attack_time, 100 + i as u16);
            assert_eq!(saved.envelops[i].sustain_level, 70 + i as i16);
            assert!(synth.envelops[i].clock_fixed() > 0);
        }
        synth.note_off(60);
        for _ in 0..1_200 {
            for envelope in &mut synth.envelops {
                envelope.clock_fixed();
            }
        }
        assert!(synth
            .envelops
            .iter_mut()
            .all(|envelope| envelope.clock_fixed() == 0));
        let mut buffer = [0; 512];
        let bytes = postcard::to_slice(&saved, &mut buffer).unwrap();
        let restored: Patch = postcard::from_bytes(bytes).unwrap();
        assert!(synth.control().replace_stored_patch(0, restored));
        synth.load_patch(0).unwrap();
        let loaded = synth.control().get_current_patch();
        for i in 0..8 {
            assert_eq!(
                loaded.voices[i].soundbank_index,
                saved.voices[i].soundbank_index
            );
            assert_eq!(loaded.voices[i].noise, saved.voices[i].noise);
            assert_eq!(loaded.voices[i].glide, saved.voices[i].glide);
            assert_eq!(loaded.voices[i].glide_rate, saved.voices[i].glide_rate);
            assert_eq!(loaded.voices[i].detune, saved.voices[i].detune);
            assert_eq!(loaded.voices[i].freq_detune, saved.voices[i].freq_detune);
            assert_eq!(
                loaded.mixer_config.gain_voices[i],
                saved.mixer_config.gain_voices[i]
            );
            assert_eq!(
                loaded.envelops[i].attack_time,
                saved.envelops[i].attack_time
            );
            assert_eq!(
                loaded.envelops[i].sustain_level,
                saved.envelops[i].sustain_level
            );
        }
    }

    #[test]
    fn changing_mode_clears_notes_and_saved_patch_preserves_all_modes() {
        let mut patch: Patch = serde_json::from_slice(include_bytes!(
            "../../examples/soundbank/synth/patches/original/bass.json"
        ))
        .unwrap();
        patch.synth_config.mode = SynthMode::BiPoly;
        patch.fm_config.enabled = false;
        let mut patches = BoxedPatches::new();
        patches.add(BoxedPatch::new(patch));
        let mut waveforms = BoxedWaveforms::new();
        for _ in 0..55 {
            waveforms.add(BoxedWaveform::new(include_bytes!(
                "../../examples/soundbank/synth/waveforms/src/000_sample.raw"
            )));
        }
        let mut synth = Synth::new(44_100, 0, Arc::new(patches), Arc::new(waveforms));
        assert_eq!(
            synth.control().get_current_patch().synth_config.mode,
            SynthMode::BiPoly
        );

        for mode in [
            SynthMode::Mono,
            SynthMode::BiPoly,
            SynthMode::QuadPoly,
            SynthMode::OctoPoly,
        ] {
            synth.note_on(60, 127);
            synth.control().set_mode(mode);
            assert_eq!(synth.active_note, [0; 8]);
            assert_eq!(synth.voice_velocities, [0; 8]);

            synth.note_on(60, 127);
            assert_eq!(
                synth
                    .voice_velocities
                    .iter()
                    .filter(|velocity| **velocity != 0)
                    .count(),
                mode.voices_per_note()
            );
            synth.control().set_mode(mode);
            assert_eq!(synth.active_note[0], 60);
            for note in 61..69 {
                synth.note_on(note, 127);
            }
            assert_eq!(
                synth.active_note.iter().filter(|note| **note != 0).count(),
                mode.max_active_notes()
            );
            synth.all_note_off();

            let saved = synth.control().get_current_patch();
            let mut buffer = [0; 512];
            let encoded = postcard::to_slice(&saved, &mut buffer).unwrap();
            let restored: Patch = postcard::from_bytes(encoded).unwrap();
            assert_eq!(restored.synth_config.mode, mode);
            assert!(synth.control().replace_stored_patch(0, restored));
            let other = if mode == SynthMode::Mono {
                SynthMode::OctoPoly
            } else {
                SynthMode::Mono
            };
            synth.control().set_mode(other);
            synth.load_patch(0).unwrap();
            assert_eq!(synth.control().get_current_patch().synth_config.mode, mode);
        }

        let mut fm_patch = synth.control().get_current_patch();
        fm_patch.fm_config.enabled = true;
        assert!(synth.control().replace_stored_patch(0, fm_patch));
        synth.load_patch(0).unwrap();
        for mode in [
            SynthMode::Mono,
            SynthMode::BiPoly,
            SynthMode::QuadPoly,
            SynthMode::OctoPoly,
        ] {
            synth.control().set_mode(mode);
            assert_eq!(
                synth.control().get_current_patch().synth_config.mode,
                SynthMode::QuadPoly
            );
            for note in 60..68 {
                synth.note_on(note, 127);
            }
            assert_eq!(
                synth.active_note.iter().filter(|note| **note != 0).count(),
                4
            );
            synth.all_note_off();
        }
    }
}
