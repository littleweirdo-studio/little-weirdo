use little_weirdo::effects::filter::{FilterSlope, KindOfFilter};
use little_weirdo::synth::{
    data::{
        patches::{BoxedPatch, BoxedPatches},
        waveforms::{BoxedWaveform, BoxedWaveforms},
    },
    noise::NoiseKind,
    patch::{Patch, PatchError, SynthMode},
    sample_voice::BoxedSamples,
    Synth, AMOUNT_OF_VOICES,
};
use std::sync::Arc;

#[test]
fn test_patch_deserialization_json() {
    // Test loading a patch from JSON file.
    let patch: Patch = serde_json::from_slice(include_bytes!(
        "../examples/soundbank/synth/patches/original/bass.json"
    ))
    .unwrap();

    // Verify the patch was loaded successfully.
    assert!(!patch.voices.is_empty());
    assert!(!patch.envelops.is_empty());
    assert!(!patch.lfos.is_empty());
    assert_eq!(patch.voices[0].noise, NoiseKind::None);
    assert!(patch.flanger_config.enabled);
    assert_eq!(patch.flanger_config.base_delay_time_ms, 10);
    assert_eq!(patch.flanger_config.depth_ms, 5);
    assert_eq!(patch.flanger_config.rate_hz, 5);
    assert_eq!(patch.flanger_config.mix_percentage, 40);
    assert!(!patch.fm_config.enabled);
    assert!(!patch.external_filter);
    assert_eq!(patch.digital_gain, 100);
    assert_eq!(patch.fm_config.carrier_waveform, 0);
    assert_eq!(patch.fm_config.modulator_waveform, 0);
    assert_eq!(patch.fm_config.modulator_ratio, 1);
    assert_eq!(patch.fm_config.modulation_depth_hz, 100);
    assert!(matches!(
        patch.filter_config.kind_of_filter,
        KindOfFilter::Low
    ));
    assert!(matches!(patch.filter_config.slope, FilterSlope::Db12));
}

#[test]
fn digital_gain_roundtrips_and_legacy_postcard_defaults_to_unity() {
    let mut patch: Patch = serde_json::from_slice(include_bytes!(
        "../examples/soundbank/synth/patches/original/bass.json"
    ))
    .unwrap();
    for gain in [0, 100, 200, u16::MAX] {
        patch.digital_gain = gain;
        let json = serde_json::to_string(&patch).unwrap();
        let decoded: Patch = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded.digital_gain, gain);
        let mut buffer = [0; 512];
        let bytes = postcard::to_slice(&patch, &mut buffer).unwrap();
        let decoded = Patch::from_postcard(bytes).unwrap();
        assert_eq!(decoded.digital_gain, gain);
    }

    patch.digital_gain = 100;
    for external in [false, true] {
        patch.external_filter = external;
        let mut buffer = [0; 512];
        let bytes = postcard::to_slice(&patch, &mut buffer).unwrap();
        let old_with_filter = &bytes[..bytes.len() - 4];
        let decoded = Patch::from_postcard(old_with_filter).unwrap();
        assert_eq!(decoded.digital_gain, 100);
        assert_eq!(decoded.external_filter, external);
        if !external {
            let old_without_filter = &bytes[..bytes.len() - 5];
            let decoded = Patch::from_postcard(old_without_filter).unwrap();
            assert_eq!(decoded.digital_gain, 100);
            assert!(!decoded.external_filter);
        }
    }

    patch.digital_gain = 300;
    let mut buffer = [0; 512];
    let bytes = postcard::to_slice(&patch, &mut buffer).unwrap();
    assert!(Patch::from_postcard(&bytes[..bytes.len() - 6]).is_err());
}

