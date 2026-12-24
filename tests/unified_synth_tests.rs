use std::{fs, sync::Arc};

use little_weirdo::synth::{
    data::{
        patches::{BoxedPatch, BoxedPatches},
        waveforms::{BoxedWaveform, BoxedWaveforms},
    },
    patch::{Patch, PatchError, SoundSource},
    sample_voice::{BoxedSample, BoxedSamples, SampleConfigError, SampleVoiceConfig},
    Synth,
};

const PATCH_DIR: &str = "examples/soundbank/synth/patches";

fn read_patch(name: &str) -> Patch {
    let json = fs::read(format!("{PATCH_DIR}/original/{name}.json")).unwrap();
    serde_json::from_slice(&json).unwrap()
}

fn pcm(value: i16, frames: usize) -> BoxedSample {
    BoxedSample::new(
        std::iter::repeat_n(value.to_le_bytes(), frames)
            .flatten()
            .collect(),
    )
}

fn sample_config() -> SampleVoiceConfig {
    SampleVoiceConfig {
        sample_id: 0,
        is_drums: false,
        loop_start: 0,
        loop_end: 0,
        one_shot: true,
        base_key: 60,
    }
}

/// A dry sample patch with no oscillator-only features.
fn sample_patch(config: SampleVoiceConfig) -> Patch {
    let mut patch = read_patch("sampler_piano");
    patch.source = SoundSource::Samples(config);
    patch
}

/// A dry oscillator patch.
fn oscillator_patch() -> Patch {
    let mut patch = read_patch("bass");
    patch.flanger_config.enabled = false;
    patch.delay_config.enabled = false;
    patch.overdrive_config.enabled = false;
    patch.bitcrunch_config.enabled = false;
    patch
}

fn waveforms() -> Arc<BoxedWaveforms> {
    let raw = fs::read("examples/soundbank/synth/waveforms/src/000_sample.raw").unwrap();
    let mut waveforms = BoxedWaveforms::new();
    for _ in 0..8 {
        waveforms.add(BoxedWaveform::new(&raw));
    }
    Arc::new(waveforms)
}

fn samples() -> Arc<BoxedSamples> {
    let mut samples = BoxedSamples::new();
    samples.add(pcm(8_000, 20_000));
    samples.add(pcm(-4_000, 20_000));
    Arc::new(samples)
}

fn bank(patches: Vec<Patch>) -> Arc<BoxedPatches> {
    let mut bank = BoxedPatches::new();
    for patch in patches {
        bank.add(BoxedPatch::new(patch));
    }
    Arc::new(bank)
}

fn synth(patches: Vec<Patch>) -> Synth {
    Synth::with_samples(44_100, 0, bank(patches), waveforms(), samples()).unwrap()
}

fn peak(synth: &mut Synth, frames: usize) -> i16 {
    (0..frames)
        .map(|_| synth.clock_and_output()[0].saturating_abs())
        .max()
        .unwrap()
}

fn mean(synth: &mut Synth, frames: usize) -> i64 {
    (0..frames)
        .map(|_| i64::from(synth.clock_and_output()[0]))
        .sum::<i64>()
        / frames as i64
}

#[test]
fn one_synth_plays_oscillator_and_sample_patches_from_one_bank() {
    let mut synth = synth(vec![oscillator_patch(), sample_patch(sample_config())]);
    synth.note_on(60, 127);
    assert!(peak(&mut synth, 4_000) > 0, "oscillator patch is silent");

    synth.load_patch(1).unwrap();
    assert_eq!(
        synth.control().source(),
        SoundSource::Samples(sample_config())
    );
    assert_eq!(
        peak(&mut synth, 4_000),
        0,
        "notes must stop on a source switch"
    );
    synth.note_on(60, 127);
    assert!(mean(&mut synth, 4_000) > 0, "sample patch is silent");

    synth.load_patch(0).unwrap();
    assert_eq!(synth.control().source(), SoundSource::Oscillators);
    assert_eq!(peak(&mut synth, 4_000), 0);
    synth.note_on(60, 127);
    assert!(peak(&mut synth, 4_000) > 0);
}

