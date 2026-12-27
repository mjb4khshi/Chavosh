mod audio;
mod lrc;
mod transcribe;

use clap::Parser;
use serde::Serialize;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process;

#[derive(Parser, Debug)]
#[command(name = "chavosh-khan")]
#[command(about = "Standalone offline AI lyrics generator sidecar for Chavosh")]
struct Cli {
    /// Path to input audio file (MP3, FLAC, WAV, OGG, M4A/AAC)
    #[arg(long)]
    input: PathBuf,

    /// Path to folder containing Shenava ONNX model files and tokens.txt
    #[arg(long = "model-dir")]
    model_dir: PathBuf,

    /// Maximum number of words per LRC line
    #[arg(long = "max-words-per-line", default_value_t = 8)]
    max_words_per_line: usize,

    /// Pause threshold in seconds to split a new LRC line
    #[arg(long = "pause-threshold", default_value_t = 0.6)]
    pause_threshold: f32,
}

#[derive(Serialize)]
#[serde(tag = "type")]
enum OutputMessage<'a> {
    #[serde(rename = "progress")]
    Progress { percent: u8, stage: &'a str },
    #[serde(rename = "done")]
    Done { lrc: &'a str },
    #[serde(rename = "error")]
    Error { message: &'a str },
}

fn emit(msg: OutputMessage<'_>) {
    if let Ok(line) = serde_json::to_string(&msg) {
        let mut stdout = io::stdout().lock();
        let _ = writeln!(stdout, "{line}");
        let _ = stdout.flush();
    }
}

fn fail(message: &str) -> ! {
    emit(OutputMessage::Error { message });
    process::exit(1);
}

fn main() {
    let cli = Cli::parse();

    if !cli.input.is_file() {
        fail(&format!("Input audio file not found: {}", cli.input.display()));
    }

    emit(OutputMessage::Progress {
        percent: 5,
        stage: "decoding",
    });

    let samples = match audio::decode_and_prepare(&cli.input) {
        Ok(s) => s,
        Err(e) => fail(&e),
    };

    emit(OutputMessage::Progress {
        percent: 25,
        stage: "decoding",
    });

    emit(OutputMessage::Progress {
        percent: 30,
        stage: "loading_model",
    });

    let recognizer = match transcribe::create_recognizer(&cli.model_dir) {
        Ok(r) => r,
        Err(e) => fail(&e),
    };

    let (tokens, timestamps) =
        match transcribe::transcribe_chunked(&recognizer, &samples, |percent| {
            emit(OutputMessage::Progress {
                percent,
                stage: "transcribing",
            });
        }) {
            Ok(res) => res,
            Err(e) => fail(&e),
        };

    emit(OutputMessage::Progress {
        percent: 92,
        stage: "formatting",
    });

    let formatted_lrc = lrc::tokens_to_lrc(
        &tokens,
        &timestamps,
        cli.max_words_per_line,
        cli.pause_threshold,
    );

    emit(OutputMessage::Done {
        lrc: &formatted_lrc,
    });
}