#[test]
fn test_fm_patch_postcard_roundtrip() {
    let mut patch: Patch = serde_json::from_slice(include_bytes!(
        "../examples/soundbank/synth/patches/original/bass.json"
    ))
    .unwrap();
    patch.fm_config.enabled = true;
    patch.fm_config.carrier_waveform = 3;
    patch.fm_config.modulator_ratio = 2;
    patch.fm_config.modulation_depth_hz = 350;

    let mut encoded = [0; 512];
    let encoded = postcard::to_slice(&patch, &mut encoded).unwrap();
    let decoded: Patch = postcard::from_bytes(encoded).unwrap();

    assert!(decoded.fm_config.enabled);
    assert_eq!(decoded.fm_config.carrier_waveform, 3);
    assert_eq!(decoded.fm_config.modulator_ratio, 2);
    assert_eq!(decoded.fm_config.modulation_depth_hz, 350);
    assert!(matches!(
        decoded.filter_config.kind_of_filter,
        KindOfFilter::Low
    ));
    assert!(matches!(decoded.filter_config.slope, FilterSlope::Db12));
}

#[test]
fn twenty_four_db_filter_mode_roundtrips_in_postcard() {
    let mut value: serde_json::Value = serde_json::from_slice(include_bytes!(
        "../examples/soundbank/synth/patches/original/bass.json"
    ))
    .unwrap();
    value["filter_config"]["slope"] = serde_json::Value::String("Db24".into());
    let patch: Patch = serde_json::from_value(value).unwrap();
    assert!(matches!(
        patch.filter_config.kind_of_filter,
        KindOfFilter::Low
    ));

    let mut encoded = [0; 512];
    let encoded = postcard::to_slice(&patch, &mut encoded).unwrap();
    let decoded: Patch = postcard::from_bytes(encoded).unwrap();

    assert!(matches!(
        decoded.filter_config.kind_of_filter,
        KindOfFilter::Low
    ));
    assert!(matches!(decoded.filter_config.slope, FilterSlope::Db24));
}

#[test]
fn shelf_kinds_and_gain_roundtrip_in_json_and_postcard() {
    let mut patch: Patch = serde_json::from_slice(include_bytes!(
        "../examples/soundbank/synth/patches/original/bass.json"
    ))
    .unwrap();
    for kind in [KindOfFilter::LowShelf, KindOfFilter::HighShelf] {
        for gain in [-12, 0, 12] {
            patch.filter_config.kind_of_filter = kind;
            patch.filter_config.resonance =
                little_weirdo::effects::filter::shelf_gain_control(gain);
            let json = serde_json::to_string(&patch).unwrap();
            let json_patch: Patch = serde_json::from_str(&json).unwrap();
            let mut buffer = [0; 512];
            let bytes = postcard::to_slice(&patch, &mut buffer).unwrap();
            let binary_patch = Patch::from_postcard(bytes).unwrap();
            for decoded in [json_patch, binary_patch] {
                assert_eq!(
                    core::mem::discriminant(&decoded.filter_config.kind_of_filter),
                    core::mem::discriminant(&kind)
                );
                assert_eq!(
                    decoded.filter_config.resonance,
                    patch.filter_config.resonance
                );
            }
        }
    }
}

#[test]
fn fm_example_patch_is_available_as_json_and_postcard() {
    let json_patch: Patch = serde_json::from_slice(include_bytes!(
        "../examples/soundbank/synth/patches/original/fm_basic.json"
    ))
    .unwrap();
    let postcard_patch = Patch::from_postcard(include_bytes!(
        "../examples/soundbank/synth/patches/src/fm_basic.lwp"
    ))
    .unwrap();

    for patch in [&json_patch, &postcard_patch] {
        assert_eq!(patch.name, "fm_basic");
        assert!(patch.fm_config.enabled);
        assert_eq!(patch.fm_config.carrier_waveform, 6);
        assert_eq!(patch.fm_config.modulator_waveform, 10);
        assert_eq!(patch.fm_config.modulator_ratio, 1);
        assert_eq!(patch.fm_config.modulation_depth_hz, 70);
        assert_eq!(patch.synth_config.mode, SynthMode::OctoPoly);
    }
}

#[test]
fn fm_carrier_waveform_is_serialized_in_postcard_asset() {
    let patch = Patch::from_postcard(include_bytes!(
        "../examples/soundbank/synth/patches/src/fm_basic.lwp"
    ))
    .unwrap();

    assert_eq!(patch.fm_config.carrier_waveform, 6);
    assert_eq!(patch.fm_config.modulator_waveform, 10);
    assert_eq!(patch.fm_config.modulator_ratio, 1);
    assert_eq!(patch.fm_config.modulation_depth_hz, 70);
}

