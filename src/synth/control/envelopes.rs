//! Envelope shape controls and routing helpers.

use super::{SynthControl, VoiceGroup};
use crate::synth::envelope::EnvelopeCurve;

impl SynthControl<'_> {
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

    /// Changes the timed envelope curve for a voice group without restarting notes.
    pub fn set_group_envelope_curve(&mut self, group: VoiceGroup, curve: EnvelopeCurve) {
        if group != VoiceGroup::All {
            self.split_envelope_routes();
        }
        for (index, envelope) in self.synth.envelops.iter_mut().enumerate() {
            if group.contains(index) {
                envelope.set_curve(curve);
            }
        }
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
}
