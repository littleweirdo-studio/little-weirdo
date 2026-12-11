//! Mode-aware selection and display of synth layers.

use little_weirdo::synth::{
    control::VoiceGroup,
    envelope::EnvelopeCurve,
    patch::{Patch, SoundSource, SynthMode},
};

pub(crate) struct Editor {
    pub(crate) patch: Patch,
    // Zero means all layers; the remaining values are one-based layer numbers.
    layer: usize,
}

impl Editor {
    pub(crate) fn new(patch: Patch) -> Self {
        Self { patch, layer: 0 }
    }

    pub(crate) fn replace_patch(&mut self, patch: Patch, reset_layer: bool) {
        self.patch = patch;
        if reset_layer || self.layer > self.layer_count() {
            self.layer = 0;
        }
    }

    pub(crate) fn layer_count(&self) -> usize {
        if self.patch.fm_config.enabled || self.patch.synth_config.mode == SynthMode::OctoPoly {
            0
        } else {
            self.patch.synth_config.mode.voices_per_note()
        }
    }

    pub(crate) fn step_layer(&mut self, forward: bool) {
        let count = self.layer_count() + 1;
        self.layer = if forward {
            (self.layer + 1) % count
        } else {
            (self.layer + count - 1) % count
        };
    }

    pub(crate) fn layer_label(&self) -> String {
        if self.layer == 0 {
            "All".to_owned()
        } else {
            format!("{} / {}", self.layer, self.layer_count())
        }
    }

    pub(crate) fn group(&self) -> VoiceGroup {
        use VoiceGroup::*;
        match (self.patch.synth_config.mode, self.layer) {
            (_, 0) | (SynthMode::OctoPoly, _) => All,
            (SynthMode::QuadPoly, 1) => First,
            (SynthMode::QuadPoly, _) => Second,
            (SynthMode::BiPoly, 1) => BiFirst,
            (SynthMode::BiPoly, 2) => BiSecond,
            (SynthMode::BiPoly, 3) => BiThird,
            (SynthMode::BiPoly, _) => BiFourth,
            (SynthMode::Mono, 1) => MonoFirst,
            (SynthMode::Mono, 2) => MonoSecond,
            (SynthMode::Mono, 3) => MonoThird,
            (SynthMode::Mono, 4) => MonoFourth,
            (SynthMode::Mono, 5) => MonoFifth,
            (SynthMode::Mono, 6) => MonoSixth,
            (SynthMode::Mono, 7) => MonoSeventh,
            (SynthMode::Mono, _) => MonoEighth,
        }
    }

    pub(crate) fn oscillator_controls_enabled(&self) -> bool {
        matches!(self.patch.source, SoundSource::Oscillators) && !self.patch.fm_config.enabled
    }

    /// Returns the representative value and whether values differ within the group.
    pub(crate) fn value<T: Copy + PartialEq>(&self, get: impl Fn(usize) -> T) -> (T, bool) {
        let first = get(self.group().representative_index());
        let stride = self.patch.synth_config.mode.voices_per_note();
        let mixed = (0..8)
            .filter(|&index| self.layer == 0 || index % stride == self.layer - 1)
            .any(|index| get(index) != first);
        (first, mixed)
    }

    pub(crate) fn envelope_curve(&self) -> (EnvelopeCurve, bool) {
        self.envelope_value(|index| {
            if self.patch.logarithmic_envelopes & (1 << index) != 0 {
                EnvelopeCurve::Logarithmic
            } else {
                EnvelopeCurve::Linear
            }
        })
    }

    pub(crate) fn reversed_envelope(&self) -> (bool, bool) {
        self.envelope_value(|index| self.patch.reversed_envelopes & (1 << index) != 0)
    }

    pub(crate) fn envelope_value<T: Copy + PartialEq>(
        &self,
        get: impl Fn(usize) -> T,
    ) -> (T, bool) {
        self.value(|voice| {
            let index = if self.patch.fm_config.enabled {
                voice
            } else {
                usize::from(self.patch.routering_config.voices_to_envelop[voice])
            };
            get(index)
        })
    }
}

pub(crate) fn mode_name(mode: SynthMode) -> &'static str {
    match mode {
        SynthMode::Mono => "Mono",
        SynthMode::BiPoly => "Bi",
        SynthMode::QuadPoly => "Quad",
        SynthMode::OctoPoly => "Octo",
    }
}