#[test]
fn filter_source_roundtrips_and_legacy_postcard_defaults_to_internal() {
    let mut patch: Patch = serde_json::from_slice(include_bytes!(
        "../examples/soundbank/synth/patches/original/bass.json"
    ))
    .unwrap();
    for external in [false, true] {
        patch.external_filter = external;
        let mut buffer = [0; 512];
        let encoded = postcard::to_slice(&patch, &mut buffer).unwrap();
        let decoded = Patch::from_postcard(encoded).unwrap();
        assert_eq!(decoded.external_filter, external);
    }

    let legacy = include_bytes!("../examples/soundbank/synth/patches/src/fm_basic.lwp");
    let decoded = Patch::from_postcard(legacy).unwrap();
    assert!(!decoded.external_filter);
    assert!(decoded.fm_config.enabled);
    assert!(Patch::from_postcard(&legacy[..legacy.len() / 2]).is_err());

    let mut json = serde_json::to_value(&patch).unwrap();
    json["external_filter"] = serde_json::Value::Bool(true);
    let decoded: Patch = serde_json::from_value(json).unwrap();
    assert!(decoded.external_filter);
}

#[test]
fn filter_lfo_amount_defaults_roundtrips_and_is_validated() {
    let mut patch: Patch = serde_json::from_slice(include_bytes!(
        "../examples/soundbank/synth/patches/original/bass.json"
    ))
    .unwrap();
    assert_eq!(patch.lfo_to_filter_amount, 100);

    // JSON patches written before the control existed default to full depth.
    let mut value = serde_json::to_value(&patch).unwrap();
    value
        .as_object_mut()
        .unwrap()
        .remove("lfo_to_filter_amount");
    let legacy_json: Patch = serde_json::from_value(value).unwrap();
    assert_eq!(legacy_json.lfo_to_filter_amount, 100);

    for amount in [0, 1, 50, 100] {
        patch.lfo_to_filter_amount = amount;
        let json = serde_json::to_string(&patch).unwrap();
        let decoded: Patch = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded.lfo_to_filter_amount, amount);

        let mut buffer = [0; 512];
        let bytes = postcard::to_slice(&patch, &mut buffer).unwrap();
        let decoded = Patch::from_postcard(bytes).unwrap();
        assert_eq!(decoded.lfo_to_filter_amount, amount);
    }

    // Postcard assets from before the control was added default to full depth.
    let legacy = Patch::from_postcard(include_bytes!(
        "../examples/soundbank/synth/patches/src/fm_basic.lwp"
    ))
    .unwrap();
    assert_eq!(legacy.lfo_to_filter_amount, 100);

    patch.lfo_to_filter_amount = 101;
    assert_eq!(
        patch
            .validate(&BoxedSamples::new(), &BoxedWaveforms::new())
            .unwrap_err(),
        PatchError::InvalidLfoFilterAmount
    );
}

#[test]
fn legacy_external_bypasses_internal_but_independent_filters_run_together() {
    let mut patch: Patch = serde_json::from_slice(include_bytes!(
        "../examples/soundbank/synth/patches/original/bass.json"
    ))
    .unwrap();
    patch.filter_config.enabled = true;
    patch.filter_config.cutoff_frequency = 2000;
    patch.routering_config.lfo_to_filter = -1;
    for voice in &mut patch.voices {
        voice.soundbank_index = 0;
    }
    for lfo in &mut patch.lfos {
        lfo.soundbank_index = 0;
    }
    let mut waveforms = BoxedWaveforms::new();
    waveforms.add(BoxedWaveform::new(include_bytes!(
        "../examples/soundbank/synth/waveforms/src/000_sample.raw"
    )));
    let waveforms = Arc::new(waveforms);
    let make_synth = |patch| {
        let mut patches = BoxedPatches::new();
        patches.add(BoxedPatch::new(patch));
        Synth::new(44_100, 0, Arc::new(patches), Arc::clone(&waveforms))
    };
    let mut internal = make_synth(patch.clone());
    patch.external_filter = true;
    let mut external = make_synth(patch.clone());
    patch.external_filter_config = Some(patch.filter_config);
    let mut both = make_synth(patch.clone());
    patch.external_filter_config = None;
    patch.filter_config.enabled = false;
    let mut bypassed = make_synth(patch);
    for synth in [&mut internal, &mut external, &mut both, &mut bypassed] {
        synth.note_on(60, 127);
    }
    let mut internal_differs = false;
    for _ in 0..1_000 {
        let dry = bypassed.clock_and_output();
        assert_eq!(external.clock_and_output(), dry);
        let filtered = internal.clock_and_output();
        assert_eq!(both.clock_and_output(), filtered);
        internal_differs |= filtered != dry;
    }
    assert!(internal_differs);
}

