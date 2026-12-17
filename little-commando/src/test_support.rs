//! Small panel fixtures for terminal and input tests.

use crate::{Menu, NoteInputMode, SynthPanel, audio::LiveAudio, editor::Editor};
use little_weirdo::synth::patch::Patch;
use std::{collections::HashSet, sync::Arc};

pub(crate) fn patch() -> Patch {
    serde_json::from_str(include_str!("../soundbank/synth/patches/piano.json")).unwrap()
}

pub(crate) fn panel(patch: Patch) -> SynthPanel {
    let (internal, external) = patch.filter_configs();
    SynthPanel {
        fm_enabled: patch.fm_config.enabled,
        carrier_waveform: patch.fm_config.carrier_waveform,
        modulator_waveform: patch.fm_config.modulator_waveform,
        modulator_ratio: patch.fm_config.modulator_ratio,
        modulation_depth_hz: patch.fm_config.modulation_depth_hz,
        selected: 0,
        menu: Menu::Voices,
        waveform_count: 2,
        waveform_plots: vec![vec![(0.0, 0.0)], vec![(0.0, 1.0)]],
        live_audio: Arc::new(LiveAudio::new()),
        midi_status: String::new(),
        delay_enabled: patch.delay_config.enabled,
        delay_time_ms: patch.delay_config.delay_time,
        delay_mix: patch.delay_config.mix_percentage,
        delay_feedback: patch.delay_config.feedback_percentage,
        flanger_enabled: patch.flanger_config.enabled,
        flanger_base_delay_ms: patch.flanger_config.base_delay_time_ms,
        flanger_depth_ms: patch.flanger_config.depth_ms,
        flanger_rate_hz: patch.flanger_config.rate_hz,
        flanger_mix: patch.flanger_config.mix_percentage,
        filter_enabled: internal.enabled,
        filter_cutoff: internal.cutoff_frequency,
        filter_resonance: internal.resonance,
        filter_kind: 0,
        filter_slope: 0,
        filter_external: patch.external_filter,
        filter_configs: [internal, external],
        distortion_enabled: patch.overdrive_config.enabled,
        distortion_kind: 0,
        distortion_threshold: patch.overdrive_config.threshold,
        bitcrunch: patch.bitcrunch_config,
        editor: Editor::new(patch.clone()),
        edit_pending: false,
        keyboard_octave_shift: 0,
        key_release_supported: true,
        note_input_mode: NoteInputMode::Hold,
        held_keyboard_notes: HashSet::new(),
        audio_devices: Vec::new(),
        selected_audio_device: 0,
        midi_ports: Vec::new(),
        selected_midi_port: 0,
        device_status: String::new(),
        patch_name: patch.name,
        patch_id: 0,
        patch_cursor: 0,
        patch_count: 3,
        lfo_to_filter: patch.routering_config.lfo_to_filter,
        lfo_to_freq: patch.routering_config.lfo_to_freq,
        lfo_to_balance: patch.routering_config.lfo_to_balance,
        lfo_to_freq_amount: patch.routering_config.lfo_to_freq_amount,
        lfo_waveform: std::array::from_fn(|i| patch.lfos[i].soundbank_index),
        lfo_time: std::array::from_fn(|i| patch.lfos[i].time),
        main_gain: patch.mixer_config.gain_main,
    }
}
