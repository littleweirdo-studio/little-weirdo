//! Keyboard input and parameter stepping.

use crate::{
    AudioCommand, DeviceCommand, EffectParameter, EffectToggle, EnvelopeParameter, FmParameter,
    Menu, SynthPanel,
};
use crossterm::event::KeyCode;
use little_weirdo::effects::filter::{
    FilterSlope, KindOfFilter, shelf_gain_control, shelf_gain_db,
};
use little_weirdo::synth::data::patches::Patches;
use little_weirdo::synth::noise::NoiseKind;
use std::collections::HashSet;
use std::sync::mpsc;

pub(crate) fn shift_keyboard_octave(
    panel: &mut SynthPanel,
    held_notes: &mut HashSet<u8>,
    audio_tx: &mpsc::Sender<AudioCommand>,
    direction: i8,
) -> anyhow::Result<()> {
    let next_shift = (panel.keyboard_octave_shift + direction).clamp(-2, 4);
    if next_shift == panel.keyboard_octave_shift {
        return Ok(());
    }
    for note in held_notes.drain() {
        audio_tx.send(AudioCommand::NoteOff(note))?;
    }
    panel.held_keyboard_notes.clear();
    panel.keyboard_octave_shift = next_shift;
    Ok(())
}

pub(crate) fn computer_key_index(key: KeyCode) -> Option<u8> {
    match key {
        KeyCode::Char('1') => Some(0),
        KeyCode::Char('2') => Some(1),
        KeyCode::Char('3') => Some(2),
        KeyCode::Char('4') => Some(3),
        KeyCode::Char('5') => Some(4),
        KeyCode::Char('6') => Some(5),
        KeyCode::Char('7') => Some(6),
        KeyCode::Char('8') => Some(7),
        _ => None,
    }
}

pub(crate) fn keyboard_note(index: u8, octave_shift: i8) -> u8 {
    const SCALE_STEPS: [u8; 8] = [0, 2, 4, 5, 7, 9, 11, 12];
    (48i16 + octave_shift as i16 * 12 + SCALE_STEPS[index as usize] as i16) as u8
}