#[test]
fn independent_filter_settings_roundtrip_and_legacy_migration() {
    let mut patch: Patch = serde_json::from_slice(include_bytes!(
        "../examples/soundbank/synth/patches/original/bass.json"
    ))
    .unwrap();
    for selected_external in [false, true] {
        for enabled in [false, true] {
            patch.external_filter = selected_external;
            patch.filter_config.enabled = enabled;
            patch.filter_config.cutoff_frequency = 1234;
            patch.external_filter_config = None;
            let mut buffer = [0; 512];
            let bytes = postcard::to_slice(&patch, &mut buffer).unwrap();
            let legacy = Patch::from_postcard(&bytes[..bytes.len() - 4]).unwrap();
            let (internal, external) = legacy.filter_configs();
            assert_eq!(internal.enabled, enabled && !selected_external);
            assert_eq!(external.enabled, enabled && selected_external);
            let mut json = serde_json::to_value(&patch).unwrap();
            json.as_object_mut()
                .unwrap()
                .remove("external_filter_config");
            let json: Patch = serde_json::from_value(json).unwrap();
            let (json_internal, json_external) = json.filter_configs();
            assert_eq!(json_internal.enabled, internal.enabled);
            assert_eq!(json_external.enabled, external.enabled);
        }
    }

    patch.normalize_filter_configs();
    patch.filter_config.enabled = true;
    patch.filter_config.cutoff_frequency = 2345;
    let external = patch.external_filter_config.as_mut().unwrap();
    external.enabled = true;
    external.cutoff_frequency = 8765;
    external.kind_of_filter = KindOfFilter::HighShelf;
    external.slope = FilterSlope::Db24;
    let json: Patch = serde_json::from_str(&serde_json::to_string(&patch).unwrap()).unwrap();
    let mut buffer = [0; 512];
    let bytes = postcard::to_slice(&patch, &mut buffer).unwrap();
    let binary = Patch::from_postcard(bytes).unwrap();
    for decoded in [json, binary] {
        assert!(decoded.filter_config.enabled);
        assert_eq!(decoded.filter_config.cutoff_frequency, 2345);
        let external = decoded.external_filter_config.unwrap();
        assert!(external.enabled);
        assert_eq!(external.cutoff_frequency, 8765);
        assert!(matches!(external.kind_of_filter, KindOfFilter::HighShelf));
        assert!(matches!(external.slope, FilterSlope::Db24));
    }
    for cut in 5..=9 {
        assert!(Patch::from_postcard(&bytes[..bytes.len() - cut]).is_err());
    }
}

