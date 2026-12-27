use crate::audio::{normalize_audio, TARGET_SAMPLE_RATE};
use sherpa_onnx::{
    OfflineModelConfig, OfflineNemoEncDecCtcModelConfig, OfflineRecognizer,
    OfflineRecognizerConfig, OfflineTransducerModelConfig, OfflineWhisperModelConfig,
};
use std::fs;
use std::path::{Path, PathBuf};

const MIN_CHUNK_SEC: usize = 12;
const MAX_CHUNK_SEC: usize = 24;
const RMS_WINDOW_SAMPLES: usize = (TARGET_SAMPLE_RATE as usize) / 20; // 50 ms

pub enum ModelLayout {
    Transducer {
        encoder: PathBuf,
        decoder: PathBuf,
        joiner: PathBuf,
        tokens: PathBuf,
    },
    Whisper {
        encoder: PathBuf,
        decoder: PathBuf,
        tokens: PathBuf,
    },
    NemoCtc {
        model: PathBuf,
        tokens: PathBuf,
    },
}

fn find_file<F>(dir: &Path, predicate: F) -> Option<PathBuf>
where
    F: Fn(&str) -> bool,
{
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.filter_map(|e| e.ok()) {
        let path = entry.path();
        if path.is_file() {
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                if predicate(&name.to_lowercase()) {
                    return Some(path);
                }
            }
        }
    }
    None
}

pub fn detect_model_layout(model_dir: &Path) -> Result<ModelLayout, String> {
    if !model_dir.is_dir() {
        return Err(format!("Model directory does not exist: {}", model_dir.display()));
    }

    let tokens = find_file(model_dir, |n| n.ends_with("tokens.txt"))
        .ok_or_else(|| "Missing tokens.txt in model directory".to_string())?;

    let encoder = find_file(model_dir, |n| n.contains("encoder") && n.ends_with(".onnx"));
    let decoder = find_file(model_dir, |n| n.contains("decoder") && n.ends_with(".onnx"));
    let joiner = find_file(model_dir, |n| n.contains("joiner") && n.ends_with(".onnx"));

    if let (Some(encoder), Some(decoder), Some(joiner)) = (&encoder, &decoder, &joiner) {
        return Ok(ModelLayout::Transducer {
            encoder: encoder.clone(),
            decoder: decoder.clone(),
            joiner: joiner.clone(),
            tokens,
        });
    }

    if let (Some(encoder), Some(decoder)) = (encoder, decoder) {
        return Ok(ModelLayout::Whisper {
            encoder,
            decoder,
            tokens,
        });
    }

    if let Some(model) = find_file(model_dir, |n| n.starts_with("model") && n.ends_with(".onnx")) {
        return Ok(ModelLayout::NemoCtc { model, tokens });
    }

    Err(
        "Could not detect ONNX model files. Expected Transducer (encoder/decoder/joiner), Whisper (encoder/decoder), or NeMo CTC (model*.onnx) with tokens.txt."
            .to_string(),
    )
}

fn path_to_string(p: &Path) -> String {
    p.to_string_lossy().to_string()
}

pub fn create_recognizer(model_dir: &Path) -> Result<OfflineRecognizer, String> {
    let layout = detect_model_layout(model_dir)?;
    let num_threads = std::thread::available_parallelism()
        .map(|n| n.get().clamp(2, 4) as i32)
        .unwrap_or(2);

    let mut model_config = OfflineModelConfig::default();
    model_config.num_threads = num_threads;
    model_config.provider = Some("cpu".to_string());
    model_config.debug = false;

    let mut config = OfflineRecognizerConfig::default();

    match layout {
        ModelLayout::Transducer {
            encoder,
            decoder,
            joiner,
            tokens,
        } => {
            model_config.transducer = OfflineTransducerModelConfig {
                encoder: Some(path_to_string(&encoder)),
                decoder: Some(path_to_string(&decoder)),
                joiner: Some(path_to_string(&joiner)),
            };
            model_config.tokens = Some(path_to_string(&tokens));
            // Shenava-Rizeh Zipformer2 RNN-T performs significantly better with modified_beam_search
            config.decoding_method = Some("modified_beam_search".to_string());
            config.max_active_paths = 4;
        }
        ModelLayout::Whisper {
            encoder,
            decoder,
            tokens,
        } => {
            model_config.whisper = OfflineWhisperModelConfig {
                encoder: Some(path_to_string(&encoder)),
                decoder: Some(path_to_string(&decoder)),
                language: Some("fa".to_string()),
                task: Some("transcribe".to_string()),
                tail_paddings: -1,
                enable_token_timestamps: false,
                enable_segment_timestamps: false,
            };
            model_config.tokens = Some(path_to_string(&tokens));
            config.decoding_method = Some("greedy_search".to_string());
        }
        ModelLayout::NemoCtc { model, tokens } => {
            model_config.nemo_ctc = OfflineNemoEncDecCtcModelConfig {
                model: Some(path_to_string(&model)),
            };
            model_config.model_type = Some("nemo_ctc".to_string());
            model_config.tokens = Some(path_to_string(&tokens));
            config.decoding_method = Some("greedy_search".to_string());
        }
    }

    config.model_config = model_config;

    OfflineRecognizer::create(&config)
        .ok_or_else(|| "Failed to initialize sherpa-onnx OfflineRecognizer".to_string())
}

