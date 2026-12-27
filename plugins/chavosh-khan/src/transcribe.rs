use crate::audio::TARGET_SAMPLE_RATE;
use sherpa_onnx::{
    OfflineModelConfig, OfflineNemoEncDecCtcModelConfig, OfflineRecognizer,
    OfflineRecognizerConfig, OfflineTransducerModelConfig,
};
use std::fs;
use std::path::{Path, PathBuf};

const CHUNK_SECONDS: usize = 30;
const CHUNK_SAMPLES: usize = CHUNK_SECONDS * TARGET_SAMPLE_RATE as usize;

pub enum ModelLayout {
    Transducer {
        encoder: PathBuf,
        decoder: PathBuf,
        joiner: PathBuf,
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

    let tokens = find_file(model_dir, |n| n == "tokens.txt")
        .ok_or_else(|| "Missing tokens.txt in model directory".to_string())?;

    let encoder = find_file(model_dir, |n| n.starts_with("encoder") && n.ends_with(".onnx"));
    let decoder = find_file(model_dir, |n| n.starts_with("decoder") && n.ends_with(".onnx"));
    let joiner = find_file(model_dir, |n| n.starts_with("joiner") && n.ends_with(".onnx"));

    if let (Some(encoder), Some(decoder), Some(joiner)) = (encoder, decoder, joiner) {
        return Ok(ModelLayout::Transducer {
            encoder,
            decoder,
            joiner,
            tokens,
        });
    }

    if let Some(model) = find_file(model_dir, |n| n.starts_with("model") && n.ends_with(".onnx")) {
        return Ok(ModelLayout::NemoCtc { model, tokens });
    }

    Err(
        "Could not detect Shenava ONNX model files. Expected either (encoder*.onnx, decoder*.onnx, joiner*.onnx, tokens.txt) or (model*.onnx, tokens.txt)."
            .to_string(),
    )
}

fn path_to_string(p: &Path) -> String {
    p.to_string_lossy().to_string()
}

pub fn create_recognizer(model_dir: &Path) -> Result<OfflineRecognizer, String> {
    let layout = detect_model_layout(model_dir)?;
    let mut model_config = OfflineModelConfig::default();
    model_config.num_threads = 2;
    model_config.provider = Some("cpu".to_string());
    model_config.debug = false;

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
        }
        ModelLayout::NemoCtc { model, tokens } => {
            model_config.nemo_ctc = OfflineNemoEncDecCtcModelConfig {
                model: Some(path_to_string(&model)),
            };
            model_config.model_type = Some("nemo_ctc".to_string());
            model_config.tokens = Some(path_to_string(&tokens));
        }
    }

    let mut config = OfflineRecognizerConfig::default();
    config.model_config = model_config;

    OfflineRecognizer::create(&config)
        .ok_or_else(|| "Failed to initialize sherpa-onnx OfflineRecognizer".to_string())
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

    let total_chunks = (samples.len() + CHUNK_SAMPLES - 1) / CHUNK_SAMPLES;
    let mut all_tokens: Vec<String> = Vec::new();
    let mut all_timestamps: Vec<f32> = Vec::new();

    for (chunk_idx, chunk) in samples.chunks(CHUNK_SAMPLES).enumerate() {
        let offset_sec = (chunk_idx * CHUNK_SAMPLES) as f32 / TARGET_SAMPLE_RATE as f32;

        // Skip near-silent chunks to save CPU and reduce hallucinated text
        let rms = (chunk.iter().map(|s| s * s).sum::<f32>() / chunk.len() as f32).sqrt();
        if rms >= 0.002 {
            let stream = recognizer.create_stream();
            stream.accept_waveform(TARGET_SAMPLE_RATE as i32, chunk);
            recognizer.decode(&stream);

            if let Some(result) = stream.get_result() {
                let mut chunk_tokens = result.tokens;
                let mut chunk_ts = result.timestamps.unwrap_or_default();

                if chunk_ts.len() < chunk_tokens.len() {
                    let step = (chunk.len() as f32 / TARGET_SAMPLE_RATE as f32)
                        / chunk_tokens.len().max(1) as f32;
                    chunk_ts = (0..chunk_tokens.len()).map(|i| i as f32 * step).collect();
                }

                for ts in &mut chunk_ts {
                    *ts += offset_sec;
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
