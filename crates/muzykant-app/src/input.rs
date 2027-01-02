//! Where sound comes from: microphone, WAV file or a virtual piano.

use crate::{engine::Probe, i18n};
use cpal::{
    Sample, SampleFormat, SizedSample,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use muzykant_core::{KeyIndex, mic};
use muzykant_synth::VirtualPiano;
use rtrb::{Consumer, Producer, RingBuffer};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

const SYNTH_RATE: u32 = 48_000;
/// Long enough for the slowest settled reading.
const SYNTH_STRIKE_S: f64 = 2.8;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Synth,
    File(PathBuf),
    DefaultMicrophone,
    Microphone(String),
}

impl Source {
    /// `synth`, `mic` or a path.
    pub fn parse(text: &str) -> Self {
        match text {
            "synth" => Self::Synth,
            "mic" => Self::DefaultMicrophone,
            path => Self::File(path.into()),
        }
    }

    pub fn label(&self) -> String {
        match self {
            Self::Synth => i18n::INPUT_SYNTH.into(),
            Self::File(p) => p.file_name().unwrap_or(p.as_os_str()).to_string_lossy().into(),
            Self::DefaultMicrophone => i18n::INPUT_DEFAULT_MIC.into(),
            Self::Microphone(name) => name.clone(),
        }
    }
}

/// What the virtual piano is playing right now.
pub struct SynthControl {
    pub piano: VirtualPiano,
    pub key: KeyIndex,
    pub open: [bool; 3],
    /// Sounds only when asked, as a piano does while someone holds the lever.
    pub hold: bool,
    /// To be heard instead of a strike.
    said: Option<Vec<f32>>,
    changed: bool,
}

impl SynthControl {
    pub fn play(&mut self, key: KeyIndex, open: [bool; 3]) {
        self.changed |= key != self.key || open != self.open;
        (self.key, self.open) = (key, open);
    }

    pub fn strike(&mut self) {
        self.changed = true;
    }

    /// Lets the virtual microphone hear a test, or ends it.
    pub fn say(&mut self, sound: Option<Vec<f32>>) {
        self.said = sound;
        self.changed = true;
    }

    /// Turns a pin; the next strike comes at once.
    pub fn turn(&mut self, key: KeyIndex, string: usize, cents: f64) {
        self.piano.turn(key.get(), string, cents);
        self.changed = true;
    }
}

pub type SharedSynth = Arc<Mutex<SynthControl>>;

pub fn lock(synth: &SharedSynth) -> std::sync::MutexGuard<'_, SynthControl> {
    synth.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A running input. Dropping it stops the sound.
pub struct Input {
    /// Name of the microphone, if this is one.
    pub microphone: Option<String>,
    pub sample_rate: u32,
    pub dropouts: Arc<AtomicU64>,
    pub synth: Option<SharedSynth>,
    stop: Arc<AtomicBool>,
    _stream: Option<cpal::Stream>,
}

impl Drop for Input {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// The audio callback: copies the first channel into the ring buffer, nothing else.
pub struct Feed {
    ring: Producer<f32>,
    dropouts: Arc<AtomicU64>,
}

impl Feed {
    pub fn new(ring: Producer<f32>, dropouts: Arc<AtomicU64>) -> Self {
        Self { ring, dropouts }
    }

