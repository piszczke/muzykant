//! Mono WAV in 32-bit float. Reading accepts whatever recorders produce.

use hound::{SampleFormat, WavReader, WavSpec, WavWriter};
use std::path::Path;

#[derive(Debug, thiserror::Error)]
pub enum WavError {
    #[error("cannot read or write WAV: {0}")]
    Wav(#[from] hound::Error),
    #[error("WAV has no samples")]
    Empty,
    #[error("sample rate of {0} Hz is not between 8 and 384 kHz")]
    SampleRate(u32),
    #[error("WAV is too long, split it")]
    TooLong,
}

/// Buffers follow the sample rate, so a made-up one could take all the memory.
const SAMPLE_RATES: std::ops::RangeInclusive<u32> = 8_000..=384_000;
/// All channels together: over half an hour of stereo at 48 kHz, 800 MB in memory.
const MAX_SAMPLES: u32 = 200_000_000;

pub struct Recording {
    pub sample_rate: u32,
    pub samples: Vec<f32>,
    /// The other channel of a stereo file, for comparison.
    pub other: Option<Vec<f32>>,
}

/// Reads one channel. In multichannel files the loudest one is taken, because
/// averaging spaced microphones can cancel partials.
pub fn read(path: &Path) -> Result<Recording, WavError> {
    let mut reader = WavReader::open(path)?;
    let spec = reader.spec();
    if !SAMPLE_RATES.contains(&spec.sample_rate) {
        return Err(WavError::SampleRate(spec.sample_rate));
    }
    if reader.len() > MAX_SAMPLES {
        return Err(WavError::TooLong);
    }
    let all: Vec<f32> = match spec.sample_format {
        SampleFormat::Float => reader.samples::<f32>().collect::<Result<_, _>>()?,
        SampleFormat::Int => {
            let full = (1u64 << (spec.bits_per_sample - 1)) as f32;
            reader.samples::<i32>().map(|s| s.map(|v| v as f32 / full)).collect::<Result<_, _>>()?
        }
    };
    let channels = usize::from(spec.channels.max(1));
    let energy = |c: usize| -> f64 {
        all.iter().skip(c).step_by(channels).map(|x| f64::from(*x).powi(2)).sum()
    };
    let loudest = (0..channels).max_by(|a, b| energy(*a).total_cmp(&energy(*b))).unwrap_or(0);
    let channel =
        |c: usize| -> Vec<f32> { all.iter().skip(c).step_by(channels).copied().collect() };
    let samples = channel(loudest);
    if samples.is_empty() {
        return Err(WavError::Empty);
    }
    let other = (channels == 2).then(|| channel(1 - loudest));
    Ok(Recording { sample_rate: spec.sample_rate, samples, other })
}

pub fn write(path: &Path, sample_rate: u32, samples: &[f32]) -> Result<(), WavError> {
    let spec = WavSpec {
        channels: 1,
        sample_rate,
        bits_per_sample: 32,
        sample_format: SampleFormat::Float,
    };
    let mut writer = WavWriter::create(path, spec)?;
    for s in samples {
        writer.write_sample(*s)?;
    }
    writer.finalize()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn float_mono_round_trip_is_exact() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.wav");
        let x = [0.0, 0.5, -0.25, 1.0e-6];
        write(&path, 48_000, &x).unwrap();
        let r = read(&path).unwrap();
        assert_eq!((r.sample_rate, r.samples.as_slice()), (48_000, x.as_slice()));
    }

    #[test]
    fn stereo_16_bit_gives_the_louder_channel() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s.wav");
        let spec = WavSpec {
            channels: 2,
            sample_rate: 44_100,
            bits_per_sample: 16,
            sample_format: SampleFormat::Int,
        };
        let mut w = WavWriter::create(&path, spec).unwrap();
        for v in [10i16, 16384, -10, -16384] {
            w.write_sample(v).unwrap();
        }
        w.finalize().unwrap();
        let r = read(&path).unwrap();
        assert_eq!(r.samples, [0.5, -0.5]);
        assert_eq!(r.other.unwrap().len(), 2);
    }
}