#[test]
fn legacy_external_filter_migrates_and_both_filters_remain_independent() {
    let mut patch: Patch = serde_json::from_slice(include_bytes!(
        "../examples/soundbank/synth/patches/original/bass.json"
    ))
    .unwrap();
    patch.filter_config.enabled = true;
    patch.filter_config.cutoff_frequency = 1234;
    patch.routering_config.lfo_to_filter = 0;
    patch.external_filter = true;
    let mut patches = BoxedPatches::new();
    patches.add(BoxedPatch::new(patch));
    let mut waveforms = BoxedWaveforms::new();
    for bytes in [
        include_bytes!("../examples/soundbank/synth/waveforms/src/000_sample.raw").as_slice(),
        include_bytes!("../examples/soundbank/synth/waveforms/src/001_sample.raw").as_slice(),
        include_bytes!("../examples/soundbank/synth/waveforms/src/002_sample.raw").as_slice(),
        include_bytes!("../examples/soundbank/synth/waveforms/src/003_sample.raw").as_slice(),
        include_bytes!("../examples/soundbank/synth/waveforms/src/004_sample.raw").as_slice(),
    ] {
        waveforms.add(BoxedWaveform::new(bytes));
    }
    let mut synth = Synth::new(44_100, 0, Arc::new(patches), Arc::new(waveforms));
    synth.clock_and_output();
    assert!(synth.control().lfo_filter_cutoff().is_some());
    let saved = synth.control().get_current_patch();
    assert!(saved.external_filter);
    assert!(!saved.filter_config.enabled);
    assert!(saved.external_filter_config.unwrap().enabled);
    assert_eq!(saved.external_filter_config.unwrap().cutoff_frequency, 1234);

    let mut encoded = [0; 512];
    let bytes = postcard::to_slice(&saved, &mut encoded).unwrap();
    let restored = Patch::from_postcard(bytes).unwrap();
    assert!(synth.control().replace_stored_patch(0, restored));
    synth.control().set_external_filter(false);
    synth.control().toggle_filter();
    assert!(synth.control().filter_config(false).enabled);
    assert!(synth.control().filter_config(true).enabled);
    synth.load_patch(0).unwrap();
    let loaded = synth.control().get_current_patch();
    assert!(loaded.external_filter);
    assert!(!loaded.filter_config.enabled);
    assert!(loaded.external_filter_config.unwrap().enabled);
    synth.control().toggle_filter();
    synth.clock_and_output();
    assert!(synth.control().lfo_filter_cutoff().is_none());

    synth.control().set_external_filter(false);
    synth.control().toggle_filter();
    synth.clock_and_output();
    assert!(synth.control().lfo_filter_cutoff().is_some());
    assert_eq!(synth.control().filter_settings().1, 1234);
}

#[test]
fn test_patch_deserialization_json_accepts_fm_configuration() {
    let mut value: serde_json::Value = serde_json::from_slice(include_bytes!(
        "../examples/soundbank/synth/patches/original/bass.json"
    ))
    .unwrap();
    value["fm_config"] = serde_json::json!({
        "enabled": true,
        "modulator_waveform": 0,
        "modulator_ratio": 2,
        "modulation_depth_hz": 350
    });

    let patch: Patch = serde_json::from_value(value).unwrap();
    assert!(patch.fm_config.enabled);
    assert_eq!(patch.fm_config.carrier_waveform, 0);
    assert_eq!(patch.fm_config.modulator_waveform, 0);
    assert_eq!(patch.fm_config.modulator_ratio, 2);
    assert_eq!(patch.fm_config.modulation_depth_hz, 350);
}

#[test]
fn fm_patch_modulates_the_carrier_in_the_synth() {
    let mut fm_patch: Patch = serde_json::from_slice(include_bytes!(
        "../examples/soundbank/synth/patches/original/bass.json"
    ))
    .unwrap();
    fm_patch.fm_config.enabled = true;
    fm_patch.fm_config.modulator_waveform = 0;
    fm_patch.fm_config.modulator_ratio = 2;
    fm_patch.fm_config.modulation_depth_hz = 500;

    let mut dry_patch = fm_patch.clone();
    dry_patch.fm_config.enabled = false;

    let waveforms = {
        let mut waveforms = BoxedWaveforms::new();
        for bytes in [
            include_bytes!("../examples/soundbank/synth/waveforms/src/000_sample.raw").as_slice(),
            include_bytes!("../examples/soundbank/synth/waveforms/src/001_sample.raw").as_slice(),
            include_bytes!("../examples/soundbank/synth/waveforms/src/002_sample.raw").as_slice(),
            include_bytes!("../examples/soundbank/synth/waveforms/src/003_sample.raw").as_slice(),
            include_bytes!("../examples/soundbank/synth/waveforms/src/004_sample.raw").as_slice(),
        ] {
            waveforms.add(BoxedWaveform::new(bytes));
        }
        Arc::new(waveforms)
    };

    let mut fm_patches = BoxedPatches::new();
    fm_patches.add(BoxedPatch::new(fm_patch));
    let mut fm_synth = Synth::new(44_100, 0, Arc::new(fm_patches), Arc::clone(&waveforms));

    let mut dry_patches = BoxedPatches::new();
    dry_patches.add(BoxedPatch::new(dry_patch));
    let mut dry_synth = Synth::new(44_100, 0, Arc::new(dry_patches), waveforms);

    fm_synth.note_on(60, 127);
    dry_synth.note_on(60, 127);
    let differs = (0..1_000).any(|_| fm_synth.clock_and_output() != dry_synth.clock_and_output());

    assert!(differs);
}