    pub fn write<T: Sample>(&mut self, data: &[T], channels: usize)
    where
        f32: cpal::FromSample<T>,
    {
        let mut lost = false;
        for x in data.iter().step_by(channels) {
            lost |= self.ring.push(f32::from_sample(*x)).is_err();
        }
        if lost {
            self.dropouts.fetch_add(1, Ordering::Relaxed);
        }
    }
}

pub fn microphones() -> Vec<String> {
    let Ok(devices) = cpal::default_host().input_devices() else { return Vec::new() };
    devices.filter_map(|d| Some(d.description().ok()?.name().to_owned())).collect()
}

/// Starts a source. The error is a sentence for the user.
pub fn open(source: &Source, key: KeyIndex, a4_hz: f64) -> Result<(Input, Consumer<f32>), String> {
    match source {
        Source::Synth => Ok(open_synth(key, a4_hz)),
        Source::File(path) => {
            let r = muzykant_store::wav::read(path)
                .map_err(|e| i18n::file_failed(&path.display().to_string(), &e.to_string()))?;
            let mut once = Some(r.samples);
            Ok(play(r.sample_rate, None, move || once.take()))
        }
        Source::DefaultMicrophone => {
            let device = cpal::default_host().default_input_device().ok_or(i18n::NO_MICROPHONE)?;
            open_device(&device)
        }
        Source::Microphone(name) => {
            let device = cpal::default_host()
                .input_devices()
                .map_err(|e| i18n::microphone_failed(&e.to_string()))?
                .find(|d| d.description().is_ok_and(|d| d.name() == name))
                .ok_or(i18n::NO_MICROPHONE)?;
            open_device(&device)
        }
    }
}

/// What the virtual microphone hears during a test: an honest one, in a quiet room.
pub fn virtual_probe(probe: Probe) -> Vec<f32> {
    const NOISE: f64 = 5e-4;
    let fs = f64::from(SYNTH_RATE);
    match probe {
        Probe::Speaker => {
            let mut rng = muzykant_synth::Rng::new(11);
            let mut sound = vec![0.0; (0.2 * fs) as usize];
            sound.extend(mic::speaker_signal(fs));
            sound.resize(((mic::SPEAKER_RECORD_S + 1.0) * fs) as usize, 0.0);
            sound.iter().map(|x| 0.4 * x + (NOISE * rng.normal()) as f32).collect()
        }
        Probe::Fork(hz) => {
            let hz = hz * (1.2f64 / 1200.0).exp2();
            muzykant_synth::fork(hz, 2.5, 1.0, mic::FORK_RECORD_S + 1.0, NOISE, SYNTH_RATE)
        }
    }
}

fn open_synth(key: KeyIndex, a4_hz: f64) -> (Input, Consumer<f32>) {
    let control = Arc::new(Mutex::new(SynthControl {
        piano: VirtualPiano::out_of_tune(7, a4_hz),
        key,
        open: [true; 3],
        hold: false,
        said: None,
        changed: false,
    }));
    let shared = Arc::clone(&control);
    play(SYNTH_RATE, Some(control), move || {
        let mut c = lock(&shared);
        if let Some(sound) = c.said.take() {
            c.changed = false;
            return Some(sound);
        }
        if c.hold && !c.changed {
            return Some(vec![0.0; SYNTH_RATE as usize / 10]);
        }
        c.changed = false;
        let (key, open) = (c.key.get(), c.open);
        Some(c.piano.strike(key, open, SYNTH_STRIKE_S, SYNTH_RATE))
    })
}

/// Plays buffers from `next` in real time until it runs out.
fn play(
    sample_rate: u32,
    synth: Option<SharedSynth>,
    mut next: impl FnMut() -> Option<Vec<f32>> + Send + 'static,
) -> (Input, Consumer<f32>) {
    let (producer, consumer) = RingBuffer::new(sample_rate as usize);
    let dropouts = Arc::new(AtomicU64::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let mut feed = Feed::new(producer, Arc::clone(&dropouts));
    let (stopped, watched) = (Arc::clone(&stop), synth.clone());
    std::thread::spawn(move || {
        let block = sample_rate as usize / 100;
        let mut due = Instant::now();
        while let Some(sound) = next() {
            // Rendering takes a while; do not catch up with a burst.
            due = due.max(Instant::now());
            for part in sound.chunks(block) {
                if stopped.load(Ordering::Relaxed) {
                    return;
                }
                if watched.as_ref().is_some_and(|s| lock(s).changed) {
                    break;
                }
                feed.write(part, 1);
                due += Duration::from_millis(10);
                std::thread::sleep(due.saturating_duration_since(Instant::now()));
            }
        }
    });
    (Input { microphone: None, sample_rate, dropouts, synth, stop, _stream: None }, consumer)
}

fn open_device(device: &cpal::Device) -> Result<(Input, Consumer<f32>), String> {
    let failed = |e: cpal::Error| i18n::microphone_failed(&e.to_string());
    let config = device.default_input_config().map_err(failed)?;
    let sample_rate = config.sample_rate();
    // One second: the DSP thread may stall for that long without losing sound.
    let (producer, consumer) = RingBuffer::new(sample_rate as usize);
    let dropouts = Arc::new(AtomicU64::new(0));
    let feed = Feed::new(producer, Arc::clone(&dropouts));
    let stream = match config.sample_format() {
        SampleFormat::F32 => build::<f32>(device, config.into(), feed, &dropouts),
        SampleFormat::I16 => build::<i16>(device, config.into(), feed, &dropouts),
        SampleFormat::I32 => build::<i32>(device, config.into(), feed, &dropouts),
        SampleFormat::U16 => build::<u16>(device, config.into(), feed, &dropouts),
        other => return Err(i18n::microphone_failed(&other.to_string())),
    }
    .map_err(failed)?;
    stream.play().map_err(failed)?;
    let stop = Arc::new(AtomicBool::new(false));
    let microphone = device.description().ok().map(|d| d.name().to_owned());
    let _stream = Some(stream);
    Ok((Input { microphone, sample_rate, dropouts, synth: None, stop, _stream }, consumer))
}

fn build<T: SizedSample>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    mut feed: Feed,
    dropouts: &Arc<AtomicU64>,
) -> Result<cpal::Stream, cpal::Error>
where
    f32: cpal::FromSample<T>,
{
    let channels = usize::from(config.channels.max(1));
    let errors = Arc::clone(dropouts);
    device.build_input_stream(
        config,
        move |data: &[T], _: &_| feed.write(data, channels),
        // Runs on the audio thread too, so it only counts.
        move |_| {
            errors.fetch_add(1, Ordering::Relaxed);
        },
        None,
    )
}
