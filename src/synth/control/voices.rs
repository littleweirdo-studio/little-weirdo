//! Voice waveform, noise, detune, gain and glide controls.

use super::{SynthControl, VoiceGroup};
use crate::synth::{AMOUNT_OF_VOICES, noise::NoiseKind};

impl SynthControl<'_> {
    /// Find the next populated waveform slot across all banks.
    pub fn step_waveform(&self, current: u16, clockwise: bool) -> Option<u16> {
        self.synth
            .waveforms
            .step(current, clockwise)
            .filter(|index| *index < 500)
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
            self.synth.fm_carrier_waveform_bank = 0;
            for voice in self.synth.voices.iter_mut().step_by(2) {
                voice.set_waveform_bank(0);
                voice.change_waveform(voice_id);
            }
            return true;
        }
        for i in 0..AMOUNT_OF_VOICES {
            if group.contains(i) {
                let mut config = self.synth.voices[i].config;
                config.soundbank_index = voice_id;
                self.synth.voices[i].reload(config);
                self.synth.voices[i].set_waveform_bank(0);
            }
        }
        true
    }

    /// Change the waveform of the selected oscillator group using bank and slot.
    pub fn change_voices_banked(&mut self, group: VoiceGroup, bank: u8, slot: u8) -> bool {
        if self.synth.sample_voices.is_some() {
            return false;
        }
        if bank >= 5
            || slot >= 100
            || self
                .synth
                .waveforms
                .get(u16::from(bank) * 100 + u16::from(slot))
                .is_none()
        {
            return false;
        }
        if self.synth.fm_config.enabled {
            self.synth.fm_config.carrier_waveform = slot;
            self.synth.fm_carrier_waveform_bank = bank;
            for voice in self.synth.voices.iter_mut().step_by(2) {
                voice.set_waveform_bank(bank);
                voice.change_waveform(slot);
            }
            return true;
        }
        for i in 0..AMOUNT_OF_VOICES {
            if !group.contains(i) || (self.synth.fm_config.enabled && i % 2 == 1) {
                continue;
            }
            let mut config = self.synth.voices[i].config;
            config.soundbank_index = slot;
            self.synth.voices[i].reload(config);
            self.synth.voices[i].set_waveform_bank(bank);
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
}