#[test]
fn fm_carrier_waveform_is_used_and_can_be_changed_at_runtime() {
    let mut patch: Patch = serde_json::from_slice(include_bytes!(
        "../examples/soundbank/synth/patches/original/bass.json"
    ))
    .unwrap();
    patch.fm_config.enabled = true;
    patch.fm_config.carrier_waveform = 0;
    patch.fm_config.modulator_waveform = 0;
    patch.fm_config.modulator_ratio = 2;
    patch.fm_config.modulation_depth_hz = 0;
    patch.mixer_config.gain_voices = [100, 0, 0, 0, 0, 0, 0, 0];
    patch.mixer_config.gain_main = 100;
    patch.routering_config.voices_to_envelop = [0; AMOUNT_OF_VOICES];
    patch.filter_config.enabled = false;
    patch.overdrive_config.enabled = false;
    patch.bitcrunch_config.enabled = false;
    patch.delay_config.enabled = false;
    patch.flanger_config.enabled = false;

    let mut alternate_carrier_patch = patch.clone();
    alternate_carrier_patch.fm_config.carrier_waveform = 1;
    let waveforms = {
        let mut waveforms = BoxedWaveforms::new();
        for bytes in [
            include_bytes!("../examples/soundbank/synth/waveforms/src/000_sample.raw").as_slice(),
            include_bytes!("../examples/soundbank/synth/waveforms/src/001_sample.raw").as_slice(),
            include_bytes!("../examples/soundbank/synth/waveforms/src/002_sample.raw").as_slice(),
            include_bytes!("../examples/soundbank/synth/waveforms/src/003_sample.raw").as_slice(),
            include_bytes!("../examples/soundbank/synth/waveforms/src/004_sample.raw").as_slice(),
        ] {
            waveforms.add(BoxedWaveform::new(bytes));
        }
        Arc::new(waveforms)
    };
    let mut patches = BoxedPatches::new();
    patches.add(BoxedPatch::new(patch));
    let mut synth = Synth::new(44_100, 0, Arc::new(patches), Arc::clone(&waveforms));
    let mut alternate_patches = BoxedPatches::new();
    alternate_patches.add(BoxedPatch::new(alternate_carrier_patch));
    let mut alternate_synth = Synth::new(44_100, 0, Arc::new(alternate_patches), waveforms);

    assert_eq!(synth.control().fm_carrier_waveform(), 0);
    synth.note_on(60, 127);
    alternate_synth.note_on(60, 127);
    let output_differs =
        (0..1_000).any(|_| synth.clock_and_output() != alternate_synth.clock_and_output());

    assert!(output_differs);

    {
        let mut control = synth.control();
        control.adjust_fm_carrier_waveform(true);
        assert_eq!(control.fm_carrier_waveform(), 1);
        control.adjust_fm_carrier_waveform(false);
        assert_eq!(control.fm_carrier_waveform(), 0);
    }
}

