//! Keyboard input and parameter stepping.

use crate::{
    AudioCommand, DeviceCommand, EditCommand, EffectParameter, EffectToggle, EnvelopeParameter,
    FmParameter, Menu, SynthPanel, editor::step_mode,
};
use crossterm::event::KeyCode;
use little_weirdo::effects::filter::{
    FilterSlope, KindOfFilter, shelf_gain_control, shelf_gain_db,
};
use little_weirdo::synth::envelope::EnvelopeCurve;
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
    if panel.edit_pending {
        return Ok(());
    }
    if panel.menu == Menu::Voices {
        return adjust_voice_selected(panel, audio_tx, clockwise);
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

    if matches!(
        panel.editor.patch.source,
        little_weirdo::synth::patch::SoundSource::Samples(_)
    ) || (panel.selected != 0 && !panel.fm_enabled)
    {
        return Ok(());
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
            return send_edit(panel, audio_tx, EditCommand::ToggleFm(!panel.fm_enabled));
        }
    };
    audio_tx.send(AudioCommand::AdjustFm(parameter, clockwise))?;
    Ok(())
}

fn send_edit(
    panel: &mut SynthPanel,
    audio_tx: &mpsc::Sender<AudioCommand>,
    command: EditCommand,
) -> anyhow::Result<()> {
    audio_tx.send(AudioCommand::Edit(command))?;
    panel.edit_pending = true;
    Ok(())
}

fn adjust_voice_selected(
    panel: &mut SynthPanel,
    audio_tx: &mpsc::Sender<AudioCommand>,
    clockwise: bool,
) -> anyhow::Result<()> {
    let editor = &panel.editor;
    let group = editor.group();
    let voice = editor.patch.voices[group.representative_index()];
    let command = match panel.selected {
        0 if !editor.patch.fm_config.enabled => {
            EditCommand::SetMode(step_mode(editor.patch.synth_config.mode, clockwise))
        }
        1 => {
            panel.editor.step_layer(clockwise);
            return Ok(());
        }
        2 if editor.oscillator_controls_enabled() && panel.waveform_count > 0 => {
            EditCommand::ChangeVoice(
                group,
                cycle_waveform(voice.soundbank_index, panel.waveform_count, clockwise),
            )
        }
        3 if editor.oscillator_controls_enabled() => EditCommand::ToggleGlide(group, !voice.glide),
        4 if editor.oscillator_controls_enabled() => {
            EditCommand::AdjustGlide(group, step_u8(voice.glide_rate, clockwise, 1, 1, u8::MAX))
        }
        5 if editor.oscillator_controls_enabled() => {
            let noise = match (voice.noise, clockwise) {
                (NoiseKind::None, true) | (NoiseKind::Pink, false) => NoiseKind::White,
                (NoiseKind::White, true) | (NoiseKind::Brown, false) => NoiseKind::Pink,
                (NoiseKind::Pink, true) | (NoiseKind::None, false) => NoiseKind::Brown,
                (NoiseKind::Brown, true) | (NoiseKind::White, false) => NoiseKind::None,
            };
            EditCommand::ChangeNoise(group, noise)
        }
        6 if editor.oscillator_controls_enabled() => {
            EditCommand::Detune(group, step_i8(voice.detune, clockwise, 1, i8::MIN, i8::MAX))
        }
        7 if editor.oscillator_controls_enabled() => EditCommand::FrequencyDetune(
            group,
            step_i8(voice.freq_detune, clockwise, 1, i8::MIN, i8::MAX),
        ),
        8 => {
            let gain = editor
                .value(|index| editor.patch.mixer_config.gain_voices[index])
                .0;
            EditCommand::VoiceVolume(group, step_u8(gain, clockwise, 1, 0, 100))
        }
        _ => return Ok(()),
    };
    send_edit(panel, audio_tx, command)
}

pub(crate) fn menu_item_count(menu: Menu) -> usize {
    match menu {
        Menu::Fm => 5,
        Menu::Voices => 9,
        Menu::Effects => 21,
        Menu::Envelope => 7,
        Menu::Live => 1,
        Menu::Devices => 2,
        Menu::SavePatch => 1,
        Menu::Mixer => 1,
        Menu::Routing => 16,
    }
}