pub(crate) fn adjust_selected(
    panel: &mut SynthPanel,
    audio_tx: &mpsc::Sender<AudioCommand>,
    device_tx: &mpsc::Sender<DeviceCommand>,
    clockwise: bool,
) -> anyhow::Result<()> {
    if panel.menu == Menu::Voices {
        if panel.selected == 0 {
            panel.selected_voice =
                cycle_waveform(panel.selected_voice, panel.waveform_count, clockwise);
            audio_tx.send(AudioCommand::ChangeVoice(panel.selected_voice))?;
        } else if panel.selected == 1 {
            panel.glide_enabled = !panel.glide_enabled;
            audio_tx.send(AudioCommand::ToggleGlide(panel.glide_enabled))?;
        } else if panel.selected == 2 {
            if clockwise {
                panel.glide_rate_ms = panel.glide_rate_ms.saturating_add(1);
            } else {
                panel.glide_rate_ms = panel.glide_rate_ms.saturating_sub(1);
            }
            audio_tx.send(AudioCommand::AdjustGlide(panel.glide_rate_ms))?;
        } else if panel.selected == 3 {
            // noise select.
            if clockwise {
                match panel.selected_noise {
                    NoiseKind::None => panel.selected_noise = NoiseKind::White,
                    NoiseKind::White => panel.selected_noise = NoiseKind::Pink,
                    NoiseKind::Pink => panel.selected_noise = NoiseKind::Brown,
                    NoiseKind::Brown => panel.selected_noise = NoiseKind::None,
                }
            } else {
                match panel.selected_noise {
                    NoiseKind::None => panel.selected_noise = NoiseKind::Brown,
                    NoiseKind::White => panel.selected_noise = NoiseKind::None,
                    NoiseKind::Pink => panel.selected_noise = NoiseKind::White,
                    NoiseKind::Brown => panel.selected_noise = NoiseKind::Pink,
                }
            }

            audio_tx.send(AudioCommand::ChangeNoise(panel.selected_noise))?;
        }
        return Ok(());
    }
    if panel.menu == Menu::Live || panel.menu == Menu::Devices {
        if panel.menu == Menu::Devices {
            if panel.selected == 0 {
                let count = panel.audio_devices.len();
                if count > 0 {
                    let next_idx = if clockwise {
                        (panel.selected_audio_device + 1) % count
                    } else {
                        (panel.selected_audio_device + count - 1) % count
                    };
                    panel.selected_audio_device = next_idx;
                    device_tx.send(DeviceCommand::SwitchAudioDevice(next_idx))?;
                }
            } else if panel.selected == 1 {
                let count = panel.midi_ports.len();
                if count > 0 {
                    let next_idx = if clockwise {
                        (panel.selected_midi_port + 1) % count
                    } else {
                        (panel.selected_midi_port + count - 1) % count
                    };
                    panel.selected_midi_port = next_idx;
                    device_tx.send(DeviceCommand::SwitchMidiPort(next_idx))?;
                }
            }
        }
        return Ok(());
    }
    if panel.menu == Menu::Effects {
        return adjust_effect_selected(panel, audio_tx, clockwise);
    }
    if panel.menu == Menu::Envelope {
        return adjust_envelope_selected(panel, audio_tx, clockwise);
    }

    if panel.menu == Menu::Mixer {
        return adjust_mixer_selected(panel, audio_tx, clockwise);
    }

    if panel.menu == Menu::Routing {
        return adjust_routing_selected(panel, audio_tx, clockwise);
    }

    if panel.menu == Menu::SavePatch {
        return adjust_patch_selected(panel, audio_tx, clockwise);
    }

    let parameter = match panel.selected {
        1 => {
            panel.carrier_waveform =
                cycle_waveform(panel.carrier_waveform, panel.waveform_count, clockwise);
            FmParameter::CarrierWaveform
        }
        2 => {
            panel.modulator_waveform =
                cycle_waveform(panel.modulator_waveform, panel.waveform_count, clockwise);
            FmParameter::ModulatorWaveform
        }
        3 => {
            panel.modulator_ratio = if clockwise {
                panel.modulator_ratio.saturating_add(1)
            } else {
                panel.modulator_ratio.saturating_sub(1).max(1)
            };
            FmParameter::ModulatorRatio
        }
        4 => {
            panel.modulation_depth_hz = if clockwise {
                panel.modulation_depth_hz.saturating_add(10)
            } else {
                panel.modulation_depth_hz.saturating_sub(10)
            };
            FmParameter::ModulationDepth
        }
        _ => {
            panel.fm_enabled = !panel.fm_enabled;
            audio_tx.send(AudioCommand::ToggleFm(panel.fm_enabled))?;
            return Ok(());
        }
    };
    audio_tx.send(AudioCommand::AdjustFm(parameter, clockwise))?;
    Ok(())
}

pub(crate) fn menu_item_count(menu: Menu) -> usize {
    match menu {
        Menu::Fm => 5,
        Menu::Voices => 4,
        Menu::Effects => 18,
        Menu::Envelope => 4,
        Menu::Live => 1,
        Menu::Devices => 2,
        Menu::SavePatch => 2,
        Menu::Mixer => 2,
        Menu::Routing => 16,
    }
}

fn adjust_patch_selected(
    panel: &mut SynthPanel,
    audio_tx: &mpsc::Sender<AudioCommand>,
    clockwise: bool,
) -> anyhow::Result<()> {
    if panel.selected == 0 {
        panel.patch_id = step_u8(
            panel.patch_id,
            clockwise,
            1,
            0,
            panel.patch_count.saturating_sub(1),
        );

        let Some(patch) = panel.patches.get_patches_reference(panel.patch_id) else {
            return Ok(());
        };
        panel.patch_name = patch.name.clone();

        panel.fm_enabled = patch.fm_config.enabled;
        panel.carrier_waveform = patch.fm_config.carrier_waveform;
        panel.modulator_waveform = patch.fm_config.modulator_waveform;
        panel.modulation_depth_hz = patch.fm_config.modulation_depth_hz;

        let (internal, external) = patch.filter_configs();
        panel.filter_configs = [internal, external];
        panel.filter_external = patch.external_filter;
        panel.distortion_enabled = patch.overdrive_config.enabled;

        panel.attack_time_ms = patch.envelops[0].attack_time;
        panel.decay_time_ms = patch.envelops[0].decay_time;
        panel.sustain_level = patch.envelops[0].sustain_level as u8;
        panel.release_time_ms = patch.envelops[0].release_time;

        panel.selected_voice = patch.voices[0].soundbank_index;
        panel.glide_enabled = patch.voices[0].glide;
        panel.glide_rate_ms = patch.voices[0].glide_rate;
        panel.selected_noise = patch.voices[0].noise;
        panel.main_gain = patch.mixer_config.gain_main;
        panel.voice_gain = patch.mixer_config.gain_voices[0];

        panel.lfo_to_filter = patch.routering_config.lfo_to_filter;
        panel.lfo_to_freq = patch.routering_config.lfo_to_freq;
        panel.lfo_to_balance = patch.routering_config.lfo_to_balance;
        panel.lfo_to_freq_amount = patch.routering_config.lfo_to_freq_amount;

        panel.lfo_waveform = [
            patch.lfos[0].soundbank_index,
            patch.lfos[1].soundbank_index,
            patch.lfos[2].soundbank_index,
            patch.lfos[3].soundbank_index,
        ];
        panel.lfo_time = [
            patch.lfos[0].time,
            patch.lfos[1].time,
            patch.lfos[2].time,
            patch.lfos[3].time,
        ];

        refresh_panel_filter(panel);
        audio_tx.send(AudioCommand::LoadPatch(panel.patch_id))?;
    }
    Ok(())
}

