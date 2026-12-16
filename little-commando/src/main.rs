//! Terminal front-end for the Little Weirdo synthesizer.

use cpal::StreamConfig;
use cpal::traits::{DeviceTrait, HostTrait};
use little_weirdo::effects::bitcrunch::BitcrunchConfiguration;
use little_weirdo::effects::filter::{FilterConfig, FilterSlope};
use little_weirdo::synth::control::VoiceGroup;
use little_weirdo::synth::data::patches::{BoxedPatch, BoxedPatches, Patches};
use little_weirdo::synth::envelope::EnvelopeCurve;
use little_weirdo::synth::noise::NoiseKind;
use little_weirdo::synth::patch::{Patch, SynthMode};
use little_weirdo::synth::sample_voice::{BoxedSample, BoxedSamples};
use little_weirdo::synth::{
    self,
    data::waveforms::{BoxedWaveform, BoxedWaveforms, Waveforms},
};
use midi_control::MidiMessage;
use std::env;
use std::fs;
use std::fs::read_dir;
use std::path::PathBuf;
use std::{
    collections::HashSet,
    sync::{Arc, Mutex, mpsc},
};

mod app;
mod audio;
mod commands;
mod editor;
mod input;
mod midi;
mod save;
mod ui;

#[cfg(test)]
mod test_support;

use app::run_terminal_ui;
use audio::{LiveAudio, build_audio_stream};
use midi::{connect_midi_port, midi_input_port_names};

#[derive(Clone, Copy)]
enum FmParameter {
    CarrierWaveform,
    ModulatorWaveform,
    ModulatorRatio,
    ModulationDepth,
}

#[derive(Clone, Copy)]
enum EffectParameter {
    DelayTime,
    DelayMix,
    DelayFeedback,
    FlangerBaseDelay,
    FlangerDepth,
    FlangerRate,
    FlangerMix,
    FilterCutoff,
    FilterResonance,
    FilterKind,
    FilterSlope,
    DistortionKind,
    DistortionThreshold,
}

#[derive(Clone, Copy)]
enum EffectToggle {
    Delay,
    Flanger,
    Filter,
    Distortion,
    Bitcrunch,
}