#[test]
fn samples_swapped_in_on_demand_are_played_by_the_next_patch_load() {
    let mut synth = synth(vec![oscillator_patch(), sample_patch(sample_config())]);
    let mut on_demand = BoxedSamples::new();
    on_demand.add(pcm(-6_000, 20_000));
    synth.set_samples(Arc::new(on_demand));

    synth.load_patch(1).unwrap();
    synth.note_on(60, 127);
    assert!(mean(&mut synth, 4_000) < 0, "new sample was not used");
}

#[test]
fn sample_patches_are_polyphonic_and_release_through_the_envelope() {
    let mut synth = synth(vec![sample_patch(sample_config())]);
    synth.note_on(60, 127);
    let single = mean(&mut synth, 6_000);
    synth.note_on(64, 127);
    synth.note_on(67, 127);
    let triple = mean(&mut synth, 6_000);
    assert!(
        triple > single * 2,
        "{triple} should be near three times {single}"
    );

    synth.note_off(60);
    synth.note_off(64);
    synth.note_off(67);
    // Release time is 500 ms in the bundled sampler patches.
    assert!(peak(&mut synth, 4_000) > 0, "release tail was cut off");
    peak(&mut synth, 30_000);
    assert_eq!(peak(&mut synth, 10_000), 0, "voices never went silent");
}

#[test]
fn drum_mode_selects_samples_by_note_and_ignores_notes_without_one() {
    let mut config = sample_config();
    config.is_drums = true;
    let mut synth = synth(vec![sample_patch(config)]);

    synth.note_on(36, 127);
    let kick = mean(&mut synth, 4_000);
    synth.note_off(36);
    synth.load_patch(0).unwrap();
    synth.note_on(37, 127);
    let snare = mean(&mut synth, 4_000);
    assert!(kick > 0 && snare < 0, "kick {kick}, snare {snare}");

    synth.note_off(37);
    synth.load_patch(0).unwrap();
    synth.note_on(30, 127);
    synth.note_on(100, 127);
    assert_eq!(peak(&mut synth, 4_000), 0);
}

#[test]
fn invalid_sample_patches_are_rejected_without_changing_the_synth() {
    let mut missing = sample_config();
    missing.sample_id = 9;
    let mut fm = sample_patch(sample_config());
    fm.fm_config.enabled = true;
    let mut bad_loop = sample_config();
    bad_loop.one_shot = false;
    bad_loop.loop_start = 100;
    bad_loop.loop_end = 50;

    let patches = bank(vec![
        oscillator_patch(),
        sample_patch(missing),
        fm,
        sample_patch(bad_loop),
    ]);
    let result = Synth::with_samples(44_100, 1, Arc::clone(&patches), waveforms(), samples());
    assert_eq!(
        result.err(),
        Some(PatchError::Sample(SampleConfigError::MissingSample(9)))
    );
    assert_eq!(
        Synth::new(44_100, 0, Arc::clone(&patches), waveforms())
            .load_patch(1)
            .err(),
        Some(PatchError::Sample(SampleConfigError::MissingSample(9)))
    );

    let mut synth = Synth::with_samples(44_100, 0, patches, waveforms(), samples()).unwrap();
    synth.note_on(60, 127);
    assert_eq!(
        synth.load_patch(1),
        Err(PatchError::Sample(SampleConfigError::MissingSample(9)))
    );
    assert_eq!(synth.load_patch(2), Err(PatchError::FmWithSamples));
    assert_eq!(
        synth.load_patch(3),
        Err(PatchError::Sample(SampleConfigError::InvalidLoop))
    );
    assert_eq!(synth.load_patch(9), Err(PatchError::UnknownPatch(9)));
    assert_eq!(synth.control().source(), SoundSource::Oscillators);
    assert!(
        peak(&mut synth, 4_000) > 0,
        "failed loads must not stop the held note"
    );
}