fn adjust_routing_selected(
    panel: &mut SynthPanel,
    audio_tx: &mpsc::Sender<AudioCommand>,
    clockwise: bool,
) -> anyhow::Result<()> {
    match panel.selected {
        0 => {
            panel.lfo_to_filter = step_i8(panel.lfo_to_filter, clockwise, 1, -1, 3);
            audio_tx.send(AudioCommand::AdjustRoutingLFO(
                panel.lfo_to_filter,
                panel.lfo_to_freq,
                panel.lfo_to_freq_amount,
            ))?;
        }
        1 => {
            panel.lfo_to_freq = step_i8(panel.lfo_to_freq, clockwise, 1, -1, 3);
            audio_tx.send(AudioCommand::AdjustRoutingLFO(
                panel.lfo_to_filter,
                panel.lfo_to_freq,
                panel.lfo_to_freq_amount,
            ))?;
        }
        2 => {
            panel.lfo_to_freq_amount = step_u16(panel.lfo_to_freq_amount, clockwise, 5, 0, 300);
            audio_tx.send(AudioCommand::AdjustRoutingLFO(
                panel.lfo_to_filter,
                panel.lfo_to_freq,
                panel.lfo_to_freq_amount,
            ))?;
        }
        5 => {
            panel.lfo_waveform[0] =
                cycle_waveform(panel.lfo_waveform[0], panel.waveform_count, clockwise);
            audio_tx.send(AudioCommand::AdjustLFO(
                0,
                panel.lfo_waveform[0],
                panel.lfo_time[0],
            ))?;
        }
        6 => {
            panel.lfo_time[0] = step_u16(panel.lfo_time[0], clockwise, 1, 1, 500);
            audio_tx.send(AudioCommand::AdjustLFO(
                0,
                panel.lfo_waveform[0],
                panel.lfo_time[0],
            ))?;
        }
        8 => {
            panel.lfo_waveform[1] =
                cycle_waveform(panel.lfo_waveform[1], panel.waveform_count, clockwise);
            audio_tx.send(AudioCommand::AdjustLFO(
                1,
                panel.lfo_waveform[1],
                panel.lfo_time[1],
            ))?;
        }
        9 => {
            panel.lfo_time[1] = step_u16(panel.lfo_time[1], clockwise, 1, 1, 500);
            audio_tx.send(AudioCommand::AdjustLFO(
                1,
                panel.lfo_waveform[1],
                panel.lfo_time[1],
            ))?;
        }
        11 => {
            panel.lfo_waveform[2] =
                cycle_waveform(panel.lfo_waveform[2], panel.waveform_count, clockwise);
            audio_tx.send(AudioCommand::AdjustLFO(
                2,
                panel.lfo_waveform[2],
                panel.lfo_time[2],
            ))?;
        }
        12 => {
            panel.lfo_time[2] = step_u16(panel.lfo_time[2], clockwise, 1, 1, 500);
            audio_tx.send(AudioCommand::AdjustLFO(
                2,
                panel.lfo_waveform[2],
                panel.lfo_time[2],
            ))?;
        }
        14 => {
            panel.lfo_waveform[3] =
                cycle_waveform(panel.lfo_waveform[3], panel.waveform_count, clockwise);
            audio_tx.send(AudioCommand::AdjustLFO(
                3,
                panel.lfo_waveform[3],
                panel.lfo_time[3],
            ))?;
        }
        15 => {
            panel.lfo_time[3] = step_u16(panel.lfo_time[3], clockwise, 1, 1, 500);
            audio_tx.send(AudioCommand::AdjustLFO(
                3,
                panel.lfo_waveform[3],
                panel.lfo_time[3],
            ))?;
        }
        _ => {}
    };
    Ok(())
}