pub(crate) fn step_mode(mode: SynthMode, forward: bool) -> SynthMode {
    use SynthMode::*;
    match (mode, forward) {
        (Mono, true) | (QuadPoly, false) => BiPoly,
        (BiPoly, true) | (OctoPoly, false) => QuadPoly,
        (QuadPoly, true) | (Mono, false) => OctoPoly,
        (OctoPoly, true) | (BiPoly, false) => Mono,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn patch() -> Patch {
        serde_json::from_str(include_str!("../soundbank/synth/patches/piano.json")).unwrap()
    }

    #[test]
    fn mode_and_layer_selection_follow_voice_allocation() {
        let cases: &[(SynthMode, &[VoiceGroup])] = &[
            (
                SynthMode::Mono,
                &[
                    VoiceGroup::MonoFirst,
                    VoiceGroup::MonoSecond,
                    VoiceGroup::MonoThird,
                    VoiceGroup::MonoFourth,
                    VoiceGroup::MonoFifth,
                    VoiceGroup::MonoSixth,
                    VoiceGroup::MonoSeventh,
                    VoiceGroup::MonoEighth,
                ],
            ),
            (
                SynthMode::BiPoly,
                &[
                    VoiceGroup::BiFirst,
                    VoiceGroup::BiSecond,
                    VoiceGroup::BiThird,
                    VoiceGroup::BiFourth,
                ],
            ),
            (
                SynthMode::QuadPoly,
                &[VoiceGroup::First, VoiceGroup::Second],
            ),
            (SynthMode::OctoPoly, &[]),
        ];
        for (mode, expected) in cases {
            let mut patch = patch();
            patch.synth_config.mode = *mode;
            patch.fm_config.enabled = false;
            let mut editor = Editor::new(patch);
            assert_eq!(editor.group(), VoiceGroup::All);
            for group in *expected {
                editor.step_layer(true);
                assert_eq!(editor.group(), *group);
            }
            editor.step_layer(true);
            assert_eq!(editor.group(), VoiceGroup::All);
            editor.step_layer(false);
            assert_eq!(
                editor.group(),
                expected.last().copied().unwrap_or(VoiceGroup::All)
            );
        }
        assert_eq!(step_mode(SynthMode::OctoPoly, true), SynthMode::Mono);
        assert_eq!(step_mode(SynthMode::Mono, false), SynthMode::OctoPoly);
    }

    #[test]
    fn layer_values_detect_mixed_groups_and_follow_envelope_routes() {
        let mut patch = patch();
        patch.synth_config.mode = SynthMode::QuadPoly;
        patch.fm_config.enabled = false;
        for (i, voice) in patch.voices.iter_mut().enumerate() {
            voice.detune = if i % 2 == 0 { 3 } else { -2 };
        }
        patch.routering_config.voices_to_envelop = [2, 1, 2, 1, 2, 1, 2, 1];
        patch.envelops[2].attack_time = 123;
        patch.envelops[1].attack_time = 456;
        let mut editor = Editor::new(patch);
        assert_eq!(editor.value(|i| editor.patch.voices[i].detune), (3, true));
        editor.step_layer(true);
        assert_eq!(editor.value(|i| editor.patch.voices[i].detune), (3, false));
        assert_eq!(
            editor.envelope_value(|i| editor.patch.envelops[i].attack_time),
            (123, false)
        );
        editor.step_layer(true);
        assert_eq!(
            editor.envelope_value(|i| editor.patch.envelops[i].attack_time),
            (456, false)
        );
    }

    #[test]
    fn fm_and_sample_patches_disable_oscillator_editing() {
        let mut fm = patch();
        fm.fm_config.enabled = true;
        fm.synth_config.mode = SynthMode::QuadPoly;
        let editor = Editor::new(fm);
        assert!(!editor.oscillator_controls_enabled());
        assert_eq!(editor.layer_count(), 0);
        let sample: Patch =
            serde_json::from_str(include_str!("../soundbank/synth/patches/sf_flute.json")).unwrap();
        assert!(!Editor::new(sample).oscillator_controls_enabled());
        assert!(Editor::new(patch()).oscillator_controls_enabled());
    }
}
