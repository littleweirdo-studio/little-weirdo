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
        "../../../examples/soundbank/synth/patches/original/bass.json"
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
            "../../../examples/soundbank/synth/waveforms/src/000_sample.raw"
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
        "../../../examples/soundbank/synth/patches/original/bass.json"
    ))
    .unwrap();
    patch.fm_config.enabled = true;
    patch.synth_config.mode = SynthMode::OctoPoly;
    let mut patches = BoxedPatches::new();
    patches.add(BoxedPatch::new(patch));
    let mut waveforms = BoxedWaveforms::new();
    for _ in 0..55 {
        waveforms.add(BoxedWaveform::new(include_bytes!(
            "../../../examples/soundbank/synth/waveforms/src/000_sample.raw"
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
        "../../../examples/soundbank/synth/patches/original/bass.json"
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
            "../../../examples/soundbank/synth/waveforms/src/000_sample.raw"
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
        "../../../examples/soundbank/synth/patches/original/bass.json"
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
            "../../../examples/soundbank/synth/waveforms/src/000_sample.raw"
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
        "../../../examples/soundbank/synth/patches/original/bass.json"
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
            "../../../examples/soundbank/synth/waveforms/src/000_sample.raw"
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
        "../../../examples/soundbank/synth/patches/original/bass.json"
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
            "../../../examples/soundbank/synth/waveforms/src/000_sample.raw"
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
        "../../../examples/soundbank/synth/patches/original/bass.json"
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
            "../../../examples/soundbank/synth/waveforms/src/000_sample.raw"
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
        "../../../examples/soundbank/synth/patches/original/bass.json"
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
            "../../../examples/soundbank/synth/waveforms/src/000_sample.raw"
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
        let before: [u16; 8] = core::array::from_fn(|i| synth.voices[i].test_target_frequency());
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
        "../../../examples/soundbank/synth/patches/original/bass.json"
    ))
    .unwrap();
    patch.synth_config.mode = SynthMode::BiPoly;
    patch.fm_config.enabled = false;
    let mut patches = BoxedPatches::new();
    patches.add(BoxedPatch::new(patch));
    let mut waveforms = BoxedWaveforms::new();
    for _ in 0..55 {
        waveforms.add(BoxedWaveform::new(include_bytes!(
            "../../../examples/soundbank/synth/waveforms/src/000_sample.raw"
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
