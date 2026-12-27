use rubato::{FftFixedIn, Resampler};
use std::fs::File;
use std::path::Path;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

pub const TARGET_SAMPLE_RATE: u32 = 16_000;

/// Decode any supported audio file (MP3, FLAC, WAV, OGG, M4A/AAC),
/// downmix to mono f32 normalized in [-1.0, 1.0], resample cleanly to 16 kHz,
/// remove sub-bass rumble (<80Hz) while preserving full vocal bandwidth (up to 8kHz),
/// and normalize loudness so quiet passages are not lost.
pub fn decode_and_prepare(path: &Path) -> Result<Vec<f32>, String> {
    let file = File::open(path).map_err(|e| format!("Failed to open audio file: {e}"))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());

    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }

    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| format!("Unsupported or invalid audio format: {e}"))?;

    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or_else(|| "No supported audio track found in file".to_string())?;

    let track_id = track.id;
    let source_sample_rate = track
        .codec_params
        .sample_rate
        .ok_or_else(|| "Audio stream missing sample rate metadata".to_string())?;

    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| format!("Failed to initialize audio decoder: {e}"))?;

    let mut mono_samples: Vec<f32> = Vec::new();
    let mut sample_buf: Option<SampleBuffer<f32>> = None;

    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymphoniaError::IoError(err))
                if err.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break;
            }
            Err(SymphoniaError::ResetRequired) => {
                decoder.reset();
                continue;
            }
            Err(_) => break,
        };

        if packet.track_id() != track_id {
            continue;
        }

        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(SymphoniaError::IoError(_)) => break,
            Err(e) => return Err(format!("Audio decode error: {e}")),
        };

        let spec = *decoded.spec();
        let channels = spec.channels.count().max(1);
        let capacity = decoded.capacity() as u64;

        let buf = sample_buf.get_or_insert_with(|| SampleBuffer::<f32>::new(capacity, spec));
        if buf.capacity() < decoded.frames() * channels {
            *buf = SampleBuffer::<f32>::new(capacity, spec);
        }

        buf.copy_interleaved_ref(decoded);
        let interleaved = buf.samples();

        for frame in interleaved.chunks_exact(channels) {
            let sum: f32 = frame.iter().copied().sum();
            let sample = (sum / channels as f32).clamp(-1.0, 1.0);
            mono_samples.push(sample);
        }
    }

    if mono_samples.is_empty() {
        return Err("Decoded audio stream is empty".to_string());
    }

    let resampled = if source_sample_rate != TARGET_SAMPLE_RATE {
        resample_mono(&mono_samples, source_sample_rate, TARGET_SAMPLE_RATE)?
    } else {
        mono_samples
    };

    let filtered = apply_gentle_highpass(resampled, TARGET_SAMPLE_RATE as f32, 80.0);
    Ok(normalize_audio(filtered))
}

fn resample_mono(input: &[f32], src_rate: u32, dst_rate: u32) -> Result<Vec<f32>, String> {
    let chunk_size = 1024;
    let mut resampler =
        FftFixedIn::<f32>::new(src_rate as usize, dst_rate as usize, chunk_size, 2, 1)
            .map_err(|e| format!("Failed to create resampler: {e}"))?;

    let delay = resampler.output_delay();
    let expected_len = ((input.len() as u64 * dst_rate as u64) / src_rate as u64) as usize;
    let mut output = Vec::with_capacity(expected_len + delay + chunk_size);

    let mut pos = 0;
    while pos < input.len() {
        let end = (pos + chunk_size).min(input.len());
        let mut chunk = input[pos..end].to_vec();
        if chunk.len() < chunk_size {
            chunk.resize(chunk_size, 0.0);
        }
        let res = resampler
            .process(&[chunk], None)
            .map_err(|e| format!("Resampling failed: {e}"))?;
        if let Some(ch0) = res.first() {
            output.extend_from_slice(ch0);
        }
        pos += chunk_size;
    }

    // Flush internal FFT delay so the end of the track is preserved
    let zeros = vec![0.0f32; chunk_size];
    while output.len() < expected_len + delay {
        let res = resampler
            .process(&[zeros.clone()], None)
            .map_err(|e| format!("Resampling flush failed: {e}"))?;
        if let Some(ch0) = res.first() {
            output.extend_from_slice(ch0);
        } else {
            break;
        }
    }

    if output.len() > delay {
        output.drain(0..delay);
    }
    if output.len() > expected_len {
        output.truncate(expected_len);
    }

    Ok(output)
}

/// Gentle 2nd-order Butterworth high-pass at 80Hz to remove DC offset and heavy
/// sub-bass kick rumble without harming male/female vocal fundamentals or sibilants.
fn apply_gentle_highpass(mut samples: Vec<f32>, sample_rate: f32, cutoff_hz: f32) -> Vec<f32> {
    let hp = Biquad::highpass(sample_rate, cutoff_hz, 0.7071);
    let mut state = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for s in &mut samples {
        *s = hp.process(*s, &mut state).clamp(-1.0, 1.0);
    }
    samples
}

/// Normalize peak/RMS loudness gently so soft tracks reach a clean ASR level.
pub fn normalize_audio(mut samples: Vec<f32>) -> Vec<f32> {
    if samples.is_empty() {
        return samples;
    }
    let peak = samples
        .iter()
        .fold(0.0f32, |acc, &s| acc.max(s.abs()));
    if peak < 1e-5 {
        return samples;
    }
    let rms = (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt();
    let target_rms = 0.14f32;
    let rms_gain = if rms > 1e-5 {
        (target_rms / rms).clamp(0.5, 4.0)
    } else {
        1.0
    };
    let max_safe_gain = 0.95 / peak;
    let gain = rms_gain.min(max_safe_gain);

    if (gain - 1.0).abs() > 0.02 {
        for s in &mut samples {
            *s = (*s * gain).clamp(-1.0, 1.0);
        }
    }
    samples
}

struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
}

impl Biquad {
    fn highpass(fs: f32, f0: f32, q: f32) -> Self {
        let omega = 2.0 * std::f32::consts::PI * f0 / fs;
        let cos_w = omega.cos();
        let alpha = omega.sin() / (2.0 * q);

        let b0 = (1.0 + cos_w) * 0.5;
        let b1 = -(1.0 + cos_w);
        let b2 = (1.0 + cos_w) * 0.5;
        let a0 = 1.0 + alpha;
        let a1 = -2.0 * cos_w;
        let a2 = 1.0 - alpha;

        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
        }
    }

    fn process(&self, x: f32, state: &mut (f32, f32, f32, f32)) -> f32 {
        let (x1, x2, y1, y2) = *state;
        let y = self.b0 * x + self.b1 * x1 + self.b2 * x2 - self.a1 * y1 - self.a2 * y2;
        *state = (x, x1, y, y1);
        y
    }
}