/// Split audio into natural segments between MIN_CHUNK_SEC and MAX_CHUNK_SEC
/// by finding the lowest-energy valley (pause/breath) in each search window.
/// This avoids slicing sung words in half at arbitrary 30s boundaries.
pub fn compute_adaptive_chunks(samples: &[f32]) -> Vec<(usize, usize)> {
    let sr = TARGET_SAMPLE_RATE as usize;
    let min_len = MIN_CHUNK_SEC * sr;
    let max_len = MAX_CHUNK_SEC * sr;

    if samples.len() <= max_len {
        return vec![(0, samples.len())];
    }

    let mut chunks = Vec::new();
    let mut start = 0;

    while start < samples.len() {
        let remaining = samples.len() - start;
        if remaining <= max_len {
            chunks.push((start, samples.len()));
            break;
        }

        let search_start = start + min_len;
        let search_end = (start + max_len).min(samples.len());
        let mut best_split = (search_start + search_end) / 2;
        let mut lowest_energy = f32::MAX;

        let mut pos = search_start;
        while pos + RMS_WINDOW_SAMPLES <= search_end {
            let slice = &samples[pos..pos + RMS_WINDOW_SAMPLES];
            let energy: f32 = slice.iter().map(|s| s * s).sum::<f32>() / slice.len() as f32;
            if energy < lowest_energy {
                lowest_energy = energy;
                best_split = pos + RMS_WINDOW_SAMPLES / 2;
            }
            pos += RMS_WINDOW_SAMPLES;
        }

        chunks.push((start, best_split));
        start = best_split;
    }

    chunks
}

pub fn transcribe_chunked<F>(
    recognizer: &OfflineRecognizer,
    samples: &[f32],
    mut on_progress: F,
) -> Result<(Vec<String>, Vec<f32>), String>
where
    F: FnMut(u8),
{
    if samples.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }

    let total_duration = samples.len() as f32 / TARGET_SAMPLE_RATE as f32;
    let ranges = compute_adaptive_chunks(samples);
    let total_chunks = ranges.len().max(1);
    let mut all_tokens: Vec<String> = Vec::new();
    let mut all_timestamps: Vec<f32> = Vec::new();

    for (chunk_idx, &(start_idx, end_idx)) in ranges.iter().enumerate() {
        let raw_chunk = &samples[start_idx..end_idx];
        let offset_sec = start_idx as f32 / TARGET_SAMPLE_RATE as f32;
        let chunk_dur = raw_chunk.len() as f32 / TARGET_SAMPLE_RATE as f32;

        // Only skip true digital silence so quiet acoustic verses are preserved
        let rms = (raw_chunk.iter().map(|s| s * s).sum::<f32>() / raw_chunk.len().max(1) as f32).sqrt();
        if rms >= 0.0008 {
            let norm_chunk = normalize_audio(raw_chunk.to_vec());
            let stream = recognizer.create_stream();
            stream.accept_waveform(TARGET_SAMPLE_RATE as i32, &norm_chunk);
            recognizer.decode(&stream);

            if let Some(result) = stream.get_result() {
                // Whisper uses byte-level BPE tokens which split multi-byte Persian UTF-8 chars;
                // always use `result.text` when tokens contain replacement chars or are empty.
                let has_broken_utf8_tokens = result.tokens.iter().any(|t| t.contains('\u{FFFD}'));
                let use_plain_text = result.tokens.is_empty()
                    || has_broken_utf8_tokens
                    || result.timestamps.is_none();
                let mut chunk_tokens = if use_plain_text && !result.text.trim().is_empty() {
                    result
                        .text
                        .split_whitespace()
                        .map(|w| format!("▁{w}"))
                        .collect()
                } else {
                    result.tokens
                };
                let mut chunk_ts = if use_plain_text {
                    Vec::new()
                } else {
                    result.timestamps.unwrap_or_default()
                };

                if chunk_ts.len() < chunk_tokens.len() {
                    let step = chunk_dur / chunk_tokens.len().max(1) as f32;
                    chunk_ts = (0..chunk_tokens.len()).map(|i| i as f32 * step).collect();
                }

                for ts in &mut chunk_ts {
                    *ts = (*ts + offset_sec).clamp(0.0, (total_duration - 0.1).max(0.0));
                }

                all_tokens.append(&mut chunk_tokens);
                all_timestamps.append(&mut chunk_ts);
            }
        }

        let ratio = (chunk_idx + 1) as f32 / total_chunks as f32;
        let percent = (35.0 + ratio * 55.0).round().clamp(35.0, 90.0) as u8;
        on_progress(percent);
    }

    Ok((all_tokens, all_timestamps))
}