#[test]
fn invalid_oscillator_patches_are_rejected_before_loading() {
    let mut unknown_waveform = oscillator_patch();
    unknown_waveform.voices[0].soundbank_index = 8;

    let mut unknown_grain = oscillator_patch();
    unknown_grain.voices[0].grains = true;
    unknown_grain.voices[0].grains_seq = [0, 8, 255, 255, 255, 255, 255, 255];

    let mut invalid_routing = oscillator_patch();
    invalid_routing.routering_config.lfo_to_voice[0] = 4;

    let mut invalid_glide = oscillator_patch();
    invalid_glide.voices[0].glide = true;
    invalid_glide.voices[0].glide_rate = 0;

    let mut invalid_overdrive = oscillator_patch();
    invalid_overdrive.overdrive_config.threshold = i16::MAX as u16 + 1;

    let patches = bank(vec![
        oscillator_patch(),
        unknown_waveform.clone(),
        unknown_grain,
        invalid_routing,
        invalid_glide,
        invalid_overdrive,
    ]);
    let mut synth =
        Synth::with_samples(44_100, 0, Arc::clone(&patches), waveforms(), samples()).unwrap();

    assert_eq!(synth.load_patch(1), Err(PatchError::UnknownWaveform(8)));
    assert_eq!(synth.load_patch(2), Err(PatchError::UnknownWaveform(8)));
    assert_eq!(synth.load_patch(3), Err(PatchError::InvalidRouting));
    assert_eq!(synth.load_patch(4), Err(PatchError::InvalidGlideRate));
    assert_eq!(
        synth.load_patch(5),
        Err(PatchError::InvalidOverdriveThreshold)
    );
    assert_eq!(synth.control().source(), SoundSource::Oscillators);

    assert_eq!(
        Synth::with_samples(
            44_100,
            0,
            bank(vec![unknown_waveform]),
            waveforms(),
            samples()
        )
        .err(),
        Some(PatchError::UnknownWaveform(8))
    );
}

#[test]
fn oscillator_only_controls_are_rejected_for_sample_patches() {
    let mut synth = synth(vec![sample_patch(sample_config()), oscillator_patch()]);
    let before = synth.control().get_current_patch();
    {
        let mut control = synth.control();
        assert!(!control.set_fm_enabled(true));
        assert!(!control.change_all_voices(1));
        assert!(!control.set_glide_enabled(true));
        assert!(!control.set_voices_detune(little_weirdo::synth::control::VoiceGroup::All, 3));
    }
    let after = synth.control().get_current_patch();
    assert_eq!(
        serde_json::to_value(&before).unwrap(),
        serde_json::to_value(&after).unwrap()
    );
    assert!(!after.fm_config.enabled);

    synth.control().change_main_volume(50);
    assert_eq!(
        synth.control().get_current_patch().mixer_config.gain_main,
        50
    );

    synth.load_patch(1).unwrap();
    assert!(synth.control().set_fm_enabled(true));
}

#[test]
fn stored_patches_must_be_playable_and_sources_round_trip() {
    let mut synth = synth(vec![sample_patch(sample_config())]);
    let mut changed = sample_config();
    changed.sample_id = 1;
    changed.base_key = 72;
    assert!(synth
        .control()
        .replace_stored_patch(0, sample_patch(changed)));
    synth.load_patch(0).unwrap();

    let saved = synth.control().get_current_patch();
    assert_eq!(saved.source, SoundSource::Samples(changed));
    let mut bytes = [0; 2048];
    let encoded = postcard::to_slice(&saved, &mut bytes).unwrap();
    let restored = Patch::from_postcard(encoded).unwrap();
    assert_eq!(restored.source, saved.source);

    changed.sample_id = 7;
    assert!(!synth
        .control()
        .replace_stored_patch(0, sample_patch(changed)));
    assert!(!synth.control().replace_stored_patch(5, oscillator_patch()));
    assert_eq!(
        synth.control().get_current_patch().source,
        SoundSource::Samples(changed.with_sample(1))
    );
}

trait WithSample {
    fn with_sample(self, id: u8) -> Self;
}

impl WithSample for SampleVoiceConfig {
    fn with_sample(mut self, id: u8) -> Self {
        self.sample_id = id;
        self
    }
}

#[test]
fn patches_without_a_source_are_oscillator_patches() {
    let mut json: serde_json::Value =
        serde_json::from_slice(&fs::read(format!("{PATCH_DIR}/original/bass.json")).unwrap())
            .unwrap();
    json.as_object_mut().unwrap().remove("source");
    let patch: Patch = serde_json::from_value(json).unwrap();
    assert_eq!(patch.source, SoundSource::Oscillators);

    // Postcard patches written before sample sources lack the trailing field.
    let mut bytes = [0; 2048];
    let encoded = postcard::to_slice(&patch, &mut bytes).unwrap();
    let without_source = &encoded[..encoded.len() - 3];
    let restored = Patch::from_postcard(without_source).unwrap();
    assert_eq!(restored.source, SoundSource::Oscillators);
}