#[derive(Clone, Copy)]
enum EnvelopeParameter {
    Attack,
    Decay,
    Sustain,
    Release,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Menu {
    Fm,
    Voices,
    Effects,
    Envelope,
    Routing,
    Mixer,
    Live,
    Devices,
    SavePatch,
}

#[derive(Clone, Copy)]
enum EditCommand {
    SetMode(SynthMode),
    ToggleFm(bool),
    LoadPatch(u8),
    SetEnvelope(VoiceGroup, EnvelopeParameter, u16),
    ReverseEnvelope(VoiceGroup, bool),
    SetEnvelopeCurve(VoiceGroup, EnvelopeCurve),
    ChangeVoice(VoiceGroup, u8),
    ToggleGlide(VoiceGroup, bool),
    AdjustGlide(VoiceGroup, u8),
    ChangeNoise(VoiceGroup, NoiseKind),
    Detune(VoiceGroup, i8),
    FrequencyDetune(VoiceGroup, i8),
    VoiceVolume(VoiceGroup, u8),
}

#[derive(Clone, Copy)]
struct EditFeedback {
    command: EditCommand,
    accepted: bool,
}

enum AudioCommand {
    Midi(MidiMessage),
    NoteOn(u8, u8),
    NoteOff(u8),
    Edit(EditCommand),
    AdjustFm(FmParameter, bool),
    AdjustEffect(EffectParameter, bool),
    SelectFilter(bool),
    ToggleEffect(EffectToggle),
    SetBitcrunchQuantize(u16),
    SetBitcrunchHold(u8),
    AdjustMainVolume(u8),
    AdjustLFO(u8, u8, u16),
    AdjustRoutingLFO(i8, i8, u16),
}

enum DeviceCommand {
    SwitchAudioDevice(usize),
    SwitchMidiPort(usize),
}

struct SynthPanel {
    fm_enabled: bool,
    carrier_waveform: u8,
    modulator_waveform: u8,
    modulator_ratio: u8,
    modulation_depth_hz: u16,
    selected: usize,
    menu: Menu,
    waveform_count: u8,
    waveform_plots: Vec<Vec<(f64, f64)>>,
    live_audio: Arc<LiveAudio>,
    midi_status: String,
    delay_enabled: bool,
    delay_time_ms: u16,
    delay_mix: u8,
    delay_feedback: u8,
    flanger_enabled: bool,
    flanger_base_delay_ms: u16,
    flanger_depth_ms: u16,
    flanger_rate_hz: u16,
    flanger_mix: u8,
    filter_enabled: bool,
    filter_cutoff: u16,
    filter_resonance: u16,
    filter_kind: u8,
    filter_slope: u8,
    filter_external: bool,
    filter_configs: [FilterConfig; 2],
    distortion_enabled: bool,
    distortion_kind: u8,
    distortion_threshold: u16,
    bitcrunch: BitcrunchConfiguration,
    editor: editor::Editor,
    edit_pending: bool,
    keyboard_octave_shift: i8,
    held_keyboard_notes: HashSet<u8>,
    audio_devices: Vec<String>,
    selected_audio_device: usize,
    midi_ports: Vec<String>,
    selected_midi_port: usize,
    device_status: String,
    patch_name: String,
    patch_id: u8,
    patch_cursor: u8,
    patch_count: u8,
    lfo_to_filter: i8,
    lfo_to_freq: i8,
    lfo_to_balance: i8,
    lfo_to_freq_amount: u16,
    lfo_waveform: [u8; 4],
    lfo_time: [u16; 4],
    main_gain: u8,
}

fn main() -> anyhow::Result<()> {
    let host = cpal::default_host();
    let output_devices = host
        .output_devices()?
        .map(|device| Ok((device.description()?.name().to_owned(), device)))
        .collect::<anyhow::Result<Vec<_>>>()?;
    let audio_devices: Vec<String> = output_devices
        .iter()
        .map(|(name, _)| name.clone())
        .collect();
    if output_devices.is_empty() {
        anyhow::bail!("No audio output devices are available");
    }
    let default_output_name = host.default_output_device().and_then(|device| {
        device
            .description()
            .ok()
            .map(|description| description.name().to_owned())
    });
    let selected_audio_device = audio_devices
        .iter()
        .position(|name| Some(name) == default_output_name.as_ref())
        .unwrap_or(0);
    let initial_audio_name = audio_devices[selected_audio_device].clone();
    let device = output_devices[selected_audio_device].1.clone();
    let config: StreamConfig = device.default_output_config()?.into();

    let manifest_dir = env::var("CARGO_MANIFEST_DIR")?;
    let base_path = PathBuf::from(manifest_dir);

    let mut waveforms = BoxedWaveforms::new();

    // Read all files from the patches directory
    let mut paths: Vec<_> = read_dir(base_path.join("soundbank").join("synth").join("waveforms"))
        .unwrap()
        .filter_map(Result::ok)
        .collect();

    paths.sort_by_key(|dir| dir.file_name());
    for entry in paths {
        let path = entry.path();

        // Only process JSON files
        if let Some(extension) = path.extension()
            && extension == "raw"
        {
            let contents = fs::read(path)?;
            waveforms.add(BoxedWaveform::new(&contents));
        }
    }

    let waveforms = Arc::new(waveforms);

    let mut samples = BoxedSamples::new();
    let mut sample_paths: Vec<_> =
        read_dir(base_path.join("soundbank").join("synth").join("samples"))
            .unwrap()
            .filter_map(Result::ok)
            .collect();
    sample_paths.sort_by_key(|dir| dir.file_name());
    for entry in sample_paths {
        let path = entry.path();
        if path.extension().is_some_and(|extension| extension == "raw") {
            samples.add(BoxedSample::new(fs::read(path)?));
        }
    }
    let samples = Arc::new(samples);

    let waveform_plots = (0..waveforms.len())
        .filter_map(|index| {
            let waveform = waveforms.get_waveform_reference(index as u8)?;
            Some(
                waveform
                    .iter()
                    .enumerate()
                    .map(|(sample_index, sample)| {
                        (sample_index as f64, *sample as f64 / i16::MAX as f64)
                    })
                    .collect(),
            )
        })
        .collect();

    let _patch_dir = "soundbank/synth/patches";

    // Read all files from the patches directory
    let mut paths: Vec<_> = read_dir(base_path.join("soundbank").join("synth").join("patches"))
        .unwrap()
        .filter_map(Result::ok)
        .collect();

    // Sort directory entries by filename for consistent processing
    paths.sort_by_key(|dir| dir.file_name());
    let mut patches = BoxedPatches::new();
    for entry in paths {
        let path = entry.path();

        // Only process JSON files
        if let Some(extension) = path.extension()
            && extension == "json"
        {
            let json_content = fs::read_to_string(&path).expect("Failed to read JSON file");
            // Parse JSON
            let patch: Patch = serde_json::from_str(&json_content).unwrap();
            let boxed_patch = BoxedPatch::new(patch);
            patches.add(boxed_patch);
        }
    }

    let patches: Arc<BoxedPatches> = Arc::new(patches);

    let first_patch = patches
        .get_patches_reference(0)
        .ok_or_else(|| anyhow::anyhow!("the bundled patch bank is empty"))?;
    let fm = first_patch.fm_config;

    let live_audio = Arc::new(LiveAudio::new());

    let (audio_tx, audio_rx) = mpsc::channel::<AudioCommand>();
    let audio_rx = Arc::new(Mutex::new(audio_rx));
    // Only one edit is in flight, so one nonblocking acknowledgement is enough.
    let (edit_tx, edit_rx) = mpsc::sync_channel::<EditFeedback>(1);
    let (device_tx, device_rx) = mpsc::channel::<DeviceCommand>();
    let (status_tx, status_rx) = mpsc::channel::<String>();
    let midi_ports = midi_input_port_names();
    let selected_midi_port = midi_ports
        .iter()
        .position(|name| name.contains("IAC"))
 34       .unwrap_or(0);
    let (midi_status, midi_connection) = connect_midi_port(
        (!midi_ports.is_empty()).then_some(selected_midi_port),
        audio_tx.clone(),
    );
    let synth = Arc::new(Mutex::new(
        synth::Synth::with_samples(
            config.sample_rate.min(u16::MAX as u32) as u16,
            0,
            Arc::clone(&patches),
            Arc::clone(&waveforms),
            Arc::clone(&samples),
        )
        .expect("bundled patches must be playable"),
    ));

    // Query initial effect states directly from the synth
    let (delay_enabled, delay_time_ms, delay_mix, delay_feedback) = {
        let mut s = synth.lock().unwrap();
        s.control().delay_settings()
    };
    let (flanger_enabled, flanger_base_delay_ms, flanger_depth_ms, flanger_rate_hz, flanger_mix) = {
        let mut s = synth.lock().unwrap();
        s.control().flanger_settings()
    };
    let (filter_enabled, filter_cutoff, filter_resonance, filter_kind) = {
        let mut s = synth.lock().unwrap();
        s.control().filter_settings()
    };
    let filter_slope = {
        let mut s = synth.lock().unwrap();
        match s.control().filter_slope() {
            FilterSlope::Db12 => 0,
            FilterSlope::Db24 => 1,
        }
    };
    let (_distortion_enabled, distortion_kind, distortion_threshold) = {
        let mut s = synth.lock().unwrap();
        s.control().overdrive_settings()
    };

    let stream = build_audio_stream(
        &device,
        &config,
        Arc::clone(&synth),
        Arc::clone(&live_audio),
        Arc::clone(&audio_rx),
        edit_tx.clone(),
    )?;
    let midi_audio_tx = audio_tx.clone();
    let manager_live_audio = Arc::clone(&live_audio);
    let manager_synth = Arc::clone(&synth);
    let audio_thread = std::thread::spawn(move || {
        let mut stream = stream;
        let mut midi_connection = midi_connection;

        while let Ok(command) = device_rx.recv() {
            match command {
                DeviceCommand::SwitchAudioDevice(index) => {
                    let Some((name, device)) = output_devices.get(index) else {
                        let _ = status_tx.send("Audio switch failed: device is unavailable".into());
                        continue;
                    };
                    let new_stream = device
                        .default_output_config()
                        .map_err(anyhow::Error::from)
                        .and_then(|config| {
                            let config: StreamConfig = config.into();
                            build_audio_stream(
                                device,
                                &config,
                                Arc::clone(&manager_synth),
                                Arc::clone(&manager_live_audio),
                                Arc::clone(&audio_rx),
                                edit_tx.clone(),
                            )
                        });
                    match new_stream {
                        Ok(new_stream) => {
                            stream = new_stream;
                            let _ = status_tx.send(name.to_string());
                        }
                        Err(error) => {
                            let _ = status_tx.send(format!("Audio switch failed: {error}"));
                        }
                    }
                }
                DeviceCommand::SwitchMidiPort(index) => {
                    let (status, new_connection) =
                        connect_midi_port(Some(index), midi_audio_tx.clone());
                    if let Some(connection) = new_connection {
                        midi_connection = Some(connection);
                    }
                    let _ = status_tx.send(status);
                }
            }
        }
        drop(stream);
        drop(midi_connection);
    });

    let patch = patches
        .get_patches_reference(0)
        .ok_or_else(|| anyhow::anyhow!("the bundled patch bank is empty"))?;
    let amount_of_patches = patches.size();

    let mut panel = SynthPanel {
        fm_enabled: fm.enabled,
        carrier_waveform: fm.carrier_waveform,
        modulator_waveform: fm.modulator_waveform,
        modulator_ratio: fm.modulator_ratio.max(1),
        modulation_depth_hz: fm.modulation_depth_hz,
        selected: 0,
        menu: Menu::Fm,
        waveform_count: waveforms.len() as u8,
        waveform_plots,
        live_audio,
        midi_status,
        delay_enabled,
        delay_time_ms,
        delay_mix,
        delay_feedback,
        flanger_enabled,
        flanger_base_delay_ms,
        flanger_depth_ms,
        flanger_rate_hz,
        flanger_mix,
        filter_enabled,
        filter_cutoff,
        filter_resonance,
        filter_kind,
        filter_slope,
        filter_external: patch.external_filter,
        filter_configs: {
            let (internal, external) = patch.filter_configs();
            [internal, external]
        },
        distortion_enabled: patch.overdrive_config.enabled,
        distortion_kind,
        distortion_threshold,
        bitcrunch: patch.bitcrunch_config,
        editor: editor::Editor::new({
            let mut synth = synth
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            synth.control().get_current_patch()
        }),
        edit_pending: false,
        keyboard_octave_shift: 0,
        held_keyboard_notes: HashSet::new(),
        audio_devices,
        selected_audio_device,
        midi_ports,
        selected_midi_port,
        device_status: initial_audio_name,
        patch_name: patch.name.clone(),
        patch_count: amount_of_patches,
        patch_id: 0,
        patch_cursor: 0,
        main_gain: patch.mixer_config.gain_main,
        lfo_to_filter: patch.routering_config.lfo_to_filter,
        lfo_to_freq: patch.routering_config.lfo_to_freq,
        lfo_to_balance: patch.routering_config.lfo_to_balance,
        lfo_to_freq_amount: patch.routering_config.lfo_to_freq_amount,
        lfo_waveform: [
            patch.lfos[0].soundbank_index,
            patch.lfos[1].soundbank_index,
            patch.lfos[2].soundbank_index,
            patch.lfos[3].soundbank_index,
        ],
        lfo_time: [
            patch.lfos[0].time,
            patch.lfos[1].time,
            patch.lfos[2].time,
            patch.lfos[3].time,
        ],
    };
    let patch_dir = base_path.join("soundbank").join("synth").join("patches");
    let ui_result = run_terminal_ui(
        &mut panel, &audio_tx, &device_tx, &status_rx, &edit_rx, &synth, &patch_dir,
    );
    drop(device_tx);
    audio_thread
        .join()
        .map_err(|_| anyhow::anyhow!("Audio device manager thread panicked"))?;
    ui_result?;
    Ok(())
}