#[test]
fn fm_max_velocity_does_not_mix_unallocated_carrier_slots() {
    let mut patch: Patch = serde_json::from_slice(include_bytes!(
        "../examples/soundbank/synth/patches/original/bass.json"
    ))
    .unwrap();
    patch.fm_config.enabled = true;
    patch.fm_config.modulator_waveform = 0;
    patch.fm_config.modulator_ratio = 2;
    patch.fm_config.modulation_depth_hz = 500;
    patch.mixer_config.gain_voices = [100, 0, 100, 0, 100, 0, 100, 0];
    patch.mixer_config.gain_main = 100;
    patch.routering_config.voices_to_envelop = [0; AMOUNT_OF_VOICES];
    patch.filter_config.enabled = false;
    patch.overdrive_config.enabled = false;
    patch.bitcrunch_config.enabled = false;
    patch.delay_config.enabled = false;
    patch.flanger_config.enabled = false;

    let mut single_carrier_patch = patch.clone();
    single_carrier_patch.mixer_config.gain_voices = [100, 0, 0, 0, 0, 0, 0, 0];

    let waveforms = {
        let mut waveforms = BoxedWaveforms::new();
        for bytes in [
            include_bytes!("../examples/soundbank/synth/waveforms/src/000_sample.raw").as_slice(),
            include_bytes!("../examples/soundbank/synth/waveforms/src/001_sample.raw").as_slice(),
            include_bytes!("../examples/soundbank/synth/waveforms/src/002_sample.raw").as_slice(),
            include_bytes!("../examples/soundbank/synth/waveforms/src/003_sample.raw").as_slice(),
            include_bytes!("../examples/soundbank/synth/waveforms/src/004_sample.raw").as_slice(),
        ] {
            waveforms.add(BoxedWaveform::new(bytes));
        }
        Arc::new(waveforms)
    };
    let mut patches = BoxedPatches::new();
    patches.add(BoxedPatch::new(patch));
    let mut synth = Synth::new(44_100, 0, Arc::new(patches), Arc::clone(&waveforms));

    let mut single_carrier_patches = BoxedPatches::new();
    single_carrier_patches.add(BoxedPatch::new(single_carrier_patch));
    let mut single_carrier_synth =
        Synth::new(44_100, 0, Arc::new(single_carrier_patches), waveforms);

    synth.note_on(60, 127);
    single_carrier_synth.note_on(60, 127);
    for _ in 0..4_000 {
        assert_eq!(
            synth.clock_and_output(),
            single_carrier_synth.clock_and_output()
        );
    }
}

#[test]
fn test_patch_deserialization_json_accepts_flanger_configuration() {
    let mut value: serde_json::Value = serde_json::from_slice(include_bytes!(
        "../examples/soundbank/synth/patches/original/bass.json"
    ))
    .unwrap();
    value["flanger_config"] = serde_json::json!({
        "enabled": true,
        "base_delay_time_ms": 2,
        "depth_ms": 1,
        "rate_hz": 3,
        "mix_percentage": 40
    });

    let patch: Patch = serde_json::from_value(value).unwrap();
    assert!(patch.flanger_config.enabled);
    assert_eq!(patch.flanger_config.base_delay_time_ms, 2);
    assert_eq!(patch.flanger_config.depth_ms, 1);
    assert_eq!(patch.flanger_config.rate_hz, 3);
    assert_eq!(patch.flanger_config.mix_percentage, 40);
}

#[test]
fn test_synth_mode_polyphony_matches_expected_note_limits() {
    assert_eq!(SynthMode::Mono as usize, 1);
    assert_eq!(SynthMode::BiPoly as usize, 2);
    assert_eq!(SynthMode::QuadPoly as usize, 4);
    assert_eq!(SynthMode::OctoPoly as usize, 8);

    assert_eq!(SynthMode::Mono.voices_per_note(), 8);
    assert_eq!(SynthMode::BiPoly.voices_per_note(), 4);
    assert_eq!(SynthMode::QuadPoly.voices_per_note(), 2);
    assert_eq!(SynthMode::OctoPoly.voices_per_note(), 1);

    assert_eq!(SynthMode::Mono.max_active_notes(), 1);
    assert_eq!(SynthMode::BiPoly.max_active_notes(), 2);
    assert_eq!(SynthMode::QuadPoly.max_active_notes(), 4);
    assert_eq!(SynthMode::OctoPoly.max_active_notes(), 8);
}