fn adjust_patch_selected(
    panel: &mut SynthPanel,
    audio_tx: &mpsc::Sender<AudioCommand>,
    clockwise: bool,
) -> anyhow::Result<()> {
    if panel.selected == 0 {
        let index = step_u8(
            panel.patch_cursor,
            clockwise,
            1,
            0,
            panel.patch_count.saturating_sub(1),
        );
        if index != panel.patch_cursor {
            send_edit(panel, audio_tx, EditCommand::LoadPatch(index))?;
            panel.patch_cursor = index;
        }
    }
    Ok(())
}

pub(crate) fn apply_loaded_patch(
    panel: &mut SynthPanel,
    patch: &little_weirdo::synth::patch::Patch,
) {
    panel.patch_name.clone_from(&patch.name);
    panel.fm_enabled = patch.fm_config.enabled;
    panel.carrier_waveform = patch.fm_config.carrier_waveform;
    panel.modulator_waveform = patch.fm_config.modulator_waveform;
    panel.modulator_ratio = patch.fm_config.modulator_ratio.max(1);
    panel.modulation_depth_hz = patch.fm_config.modulation_depth_hz;
    let (internal, external) = patch.filter_configs();
    panel.filter_configs = [internal, external];
    panel.filter_external = patch.external_filter;
    panel.distortion_enabled = patch.overdrive_config.enabled;
    panel.distortion_kind = match patch.overdrive_config.kind {
        little_weirdo::effects::overdrive::KindOfOverdrive::Hard => 0,
        little_weirdo::effects::overdrive::KindOfOverdrive::Soft => 1,
        little_weirdo::effects::overdrive::KindOfOverdrive::Softer => 2,
    };
    panel.distortion_threshold = patch.overdrive_config.threshold;
    panel.bitcrunch = patch.bitcrunch_config;
    panel.delay_enabled = patch.delay_config.enabled;
    panel.delay_time_ms = patch.delay_config.delay_time;
    panel.delay_mix = patch.delay_config.mix_percentage;
    panel.delay_feedback = if patch.delay_config.feedback {
        patch.delay_config.feedback_percentage
    } else {
        0
    };
    panel.flanger_enabled = patch.flanger_config.enabled;
    panel.flanger_base_delay_ms = patch.flanger_config.base_delay_time_ms;
    panel.flanger_depth_ms = patch.flanger_config.depth_ms;
    panel.flanger_rate_hz = patch.flanger_config.rate_hz;
    panel.flanger_mix = patch.flanger_config.mix_percentage;
    panel.main_gain = patch.mixer_config.gain_main;
    panel.lfo_to_filter = patch.routering_config.lfo_to_filter;
    panel.lfo_to_freq = patch.routering_config.lfo_to_freq;
    panel.lfo_to_balance = patch.routering_config.lfo_to_balance;
    panel.lfo_to_freq_amount = patch.routering_config.lfo_to_freq_amount;
    panel.lfo_waveform = std::array::from_fn(|i| patch.lfos[i].soundbank_index);
    panel.lfo_time = std::array::from_fn(|i| patch.lfos[i].time);
    refresh_panel_filter(panel);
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
    if panel.selected == 0 {
        panel.main_gain = step_u8(panel.main_gain, clockwise, 1, 0, 100);
        audio_tx.send(AudioCommand::AdjustMainVolume(panel.main_gain))?;
    }
    Ok(())
}
fn adjust_envelope_selected(
    panel: &mut SynthPanel,
    audio_tx: &mpsc::Sender<AudioCommand>,
    clockwise: bool,
) -> anyhow::Result<()> {
    if panel.selected == 0 {
        panel.editor.step_layer(clockwise);
        return Ok(());
    }
    let editor = &panel.editor;
    if panel.selected == 5 {
        let command = EditCommand::ReverseEnvelope(editor.group(), !editor.reversed_envelope().0);
        return send_edit(panel, audio_tx, command);
    }
    if panel.selected == 6 {
        let curve = match editor.envelope_curve().0 {
            EnvelopeCurve::Linear => EnvelopeCurve::Logarithmic,
            EnvelopeCurve::Logarithmic => EnvelopeCurve::Linear,
        };
        return send_edit(
            panel,
            audio_tx,
            EditCommand::SetEnvelopeCurve(editor.group(), curve),
        );
    }
    let (parameter, value) = match panel.selected {
        1 => (
            EnvelopeParameter::Attack,
            step_u16(
                editor
                    .envelope_value(|i| editor.patch.envelops[i].attack_time)
                    .0,
                clockwise,
                10,
                0,
                5000,
            ),
        ),
        2 => (
            EnvelopeParameter::Decay,
            step_u16(
                editor
                    .envelope_value(|i| editor.patch.envelops[i].decay_time)
                    .0,
                clockwise,
                10,
                0,
                5000,
            ),
        ),
        3 => (
            EnvelopeParameter::Sustain,
            u16::from(step_u8(
                editor
                    .envelope_value(|i| editor.patch.envelops[i].sustain_level)
                    .0
                    .clamp(0, 100) as u8,
                clockwise,
                1,
                0,
                100,
            )),
        ),
        4 => (
            EnvelopeParameter::Release,
            step_u16(
                editor
                    .envelope_value(|i| editor.patch.envelops[i].release_time)
                    .0,
                clockwise,
                10,
                0,
                5000,
            ),
        ),
        _ => return Ok(()),
    };
    send_edit(
        panel,
        audio_tx,
        EditCommand::SetEnvelope(editor.group(), parameter, value),
    )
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
        15 => Some((EffectToggle::Distortion, &mut panel.distortion_enabled)),
        18 => Some((EffectToggle::Bitcrunch, &mut panel.bitcrunch.enabled)),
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
        14 => {
            panel.filter_external = !panel.filter_external;
            refresh_panel_filter(panel);
            audio_tx.send(AudioCommand::SelectFilter(panel.filter_external))?;
            return Ok(());
        }
        19 => {
            let current = panel.bitcrunch.quantize_step.max(1);
            panel.bitcrunch.quantize_step = if clockwise {
                current.saturating_mul(2)
            } else {
                (current / 2).max(1)
            };
            audio_tx.send(AudioCommand::SetBitcrunchQuantize(
                panel.bitcrunch.quantize_step,
            ))?;
            return Ok(());
        }
        20 => {
            panel.bitcrunch.sample_hold_interval = step_u8(
                panel.bitcrunch.sample_hold_interval,
                clockwise,
                1,
                1,
                u8::MAX,
            );
            audio_tx.send(AudioCommand::SetBitcrunchHold(
                panel.bitcrunch.sample_hold_interval,
            ))?;
            return Ok(());
        }
        16 => {
            panel.distortion_kind =
                panel
                    .distortion_kind
                    .wrapping_add(if clockwise { 1 } else { 2 })
                    % 3;
            EffectParameter::DistortionKind
        }
        17 => {
            panel.distortion_threshold = step_u16(
                panel.distortion_threshold,
                clockwise,
                250,
                0,
                i16::MAX as u16,
            );
            EffectParameter::DistortionThreshold
        }
        _ => return Ok(()),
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
    if count == 0 {
        return current;
    }
    let count = usize::from(count);
    let current = usize::from(current) % count;
    if clockwise {
        ((current + 1) % count) as u8
    } else {
        ((current + count - 1) % count) as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support;
    use little_weirdo::synth::{
        control::VoiceGroup,
        patch::{Patch, SynthMode},
    };

    #[test]
    fn filter_target_and_distortion_rows_dispatch_correct_commands() {
        let mut panel = test_support::panel(test_support::patch());
        panel.menu = Menu::Effects;
        panel.filter_external = false;
        panel.filter_configs[0].cutoff_frequency = 1000;
        panel.filter_configs[1].cutoff_frequency = 2000;
        refresh_panel_filter(&mut panel);
        let (audio_tx, audio_rx) = mpsc::channel();
        let (device_tx, _) = mpsc::channel();

        panel.selected = 10;
        adjust_selected(&mut panel, &audio_tx, &device_tx, true).unwrap();
        assert_eq!(panel.filter_cutoff, 1500);
        assert!(matches!(
            audio_rx.try_recv(),
            Ok(AudioCommand::AdjustEffect(
                EffectParameter::FilterCutoff,
                true
            ))
        ));
        panel.selected = 14;
        adjust_selected(&mut panel, &audio_tx, &device_tx, true).unwrap();
        assert!(matches!(
            audio_rx.try_recv(),
            Ok(AudioCommand::SelectFilter(true))
        ));
        assert_eq!(panel.filter_cutoff, 2000);
        panel.selected = 10;
        adjust_selected(&mut panel, &audio_tx, &device_tx, true).unwrap();
        assert_eq!(panel.filter_cutoff, 2500);
        audio_rx.try_recv().unwrap();
        panel.selected = 14;
        adjust_selected(&mut panel, &audio_tx, &device_tx, false).unwrap();
        assert!(matches!(
            audio_rx.try_recv(),
            Ok(AudioCommand::SelectFilter(false))
        ));
        assert_eq!(panel.filter_cutoff, 1500);

        panel.selected = 15;
        adjust_selected(&mut panel, &audio_tx, &device_tx, true).unwrap();
        assert!(matches!(
            audio_rx.try_recv(),
            Ok(AudioCommand::ToggleEffect(EffectToggle::Distortion))
        ));
        panel.selected = 16;
        adjust_selected(&mut panel, &audio_tx, &device_tx, true).unwrap();
        assert!(matches!(
            audio_rx.try_recv(),
            Ok(AudioCommand::AdjustEffect(
                EffectParameter::DistortionKind,
                true
            ))
        ));
        panel.selected = 17;
        adjust_selected(&mut panel, &audio_tx, &device_tx, true).unwrap();
        assert!(matches!(
            audio_rx.try_recv(),
            Ok(AudioCommand::AdjustEffect(
                EffectParameter::DistortionThreshold,
                true
            ))
        ));
    }

    #[test]
    fn bitcrunch_controls_step_with_safe_limits_and_follow_loaded_patches() {
        let mut initial = test_support::patch();
        initial.bitcrunch_config.quantize_step = 256;
        initial.bitcrunch_config.sample_hold_interval = 4;
        let mut panel = test_support::panel(initial.clone());
        panel.menu = Menu::Effects;
        let (audio_tx, audio_rx) = mpsc::channel();
        let (device_tx, _) = mpsc::channel();

        panel.selected = 19;
        adjust_selected(&mut panel, &audio_tx, &device_tx, true).unwrap();
        assert_eq!(panel.bitcrunch.quantize_step, 512);
        assert!(matches!(
            audio_rx.try_recv(),
            Ok(AudioCommand::SetBitcrunchQuantize(512))
        ));
        panel.bitcrunch.quantize_step = u16::MAX;
        adjust_selected(&mut panel, &audio_tx, &device_tx, true).unwrap();
        assert_eq!(panel.bitcrunch.quantize_step, u16::MAX);
        panel.bitcrunch.quantize_step = 0;
        adjust_selected(&mut panel, &audio_tx, &device_tx, false).unwrap();
        assert_eq!(panel.bitcrunch.quantize_step, 1);

        panel.selected = 20;
        panel.bitcrunch.sample_hold_interval = 1;
        adjust_selected(&mut panel, &audio_tx, &device_tx, false).unwrap();
        assert_eq!(panel.bitcrunch.sample_hold_interval, 1);
        panel.bitcrunch.sample_hold_interval = u8::MAX;
        adjust_selected(&mut panel, &audio_tx, &device_tx, true).unwrap();
        assert_eq!(panel.bitcrunch.sample_hold_interval, u8::MAX);

        initial.bitcrunch_config.enabled = true;
        initial.bitcrunch_config.quantize_step = 123;
        initial.bitcrunch_config.sample_hold_interval = 7;
        apply_loaded_patch(&mut panel, &initial);
        assert!(panel.bitcrunch.enabled);
        assert_eq!(panel.bitcrunch.quantize_step, 123);
        assert_eq!(panel.bitcrunch.sample_hold_interval, 7);
        assert_eq!(menu_item_count(Menu::Effects), 21);
    }

    #[test]
    fn sampled_patches_do_not_enqueue_oscillator_or_fm_commands() {
        let patch: Patch =
            serde_json::from_str(include_str!("../soundbank/synth/patches/sf_flute.json")).unwrap();
        let mut panel = test_support::panel(patch);
        let (audio_tx, audio_rx) = mpsc::channel();
        let (device_tx, _) = mpsc::channel();
        for row in 2..8 {
            panel.selected = row;
            adjust_selected(&mut panel, &audio_tx, &device_tx, true).unwrap();
        }
        panel.menu = Menu::Fm;
        for row in 0..5 {
            panel.selected = row;
            adjust_selected(&mut panel, &audio_tx, &device_tx, true).unwrap();
        }
        assert!(audio_rx.try_recv().is_err());
        assert!(!panel.edit_pending);
    }

    #[test]
    fn layer_selection_targets_group_and_waits_for_acknowledgement() {
        let mut patch = test_support::patch();
        patch.synth_config.mode = SynthMode::QuadPoly;
        let mut panel = test_support::panel(patch);
        let (audio_tx, audio_rx) = mpsc::channel();
        let (device_tx, _) = mpsc::channel();
        panel.selected = 1;
        adjust_selected(&mut panel, &audio_tx, &device_tx, true).unwrap();
        assert_eq!(panel.editor.group(), VoiceGroup::First);
        panel.selected = 6;
        adjust_selected(&mut panel, &audio_tx, &device_tx, true).unwrap();
        assert!(matches!(
            audio_rx.try_recv(),
            Ok(AudioCommand::Edit(EditCommand::Detune(
                VoiceGroup::First,
                _
            )))
        ));
        assert!(panel.edit_pending);
        adjust_selected(&mut panel, &audio_tx, &device_tx, true).unwrap();
        assert!(audio_rx.try_recv().is_err());
    }

    #[test]
    fn envelope_layer_selector_targets_the_same_group_as_voice_controls() {
        let mut patch = test_support::patch();
        patch.synth_config.mode = SynthMode::QuadPoly;
        let mut panel = test_support::panel(patch);
        panel.menu = Menu::Envelope;
        let (audio_tx, audio_rx) = mpsc::channel();
        let (device_tx, _) = mpsc::channel();

        adjust_selected(&mut panel, &audio_tx, &device_tx, true).unwrap();
        adjust_selected(&mut panel, &audio_tx, &device_tx, true).unwrap();
        assert_eq!(panel.editor.group(), VoiceGroup::Second);
        assert!(audio_rx.try_recv().is_err());

        panel.selected = 1;
        adjust_selected(&mut panel, &audio_tx, &device_tx, true).unwrap();
        assert!(matches!(
            audio_rx.try_recv(),
            Ok(AudioCommand::Edit(EditCommand::SetEnvelope(
                VoiceGroup::Second,
                EnvelopeParameter::Attack,
                _
            )))
        ));
        panel.menu = Menu::Voices;
        assert_eq!(panel.editor.group(), VoiceGroup::Second);
    }

    #[test]
    fn envelope_rows_dispatch_each_adsr_parameter() {
        let mut panel = test_support::panel(test_support::patch());
        panel.menu = Menu::Envelope;
        let (audio_tx, audio_rx) = mpsc::channel();
        let (device_tx, _) = mpsc::channel();
        for row in 1..=4 {
            panel.selected = row;
            adjust_selected(&mut panel, &audio_tx, &device_tx, true).unwrap();
            let command = audio_rx.try_recv().unwrap();
            assert!(matches!(
                (row, command),
                (
                    1,
                    AudioCommand::Edit(EditCommand::SetEnvelope(_, EnvelopeParameter::Attack, _))
                ) | (
                    2,
                    AudioCommand::Edit(EditCommand::SetEnvelope(_, EnvelopeParameter::Decay, _))
                ) | (
                    3,
                    AudioCommand::Edit(EditCommand::SetEnvelope(_, EnvelopeParameter::Sustain, _))
                ) | (
                    4,
                    AudioCommand::Edit(EditCommand::SetEnvelope(_, EnvelopeParameter::Release, _))
                )
            ));
            panel.edit_pending = false;
        }
    }

    #[test]
    fn curve_toggle_targets_selected_layer_and_respects_routing() {
        let mut patch = test_support::patch();
        patch.synth_config.mode = SynthMode::QuadPoly;
        patch.routering_config.voices_to_envelop = [0, 1, 0, 1, 0, 1, 0, 1];
        patch.logarithmic_envelopes = 1 << 1;
        let mut panel = test_support::panel(patch);
        panel.menu = Menu::Envelope;
        let (audio_tx, audio_rx) = mpsc::channel();
        let (device_tx, _) = mpsc::channel();
        assert_eq!(panel.editor.envelope_curve(), (EnvelopeCurve::Linear, true));
        panel.editor.step_layer(true);
        panel.editor.step_layer(true);
        assert_eq!(
            panel.editor.envelope_curve(),
            (EnvelopeCurve::Logarithmic, false)
        );
        panel.selected = 6;
        adjust_selected(&mut panel, &audio_tx, &device_tx, true).unwrap();
        assert!(matches!(
            audio_rx.try_recv(),
            Ok(AudioCommand::Edit(EditCommand::SetEnvelopeCurve(
                VoiceGroup::Second,
                EnvelopeCurve::Linear
            )))
        ));
    }

    #[test]
    fn reverse_toggle_targets_selected_envelope_layer() {
        let mut patch = test_support::patch();
        patch.synth_config.mode = SynthMode::QuadPoly;
        patch.routering_config.voices_to_envelop = [0, 1, 0, 1, 0, 1, 0, 1];
        patch.reversed_envelopes = 1 << 1;
        let mut panel = test_support::panel(patch);
        panel.menu = Menu::Envelope;
        let (audio_tx, audio_rx) = mpsc::channel();
        let (device_tx, _) = mpsc::channel();
        assert_eq!(panel.editor.reversed_envelope(), (false, true));
        panel.editor.step_layer(true);
        panel.editor.step_layer(true);
        assert_eq!(panel.editor.reversed_envelope(), (true, false));
        panel.selected = 5;
        adjust_selected(&mut panel, &audio_tx, &device_tx, true).unwrap();
        assert!(matches!(
            audio_rx.try_recv(),
            Ok(AudioCommand::Edit(EditCommand::ReverseEnvelope(
                VoiceGroup::Second,
                false
            )))
        ));
        assert!(panel.edit_pending);
    }

    #[test]
    fn voice_gain_remains_editable_for_sample_and_fm_patches() {
        let sample: Patch =
            serde_json::from_str(include_str!("../soundbank/synth/patches/sf_flute.json")).unwrap();
        let mut fm = test_support::patch();
        fm.fm_config.enabled = true;
        fm.synth_config.mode = SynthMode::QuadPoly;
        for patch in [sample, fm] {
            let mut panel = test_support::panel(patch);
            let (audio_tx, audio_rx) = mpsc::channel();
            let (device_tx, _) = mpsc::channel();
            panel.selected = 8;
            adjust_selected(&mut panel, &audio_tx, &device_tx, false).unwrap();
            assert!(matches!(
                audio_rx.try_recv(),
                Ok(AudioCommand::Edit(EditCommand::VoiceVolume(
                    VoiceGroup::All,
                    _
                )))
            ));
        }
        assert_eq!(menu_item_count(Menu::Mixer), 1);
    }

    #[test]
    fn browsing_can_continue_past_a_rejected_patch() {
        let mut panel = test_support::panel(test_support::patch());
        panel.menu = Menu::SavePatch;
        let (audio_tx, audio_rx) = mpsc::channel();
        let (device_tx, _) = mpsc::channel();
        adjust_selected(&mut panel, &audio_tx, &device_tx, true).unwrap();
        assert!(matches!(
            audio_rx.try_recv(),
            Ok(AudioCommand::Edit(EditCommand::LoadPatch(1)))
        ));
        assert_eq!(panel.patch_id, 0);
        // A failed load clears pending without changing the active patch.
        panel.edit_pending = false;
        adjust_selected(&mut panel, &audio_tx, &device_tx, true).unwrap();
        assert!(matches!(
            audio_rx.try_recv(),
            Ok(AudioCommand::Edit(EditCommand::LoadPatch(2)))
        ));
        assert_eq!(panel.patch_id, 0);
    }

    #[test]
    fn fm_prevents_mode_changes_and_waveform_cycling_handles_empty_banks() {
        let mut patch = test_support::patch();
        patch.fm_config.enabled = true;
        patch.synth_config.mode = SynthMode::QuadPoly;
        let mut panel = test_support::panel(patch);
        let (audio_tx, audio_rx) = mpsc::channel();
        let (device_tx, _) = mpsc::channel();
        adjust_selected(&mut panel, &audio_tx, &device_tx, true).unwrap();
        assert!(audio_rx.try_recv().is_err());
        assert_eq!(cycle_waveform(255, 0, true), 255);
        assert_eq!(cycle_waveform(255, 2, true), 0);
    }
}
