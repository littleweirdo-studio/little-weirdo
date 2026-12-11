//! Audio stream lifecycle and live-output capture.

use crate::{AudioCommand, EditFeedback, commands::process_command};
use cpal::{
    Device, Sample, Stream, StreamConfig,
    traits::{DeviceTrait, StreamTrait},
};
use little_weirdo::synth;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU32, AtomicUsize, Ordering},
    mpsc,
};

pub(crate) const LIVE_SAMPLE_COUNT: usize = 256;

pub(crate) struct LiveAudio {
    samples: [AtomicU32; LIVE_SAMPLE_COUNT],
    write_index: AtomicUsize,
}

impl LiveAudio {
    pub(crate) fn new() -> Self {
        Self {
            samples: std::array::from_fn(|_| AtomicU32::new(0.0f32.to_bits())),
            write_index: AtomicUsize::new(0),
        }
    }

    fn push(&self, sample: f32) {
        let index = self.write_index.load(Ordering::Relaxed);
        self.samples[index % LIVE_SAMPLE_COUNT].store(sample.to_bits(), Ordering::Relaxed);
        self.write_index
            .store(index.wrapping_add(1), Ordering::Release);
    }

    pub(crate) fn snapshot(&self) -> Vec<(f64, f64)> {
        let end = self.write_index.load(Ordering::Acquire);
        let count = end.min(LIVE_SAMPLE_COUNT);
        let mut snapshot = vec![(0.0, 0.0); LIVE_SAMPLE_COUNT];
        for offset in 0..count {
            let index = end.wrapping_sub(count).wrapping_add(offset);
            let sample =
                f32::from_bits(self.samples[index % LIVE_SAMPLE_COUNT].load(Ordering::Relaxed));
            let x = (LIVE_SAMPLE_COUNT - count + offset) as f64;
            snapshot[LIVE_SAMPLE_COUNT - count + offset] = (x, sample as f64);
        }
        snapshot
    }
}

pub(crate) fn build_audio_stream(
    device: &Device,
    config: &StreamConfig,
    synth: Arc<Mutex<synth::Synth>>,
    live_audio: Arc<LiveAudio>,
    audio_rx: Arc<Mutex<mpsc::Receiver<AudioCommand>>>,
    edit_tx: mpsc::SyncSender<EditFeedback>,
) -> anyhow::Result<Stream> {
    let channels = config.channels as usize;
    let stream = device.build_output_stream(
        config,
        move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
            let mut synth = synth
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let commands = audio_rx
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            for command in commands.try_iter() {
                if let Some(feedback) = process_command(&mut synth, command) {
                    // The UI allows only one outstanding edit. Disconnection means it exited.
                    let _ = edit_tx.try_send(feedback);
                }
            }
            drop(commands);
            for frame in data.chunks_mut(channels) {
                let output = synth.clock_and_output();
                let left = Sample::from_sample(output[0]);
                let right = Sample::from_sample(output[1]);
                live_audio.push(left);
                for (index, sample) in frame.iter_mut().enumerate() {
                    *sample = if index % 2 == 0 { left } else { right };
                }
            }
        },
        |error| eprintln!("Audio stream error: {error}"),
        None,
    )?;
    stream.play()?;
    Ok(stream)
}
