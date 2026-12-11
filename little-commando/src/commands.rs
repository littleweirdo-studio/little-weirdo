//! Audio-thread command dispatch.

use crate::{AudioCommand, EffectParameter, EffectToggle, EnvelopeParameter, FmParameter};
use little_weirdo::synth;
use midi_control::MidiMessage;

pub(crate) fn process_command(synth: &mut synth::Synth, command: AudioCommand) {
    match command {
        AudioCommand::Midi(message) => match message {
            MidiMessage::NoteOn(_, event) => synth.note_on(event.key, event.value),
            MidiMessage::NoteOff(_, event) => synth.note_off(event.key),
            _ => {}
        },
        AudioCommand::NoteOn(note, velocity) => synth.note_on(note, velocity),
        AudioCommand::NoteOff(note) => synth.note_off(note),
        AudioCommand::AdjustFm(parameter, clockwise) => {
            let mut control = synth.control();
            match parameter {
                FmParameter::CarrierWaveform => control.adjust_fm_carrier_waveform(clockwise),
                FmParameter::ModulatorWaveform => control.adjust_fm_modulator_waveform(clockwise),
                FmParameter::ModulatorRatio => control.adjust_fm_modulator_ratio(clockwise),
                FmParameter::ModulationDepth => control.adjust_fm_modulation_depth(clockwise),
            }
        }
        AudioCommand::AdjustEffect(parameter, clockwise) => {
            let mut control = synth.control();
            match parameter {
                EffectParameter::DelayTime => control.adjust_delay_time(clockwise),
                EffectParameter::DelayMix => control.adjust_delay_mix(clockwise),
                EffectParameter::DelayFeedback => control.adjust_delay_feedback(clockwise),
                EffectParameter::FlangerBaseDelay => control.adjust_flanger_base_delay(clockwise),
                EffectParameter::FlangerDepth => control.adjust_flanger_depth(clockwise),
                EffectParameter::FlangerRate => control.adjust_flanger_rate(clockwise),
                EffectParameter::FlangerMix => control.adjust_flanger_mix(clockwise),
                EffectParameter::FilterCutoff => control.adjust_filter_cutoff(clockwise),
                EffectParameter::FilterResonance => control.adjust_filter_resonance(clockwise),
                EffectParameter::FilterKind => control.cycle_filter_kind(clockwise),
                EffectParameter::FilterSlope => control.cycle_filter_slope(),
                EffectParameter::DistortionKind => control.cycle_overdrive_kind(clockwise),
                EffectParameter::DistortionThreshold => {
                    control.adjust_overdrive_threshold(clockwise)
                }
            }
        }
        AudioCommand::SelectFilter(external) => synth.control().set_external_filter(external),
        AudioCommand::ToggleEffect(effect) => {
            let mut control = synth.control();
            match effect {
                EffectToggle::Delay => control.toggle_delay(),
                EffectToggle::Flanger => control.toggle_flanger(),
                EffectToggle::Filter => control.toggle_filter(),
                EffectToggle::Distortion => control.toggle_overdrive(),
            }
        }
        AudioCommand::SetEnvelope(parameter, value) => {
            let mut control = synth.control();
            match parameter {
                EnvelopeParameter::Attack => {
                    control.change_all_envelopes(Some(value), None, None, None)
                }
                EnvelopeParameter::Decay => {
                    control.change_all_envelopes(None, Some(value), None, None)
                }
                EnvelopeParameter::Sustain => {
                    control.change_all_envelopes(None, None, Some(value as i16), None)
                }
                EnvelopeParameter::Release => {
                    control.change_all_envelopes(None, None, None, Some(value))
                }
            }
        }
        AudioCommand::ToggleFm(enabled) => {
            let mut control = synth.control();
            control.set_fm_enabled(enabled);
        }
        AudioCommand::ChangeVoice(voice_id) => {
            let mut control = synth.control();
            control.change_all_voices(voice_id);
        }
        AudioCommand::ToggleGlide(enabled) => {
            let mut control = synth.control();
            control.set_glide_enabled(enabled);
        }

        AudioCommand::AdjustGlide(glide_time) => {
            let mut control = synth.control();
            control.set_glide_time(glide_time);
        }

        AudioCommand::ChangeNoise(noise) => {
            let mut control = synth.control();
            control.change_all_voices_noise(noise);
        }
        AudioCommand::AdjustMainVolume(value) => {
            let mut control = synth.control();
            control.change_main_volume(value);
        }
        AudioCommand::AdjustVoiceVolume(value) => {
            let mut control = synth.control();
            control.change_all_voices_volume(value);
        }
        AudioCommand::LoadPatch(value) => {
            // An unplayable patch is rejected and the current one stays loaded.
            let _ = synth.load_patch(value);
        }
        AudioCommand::AdjustLFO(id, waveform, time) => {
            let mut control = synth.control();
            control.change_lfo(id, waveform, time);
        }
        AudioCommand::AdjustRoutingLFO(lfo_filter, lfo_freq, lfo_freq_amount) => {
            let mut control = synth.control();
            control.change_lfo_routing(lfo_filter, lfo_freq, lfo_freq_amount);
        }
    }
}