fn adjust_mixer_selected(
    panel: &mut SynthPanel,
    audio_tx: &mpsc::Sender<AudioCommand>,
    clockwise: bool,
) -> anyhow::Result<()> {
    match panel.selected {
        0 => {
            panel.main_gain = step_u8(panel.main_gain, clockwise, 1, 0, 100);
            audio_tx.send(AudioCommand::AdjustMainVolume(panel.main_gain))?;
        }
        1 => {
            panel.voice_gain = step_u8(panel.voice_gain, clockwise, 1, 0, 100);
            audio_tx.send(AudioCommand::AdjustVoiceVolume(panel.voice_gain))?;
        }
        _ => {}
    };
    Ok(())
}
fn adjust_envelope_selected(
    panel: &mut SynthPanel,
    audio_tx: &mpsc::Sender<AudioCommand>,
    clockwise: bool,
) -> anyhow::Result<()> {
    let (parameter, value) = match panel.selected {
        0 => {
            panel.attack_time_ms = step_u16(panel.attack_time_ms, clockwise, 10, 0, 5000);
            (EnvelopeParameter::Attack, panel.attack_time_ms)
        }
        1 => {
            panel.decay_time_ms = step_u16(panel.decay_time_ms, clockwise, 10, 0, 5000);
            (EnvelopeParameter::Decay, panel.decay_time_ms)
        }
        2 => {
            panel.sustain_level = step_u8(panel.sustain_level, clockwise, 1, 0, 100);
            (EnvelopeParameter::Sustain, panel.sustain_level as u16)
        }
        _ => {
            panel.release_time_ms = step_u16(panel.release_time_ms, clockwise, 10, 0, 5000);
            (EnvelopeParameter::Release, panel.release_time_ms)
        }
    };
    audio_tx.send(AudioCommand::SetEnvelope(parameter, value))?;
    Ok(())
}

fn adjust_effect_selected(
    panel: &mut SynthPanel,
    audio_tx: &mpsc::Sender<AudioCommand>,
    clockwise: bool,
) -> anyhow::Result<()> {
    let toggle = match panel.selected {
        0 => Some((EffectToggle::Delay, &mut panel.delay_enabled)),
        4 => Some((EffectToggle::Flanger, &mut panel.flanger_enabled)),
        9 => Some((EffectToggle::Filter, &mut panel.filter_enabled)),
        14 => Some((EffectToggle::Distortion, &mut panel.distortion_enabled)),
        _ => None,
    };
    if let Some((toggle, enabled)) = toggle {
        *enabled = !*enabled;
        if panel.selected == 9 {
            remember_panel_filter(panel);
        }
        audio_tx.send(AudioCommand::ToggleEffect(toggle))?;
        return Ok(());
    }

    let parameter = match panel.selected {
        1 => {
            panel.delay_time_ms = step_u16(panel.delay_time_ms, clockwise, 10, 10, 5000);
            EffectParameter::DelayTime
        }
        2 => {
            panel.delay_mix = step_u8(panel.delay_mix, clockwise, 1, 0, 100);
            EffectParameter::DelayMix
        }
        3 => {
            panel.delay_feedback = step_u8(panel.delay_feedback, clockwise, 1, 0, 100);
            EffectParameter::DelayFeedback
        }
        5 => {
            panel.flanger_base_delay_ms =
                step_u16(panel.flanger_base_delay_ms, clockwise, 1, 0, 2000);
            EffectParameter::FlangerBaseDelay
        }
        6 => {
            panel.flanger_depth_ms = step_u16(panel.flanger_depth_ms, clockwise, 1, 0, 2000);
            EffectParameter::FlangerDepth
        }
        7 => {
            panel.flanger_rate_hz = step_u16(panel.flanger_rate_hz, clockwise, 1, 0, 100);
            EffectParameter::FlangerRate
        }
        8 => {
            panel.flanger_mix = step_u8(panel.flanger_mix, clockwise, 1, 0, 100);
            EffectParameter::FlangerMix
        }
        10 => {
            panel.filter_cutoff = step_u16(panel.filter_cutoff, clockwise, 500, 0, u16::MAX);
            EffectParameter::FilterCutoff
        }
        11 => {
            panel.filter_resonance = if matches!(panel.filter_kind, 4 | 5) {
                let gain = shelf_gain_db(panel.filter_resonance);
                shelf_gain_control(if clockwise { gain + 1 } else { gain - 1 })
            } else {
                step_u16(panel.filter_resonance, clockwise, 500, 0, u16::MAX)
            };
            EffectParameter::FilterResonance
        }
        12 => {
            panel.filter_kind = panel
                .filter_kind
                .wrapping_add(if clockwise { 1 } else { 5 })
                % 6;
            EffectParameter::FilterKind
        }
        13 => {
            panel.filter_slope = panel.filter_slope.wrapping_add(1) % 2;
            EffectParameter::FilterSlope
        }
        17 => {
            panel.filter_external = !panel.filter_external;
            refresh_panel_filter(panel);
            audio_tx.send(AudioCommand::SelectFilter(panel.filter_external))?;
            return Ok(());
        }
        15 => {
            panel.distortion_kind =
                panel
                    .distortion_kind
                    .wrapping_add(if clockwise { 1 } else { 2 })
                    % 3;
            EffectParameter::DistortionKind
        }
        _ => {
            panel.distortion_threshold = step_u16(
                panel.distortion_threshold,
                clockwise,
                250,
                0,
                i16::MAX as u16,
            );
            EffectParameter::DistortionThreshold
        }
    };
    if (10..=13).contains(&panel.selected) {
        remember_panel_filter(panel);
    }
    audio_tx.send(AudioCommand::AdjustEffect(parameter, clockwise))?;
    Ok(())
}