#[test]
fn legacy_sample_patches_default_to_linear_without_masking_truncation() {
    let mut patch = sample_patch(sample_config());
    patch.logarithmic_envelopes = 255;
    let mut buffer = [0; 2048];
    let encoded = postcard::to_slice(&patch, &mut buffer).unwrap();
    let old = &encoded[..encoded.len() - 2];
    let decoded = Patch::from_postcard(old).unwrap();
    assert_eq!(decoded.source, patch.source);
    assert_eq!(decoded.logarithmic_envelopes, 0);
    assert!(Patch::from_postcard(&encoded[..encoded.len() - 4]).is_err());
}

#[test]
fn bundled_json_and_postcard_patches_match_and_play() {
    let mut json_names: Vec<_> = fs::read_dir(format!("{PATCH_DIR}/original"))
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "json"))
        .map(|entry| {
            entry
                .path()
                .file_stem()
                .unwrap()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    json_names.sort();
    assert!(json_names.iter().any(|name| name.starts_with("sampler_")));

    let mut real_samples = BoxedSamples::new();
    for id in 0..16 {
        let raw = fs::read(format!(
            "examples/soundbank/wavetable/samples/src/{id:03}_sample.raw"
        ))
        .unwrap();
        real_samples.add(BoxedSample::new(raw));
    }
    let real_samples = Arc::new(real_samples);
    let mut real_waveforms = BoxedWaveforms::new();
    for id in 0..55 {
        let raw = fs::read(format!(
            "examples/soundbank/synth/waveforms/src/{id:03}_sample.raw"
        ))
        .unwrap();
        real_waveforms.add(BoxedWaveform::new(&raw));
    }
    let real_waveforms = Arc::new(real_waveforms);

    for name in json_names {
        let from_json = read_patch(&name);
        let binary = fs::read(format!("{PATCH_DIR}/src/{name}.lwp")).unwrap();
        let from_postcard = Patch::from_postcard(&binary).unwrap();
        assert_eq!(
            serde_json::to_value(&from_json).unwrap(),
            serde_json::to_value(&from_postcard).unwrap(),
            "{name}.lwp is out of date; run little_weirdo_json_to_postcard"
        );
        if name.starts_with("sampler_") {
            assert!(
                matches!(from_json.source, SoundSource::Samples(_)),
                "{name}"
            );
        }

        let mut synth = Synth::with_samples(
            44_100,
            0,
            bank(vec![from_json]),
            Arc::clone(&real_waveforms),
            Arc::clone(&real_samples),
        )
        .unwrap_or_else(|error| panic!("{name}: {error:?}"));
        synth.note_on(if name == "sampler_drumkit" { 36 } else { 60 }, 127);
        assert!(peak(&mut synth, 8_000) > 0, "{name} is silent");
    }
}

#[test]
fn retriggering_a_sounding_sample_voice_does_not_jump() {
    let ramp: Vec<u8> = (0..20_000i32)
        .flat_map(|frame| ((frame * 2 - 20_000) as i16).to_le_bytes())
        .collect();
    let mut ramps = BoxedSamples::new();
    ramps.add(BoxedSample::new(ramp));
    let mut synth = Synth::with_samples(
        44_100,
        0,
        bank(vec![sample_patch(sample_config())]),
        waveforms(),
        Arc::new(ramps),
    )
    .unwrap();

    let max_step = |synth: &mut Synth, frames: usize, last: &mut i32| {
        let mut max_step = 0;
        for _ in 0..frames {
            let value = i32::from(synth.clock_and_output()[0]);
            max_step = max_step.max((value - *last).abs());
            *last = value;
        }
        max_step
    };
    let mut last = 0;
    synth.note_on(60, 127);
    max_step(&mut synth, 6_000, &mut last);
    synth.note_off(60);
    synth.note_on(60, 127);
    let step = max_step(&mut synth, 500, &mut last);
    assert!(step < 1_000, "click: step {step}");
}
