//! Audio-thread command dispatch.

use crate::{
    AudioCommand, EditCommand, EditFeedback, EffectParameter, EffectToggle, EnvelopeParameter,
    FmParameter,
};
use little_weirdo::synth;
use midi_control::MidiMessage;

pub(crate) fn process_command(
    synth: &mut synth::Synth,
    command: AudioCommand,
) -> Option<EditFeedback> {
    match command {
        AudioCommand::Edit(command) => {
            let accepted = process_edit(synth, command);
            return Some(EditFeedback { command, accepted });
        }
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
                EffectToggle::Bitcrunch => control.toggle_bitcrunch(),
            }
        }
        AudioCommand::SetBitcrunchQuantize(value) => {
            synth.control().set_bitcrunch_quantize_step(value);
        }
        AudioCommand::SetBitcrunchHold(value) => {
            synth.control().set_bitcrunch_sample_hold_interval(value);
        }
        AudioCommand::AdjustMainVolume(value) => {
            let mut control = synth.control();
            control.change_main_volume(value);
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
    None
}

fn process_edit(synth: &mut synth::Synth, command: EditCommand) -> bool {
    if let EditCommand::LoadPatch(index) = command {
        if synth.load_patch(index).is_err() {
            return false;
        }
        // A new patch can change voice allocation, so release MIDI notes too.
        synth.all_note_off();
        return true;
    }
    let mut control = synth.control();
    if control.fm_settings().0
        && matches!(
            command,
            EditCommand::ChangeVoice(..)
                | EditCommand::ToggleGlide(..)
                | EditCommand::AdjustGlide(..)
                | EditCommand::ChangeNoise(..)
                | EditCommand::Detune(..)
                | EditCommand::FrequencyDetune(..)
        )
    {
        return false;
    }
    match command {
        EditCommand::LoadPatch(_) => false,
        EditCommand::SetMode(mode) => {
            if control.fm_settings().0 {
                return false;
            }
            control.set_mode(mode);
            true
        }
        EditCommand::ToggleFm(enabled) => control.set_fm_enabled(enabled),
        EditCommand::ChangeVoice(group, waveform) => control.change_voices(group, waveform),
        EditCommand::ToggleGlide(group, enabled) => {
            control.set_voices_glide_enabled(group, enabled)
        }
        EditCommand::AdjustGlide(group, rate) => control.set_voices_glide_time(group, rate),
        EditCommand::ChangeNoise(group, noise) => control.change_voices_noise(group, noise),
        EditCommand::Detune(group, value) => control.set_voices_detune(group, value),
        EditCommand::FrequencyDetune(group, value) => control.set_voices_freq_detune(group, value),
        EditCommand::VoiceVolume(group, value) => {
            control.change_voices_volume(group, value);
            true
        }
        EditCommand::ReverseEnvelope(group, reversed) => {
            control.set_group_envelopes_reversed(group, reversed);
            true
        }
        EditCommand::SetEnvelopeCurve(group, curve) => {
            control.set_group_envelope_curve(group, curve);
            true
        }
        EditCommand::SetEnvelope(group, parameter, value) => {
            let (attack, decay, sustain, release) = match parameter {
                EnvelopeParameter::Attack => (Some(value), None, None, None),
                EnvelopeParameter::Decay => (None, Some(value), None, None),
                EnvelopeParameter::Sustain => (None, None, Some(value.min(100) as i16), None),
                EnvelopeParameter::Release => (None, None, None, Some(value)),
            };
            control.change_group_envelopes(group, attack, decay, sustain, release);
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::Editor;
    use little_weirdo::synth::{
        control::VoiceGroup,
        data::{
            patches::{BoxedPatch, BoxedPatches},
            waveforms::{BoxedWaveform, BoxedWaveforms},
        },
        patch::{Patch, SoundSource, SynthMode},
        sample_voice::{BoxedSample, BoxedSamples, SampleVoiceConfig},
    };
    use std::sync::Arc;

    fn patch() -> Patch {
        serde_json::from_str(include_str!("../soundbank/synth/patches/piano.json")).unwrap()
    }

    fn synth(patches: Vec<Patch>) -> synth::Synth {
        let mut bank = BoxedPatches::new();
        for patch in patches {
            bank.add(BoxedPatch::new(patch));
        }
        let mut waves = BoxedWaveforms::new();
        for _ in 0..55 {
            waves.add(BoxedWaveform::new(include_bytes!(
                "../../examples/soundbank/synth/waveforms/src/000_sample.raw"
            )));
        }
        let mut samples = BoxedSamples::new();
        samples.add(BoxedSample::new(vec![0; 128]));
        synth::Synth::with_samples(
            44_100,
            0,
            Arc::new(bank),
            Arc::new(waves),
            Arc::new(samples),
        )
        .unwrap()
    }

    fn edit(synth: &mut synth::Synth, command: EditCommand) -> bool {
        process_command(synth, AudioCommand::Edit(command))
            .unwrap()
            .accepted
    }

    #[test]
    fn bitcrunch_menu_edits_the_synth_and_saved_patch() {
        let mut initial = patch();
        initial.bitcrunch_config.enabled = false;
        initial.bitcrunch_config.quantize_step = 256;
        initial.bitcrunch_config.sample_hold_interval = 4;
        let mut panel = crate::test_support::panel(initial.clone());
        panel.menu = crate::Menu::Effects;
        let mut synth = synth(vec![initial]);
        let (audio_tx, audio_rx) = std::sync::mpsc::channel();
        let (device_tx, _device_rx) = std::sync::mpsc::channel();

        for row in 18..=20 {
            panel.selected = row;
            crate::input::adjust_selected(&mut panel, &audio_tx, &device_tx, true).unwrap();
            process_command(&mut synth, audio_rx.try_recv().unwrap());
        }
        assert_eq!(synth.control().bitcrunch_settings(), (true, 512, 5));
        let saved = synth.control().get_current_patch();
        let json = serde_json::to_string(&saved).unwrap();
        let restored: Patch = serde_json::from_str(&json).unwrap();
        let mut buffer = [0; 2048];
        let bytes = postcard::to_slice(&restored, &mut buffer).unwrap();
        let restored: Patch = postcard::from_bytes(bytes).unwrap();
        assert!(synth.control().replace_stored_patch(0, restored));
        synth.load_patch(0).unwrap();
        assert_eq!(synth.control().bitcrunch_settings(), (true, 512, 5));

        panel.selected = 18;
        crate::input::adjust_selected(&mut panel, &audio_tx, &device_tx, false).unwrap();
        process_command(&mut synth, audio_rx.try_recv().unwrap());
        assert_eq!(synth.control().bitcrunch_settings(), (false, 512, 5));
    }

    #[test]
    fn commands_edit_only_selected_layers_for_each_mode() {
        let cases: &[(SynthMode, &[usize])] = &[
            (SynthMode::Mono, &[0]),
            (SynthMode::BiPoly, &[0, 4]),
            (SynthMode::QuadPoly, &[0, 2, 4, 6]),
            (SynthMode::OctoPoly, &[0, 1, 2, 3, 4, 5, 6, 7]),
        ];
        for (mode, expected) in cases {
            let mut initial = patch();
            initial.synth_config.mode = *mode;
            initial.fm_config.enabled = false;
            for voice in &mut initial.voices {
                voice.soundbank_index = 0;
            }
            for env in &mut initial.envelops {
                env.attack_time = 50;
            }
            initial.routering_config.voices_to_envelop.fill(0);
            let mut synth = synth(vec![initial]);
            let mut editor = Editor::new(synth.control().get_current_patch());
            editor.step_layer(true);
            let group = editor.group();
            assert!(edit(&mut synth, EditCommand::ChangeVoice(group, 1)));
            assert!(edit(
                &mut synth,
                EditCommand::SetEnvelope(group, EnvelopeParameter::Attack, 250)
            ));
            assert!(edit(&mut synth, EditCommand::VoiceVolume(group, 37)));
            assert!(edit(
                &mut synth,
                EditCommand::SetEnvelopeCurve(
                    group,
                    little_weirdo::synth::envelope::EnvelopeCurve::Logarithmic
                )
            ));
            let saved = synth.control().get_current_patch();
            for i in 0..8 {
                assert_eq!(
                    saved.voices[i].soundbank_index,
                    u8::from(expected.contains(&i))
                );
                assert_eq!(
                    saved.envelops[i].attack_time,
                    if expected.contains(&i) { 250 } else { 50 }
                );
                if expected.contains(&i) {
                    assert_eq!(saved.mixer_config.gain_voices[i], 37);
                }
                assert_eq!(
                    saved.logarithmic_envelopes & (1 << i) != 0,
                    expected.contains(&i)
                );
            }
            let json = serde_json::to_string(&saved).unwrap();
            let json_patch: Patch = serde_json::from_str(&json).unwrap();
            let mut buffer = [0; 2048];
            let bytes = postcard::to_slice(&json_patch, &mut buffer).unwrap();
            let restored: Patch = postcard::from_bytes(bytes).unwrap();
            assert!(synth.control().replace_stored_patch(0, restored));
            synth.load_patch(0).unwrap();
            let reloaded = synth.control().get_current_patch();
            assert_eq!(reloaded.synth_config.mode, *mode);
            assert_eq!(reloaded.logarithmic_envelopes, saved.logarithmic_envelopes);
            for i in 0..8 {
                assert_eq!(
                    reloaded.voices[i].soundbank_index,
                    saved.voices[i].soundbank_index
                );
                assert_eq!(
                    reloaded.envelops[i].attack_time,
                    saved.envelops[i].attack_time
                );
                assert_eq!(
                    reloaded.mixer_config.gain_voices[i],
                    saved.mixer_config.gain_voices[i]
                );
            }
        }
    }

    #[test]
    fn envelope_curve_commands_preserve_layers_and_roundtrip() {
        use little_weirdo::synth::envelope::EnvelopeCurve;
        let mut initial = patch();
        initial.synth_config.mode = SynthMode::QuadPoly;
        initial.logarithmic_envelopes = 0;
        let mut synth = synth(vec![initial]);
        assert!(edit(
            &mut synth,
            EditCommand::SetEnvelopeCurve(VoiceGroup::First, EnvelopeCurve::Logarithmic)
        ));
        let saved = synth.control().get_current_patch();
        assert_eq!(saved.logarithmic_envelopes, 0b0101_0101);
        let json = serde_json::to_string(&saved).unwrap();
        let decoded: Patch = serde_json::from_str(&json).unwrap();
        let mut buffer = [0; 2048];
        let bytes = postcard::to_slice(&decoded, &mut buffer).unwrap();
        let decoded = Patch::from_postcard(bytes).unwrap();
        assert_eq!(decoded.logarithmic_envelopes, 0b0101_0101);
        assert!(synth.control().replace_stored_patch(0, decoded));
        synth.load_patch(0).unwrap();
        assert_eq!(
            synth.control().get_current_patch().logarithmic_envelopes,
            0b0101_0101
        );
        assert!(edit(
            &mut synth,
            EditCommand::SetEnvelopeCurve(VoiceGroup::All, EnvelopeCurve::Linear)
        ));
        assert_eq!(synth.control().get_current_patch().logarithmic_envelopes, 0);
    }

    #[test]
    fn reversed_envelopes_follow_layer_groups_and_survive_patch_roundtrips() {
        let mut initial = patch();
        initial.synth_config.mode = SynthMode::QuadPoly;
        initial.reversed_envelopes = 0;
        let mut synth = synth(vec![initial]);
        assert!(edit(
            &mut synth,
            EditCommand::ReverseEnvelope(VoiceGroup::First, true)
        ));
        let saved = synth.control().get_current_patch();
        assert_eq!(saved.reversed_envelopes, 0b0101_0101);
        let json = serde_json::to_string(&saved).unwrap();
        let restored: Patch = serde_json::from_str(&json).unwrap();
        let mut buffer = [0; 2048];
        let bytes = postcard::to_slice(&restored, &mut buffer).unwrap();
        let restored: Patch = postcard::from_bytes(bytes).unwrap();
        assert!(synth.control().replace_stored_patch(0, restored));
        synth.load_patch(0).unwrap();
        assert_eq!(
            synth.control().get_current_patch().reversed_envelopes,
            0b0101_0101
        );
        assert!(edit(
            &mut synth,
            EditCommand::ReverseEnvelope(VoiceGroup::All, true)
        ));
        assert!(edit(
            &mut synth,
            EditCommand::ReverseEnvelope(VoiceGroup::Second, false)
        ));
        assert_eq!(
            synth.control().get_current_patch().reversed_envelopes,
            0b0101_0101
        );
    }

    #[test]
    fn reverse_control_is_available_for_fm_and_sample_patches() {
        let mut sample = patch();
        sample.source = SoundSource::Samples(SampleVoiceConfig {
            sample_id: 0,
            is_drums: false,
            loop_start: 0,
            loop_end: 0,
            one_shot: true,
            base_key: 60,
        });
        let mut fm = patch();
        fm.fm_config.enabled = true;
        let mut synth = synth(vec![fm, sample]);
        for index in 0..=1 {
            assert!(edit(&mut synth, EditCommand::LoadPatch(index)));
            assert!(edit(
                &mut synth,
                EditCommand::ReverseEnvelope(VoiceGroup::All, true)
            ));
            assert_eq!(
                synth.control().get_current_patch().reversed_envelopes,
                u8::MAX
            );
            assert!(edit(
                &mut synth,
                EditCommand::ReverseEnvelope(VoiceGroup::All, false)
            ));
            assert_eq!(synth.control().get_current_patch().reversed_envelopes, 0);
            assert!(edit(
                &mut synth,
                EditCommand::SetEnvelopeCurve(
                    VoiceGroup::All,
                    little_weirdo::synth::envelope::EnvelopeCurve::Logarithmic
                )
            ));
            assert_eq!(
                synth.control().get_current_patch().logarithmic_envelopes,
                u8::MAX
            );
            assert!(edit(
                &mut synth,
                EditCommand::SetEnvelopeCurve(
                    VoiceGroup::All,
                    little_weirdo::synth::envelope::EnvelopeCurve::Linear
                )
            ));
            assert_eq!(synth.control().get_current_patch().logarithmic_envelopes, 0);
        }
    }

    #[test]
    fn rejected_sample_load_and_sample_or_fm_oscillator_edits_do_not_change_state() {
        let mut invalid = patch();
        invalid.source = SoundSource::Samples(SampleVoiceConfig {
            sample_id: 99,
            is_drums: false,
            loop_start: 0,
            loop_end: 0,
            one_shot: true,
            base_key: 60,
        });
        let mut valid = invalid.clone();
        if let SoundSource::Samples(ref mut config) = valid.source {
            config.sample_id = 0;
        }
        let mut synth = synth(vec![patch(), invalid, valid]);
        assert!(!edit(&mut synth, EditCommand::LoadPatch(1)));
        assert_eq!(synth.control().source(), SoundSource::Oscillators);
        assert!(edit(&mut synth, EditCommand::ToggleFm(true)));
        assert!(!edit(&mut synth, EditCommand::SetMode(SynthMode::Mono)));
        assert!(!edit(
            &mut synth,
            EditCommand::ChangeVoice(VoiceGroup::All, 2)
        ));
        assert_eq!(
            synth.control().get_current_patch().synth_config.mode,
            SynthMode::QuadPoly
        );
        assert!(edit(&mut synth, EditCommand::LoadPatch(2)));
        assert!(!edit(&mut synth, EditCommand::ToggleFm(true)));
        assert!(!edit(
            &mut synth,
            EditCommand::ChangeVoice(VoiceGroup::All, 2)
        ));
        assert!(edit(&mut synth, EditCommand::SetMode(SynthMode::BiPoly)));
        assert!(edit(
            &mut synth,
            EditCommand::SetEnvelope(VoiceGroup::BiFirst, EnvelopeParameter::Attack, 321)
        ));
        let saved = synth.control().get_current_patch();
        assert_eq!(saved.synth_config.mode, SynthMode::BiPoly);
        assert_eq!(saved.envelops[0].attack_time, 321);
        assert_eq!(saved.envelops[4].attack_time, 321);
    }
}
