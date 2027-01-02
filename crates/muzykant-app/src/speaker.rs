//! Plays the signals on the default output.

use crate::{i18n, signal::Cue};
use cpal::{
    FromSample, Sample, SampleFormat, SizedSample,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use rtrb::{Consumer, Producer, RingBuffer};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

/// The audio callback: copies the ring into every channel, silence when it is empty.
pub struct Drain {
    ring: Consumer<f32>,
}

impl Drain {
    pub fn new(ring: Consumer<f32>) -> Self {
        Self { ring }
    }

    pub fn fill<T: Sample + FromSample<f32>>(&mut self, data: &mut [T], channels: usize) {
        for frame in data.chunks_mut(channels) {
            frame.fill(T::from_sample(self.ring.pop().unwrap_or(0.0)));
        }
    }
}

struct Output {
    ring: Producer<f32>,
    sample_rate: u32,
    broken: Arc<AtomicBool>,
    _stream: cpal::Stream,
}

#[derive(Default)]
pub struct Speaker {
    output: Option<Output>,
    /// Opening a device takes time, so a failure is not repeated with every signal.
    problem: Option<String>,
    muted: bool,
    /// The long sound of a test; dropping it ends the sound.
    test: Option<Output>,
}

impl Speaker {
    /// Never touches a device. For tests and computers without sound.
    pub fn muted() -> Self {
        Self { muted: true, ..Self::default() }
    }

    /// Looks for a device now, also after an earlier failure.
    pub fn open(&mut self) -> Result<(), String> {
        self.problem = None;
        self.ready().map(|_| ())
    }

    fn ready(&mut self) -> Result<Option<&mut Output>, String> {
        if self.muted {
            return Ok(None);
        }
        if let Some(problem) = &self.problem {
            return Err(problem.clone());
        }
        if self.output.as_ref().is_some_and(|o| o.broken.load(Ordering::Relaxed)) {
            self.output = None;
        }
        if self.output.is_none() {
            self.output =
                Some(open(SIGNAL_ROOM_S).inspect_err(|e| self.problem = Some(e.clone()))?);
        }
        Ok(self.output.as_mut())
    }

    /// Plays a long sound, rendered for the sampling rate of the device.
    pub fn play_test(&mut self, render: impl FnOnce(f64) -> Vec<f32>) -> Result<(), String> {
        if self.muted {
            return Err(i18n::SPEAKER_MUTED.into());
        }
        self.test = None;
        let mut output = open(TEST_ROOM_S)?;
        for x in render(f64::from(output.sample_rate)) {
            if output.ring.push(x).is_err() {
                break;
            }
        }
        self.test = Some(output);
        Ok(())
    }

    pub fn stop_test(&mut self) {
        self.test = None;
    }

    /// Queues the signal and says when its last tone will begin. The error is a sentence for
    /// the user.
    pub fn play(&mut self, cue: Cue) -> Result<Instant, String> {
        let Some(output) = self.ready()? else { return Ok(Instant::now()) };
        let waiting = output.ring.buffer().capacity() - output.ring.slots();
        let wait = Duration::from_secs_f64(waiting as f64 / f64::from(output.sample_rate));
        for x in cue.render(output.sample_rate) {
            if output.ring.push(x).is_err() {
                break;
            }
        }
        Ok(Instant::now() + wait + cue.last_onset())
    }
}

/// How much sound can wait for the device.
const SIGNAL_ROOM_S: usize = 2;
const TEST_ROOM_S: usize = 15;

fn open(room_s: usize) -> Result<Output, String> {
    let failed = |e: cpal::Error| i18n::speaker_failed(&e.to_string());
    let device = cpal::default_host().default_output_device().ok_or(i18n::NO_SPEAKER)?;
    let config = device.default_output_config().map_err(failed)?;
    let sample_rate = config.sample_rate();
    let (ring, consumer) = RingBuffer::new(room_s * sample_rate as usize);
    let broken = Arc::new(AtomicBool::new(false));
    let drain = Drain::new(consumer);
    let stream = match config.sample_format() {
        SampleFormat::F32 => build::<f32>(&device, config.into(), drain, &broken),
        SampleFormat::I16 => build::<i16>(&device, config.into(), drain, &broken),
        SampleFormat::I32 => build::<i32>(&device, config.into(), drain, &broken),
        SampleFormat::U16 => build::<u16>(&device, config.into(), drain, &broken),
        other => return Err(i18n::speaker_failed(&other.to_string())),
    }
    .map_err(failed)?;
    stream.play().map_err(failed)?;
    Ok(Output { ring, sample_rate, broken, _stream: stream })
}

fn build<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    mut drain: Drain,
    broken: &Arc<AtomicBool>,
) -> Result<cpal::Stream, cpal::Error> {
    let channels = usize::from(config.channels.max(1));
    let broken = Arc::clone(broken);
    device.build_output_stream(
        config,
        move |data: &mut [T], _: &_| drain.fill(data, channels),
        // A lost block is not worth a word, a lost device is found by the next signal.
        move |e| {
            use cpal::ErrorKind::{DeviceNotAvailable, StreamInvalidated};
            if matches!(e.kind(), DeviceNotAvailable | StreamInvalidated) {
                broken.store(true, Ordering::Relaxed);
            }
        },
        None,
    )
}