fn refresh_panel_filter(panel: &mut SynthPanel) {
    let config = panel.filter_configs[usize::from(panel.filter_external)];
    panel.filter_enabled = config.enabled;
    panel.filter_cutoff = config.cutoff_frequency;
    panel.filter_resonance = config.resonance;
    panel.filter_kind = match config.kind_of_filter {
        KindOfFilter::Low => 0,
        KindOfFilter::High => 1,
        KindOfFilter::Band => 2,
        KindOfFilter::Notch => 3,
        KindOfFilter::LowShelf => 4,
        KindOfFilter::HighShelf => 5,
    };
    panel.filter_slope = match config.slope {
        FilterSlope::Db12 => 0,
        FilterSlope::Db24 => 1,
    };
}

fn remember_panel_filter(panel: &mut SynthPanel) {
    let config = &mut panel.filter_configs[usize::from(panel.filter_external)];
    config.enabled = panel.filter_enabled;
    config.cutoff_frequency = panel.filter_cutoff;
    config.resonance = panel.filter_resonance;
    config.kind_of_filter = match panel.filter_kind {
        0 => KindOfFilter::Low,
        1 => KindOfFilter::High,
        2 => KindOfFilter::Band,
        3 => KindOfFilter::Notch,
        4 => KindOfFilter::LowShelf,
        _ => KindOfFilter::HighShelf,
    };
    config.slope = if panel.filter_slope == 0 {
        FilterSlope::Db12
    } else {
        FilterSlope::Db24
    };
}

fn step_u16(value: u16, clockwise: bool, amount: u16, minimum: u16, maximum: u16) -> u16 {
    if clockwise {
        value.saturating_add(amount).min(maximum)
    } else {
        value.saturating_sub(amount).max(minimum)
    }
}

fn step_u8(value: u8, clockwise: bool, amount: u8, minimum: u8, maximum: u8) -> u8 {
    if clockwise {
        value.saturating_add(amount).min(maximum)
    } else {
        value.saturating_sub(amount).max(minimum)
    }
}

fn step_i8(value: i8, clockwise: bool, amount: i8, minimum: i8, maximum: i8) -> i8 {
    if clockwise {
        value.saturating_add(amount).min(maximum)
    } else {
        value.saturating_sub(amount).max(minimum)
    }
}

fn cycle_waveform(current: u8, count: u8, clockwise: bool) -> u8 {
    if clockwise {
        current.wrapping_add(1) % count
    } else {
        current.wrapping_add(count).wrapping_sub(1) % count
    }
}
