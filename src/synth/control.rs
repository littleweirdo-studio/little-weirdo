//! Live parameter controls for [`super::Synth`].
//!
//! Audio rendering and note events remain on `Synth`; callers can use
//! [`Synth::control`](super::Synth::control) to access live adjustments through
//! this separate interface.

use super::Synth;
use crate::synth::patch::{Patch, SoundSource, SynthConfiguration, SynthMode};
extern crate alloc;

mod effects;
mod envelopes;
mod filter;
mod fm;
mod lfo;
mod mixer;
mod voices;

#[cfg(test)]
mod tests;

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
            envelops: core::array::from_fn(|i| self.synth.envelops[i].configuration),
            lfos: core::array::from_fn(|i| self.synth.lfo[i].get_lfo_config()),
            filter_config: self.synth.internal_filter_config,
            mixer_config: self.synth.mixer.config,
            overdrive_config: self.synth.overdrive.config,
            bitcrunch_config: self.synth.bitcrunch.config,
            noise_gate: self.synth.noise_gate_config,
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
            logarithmic_envelopes: self.synth.envelops.iter().enumerate().fold(
                0,
                |mask, (index, envelope)| {
                    mask | (u8::from(
                        envelope.curve() == super::envelope::EnvelopeCurve::Logarithmic,
                    ) << index)
                },
            ),
            lfo_to_filter_amount: self.synth.router.lfo_filter_amount,
            waveform_banks: super::patch::WaveformBanks {
                voices: core::array::from_fn(|i| {
                    if self.synth.fm_config.enabled {
                        self.synth.non_fm_waveform_banks[i]
                    } else {
                        self.synth.voices[i].waveform_bank()
                    }
                }),
                lfos: core::array::from_fn(|i| self.synth.lfo[i].waveform_bank()),
                fm_carrier: self.synth.fm_carrier_waveform_bank,
                fm_modulator: self.synth.fm_modulator_waveform_bank,
            },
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
}
