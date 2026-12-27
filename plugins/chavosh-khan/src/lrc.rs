#[derive(Debug, Clone, PartialEq)]
pub struct TimedWord {
    pub text: String,
    pub start: f32,
}

/// Format seconds into standard LRC timestamp `[MM:SS.xx]`.
pub fn format_lrc_timestamp(seconds: f32) -> String {
    let clamped = seconds.max(0.0);
    let total_centiseconds = (clamped * 100.0).round() as u64;
    let minutes = total_centiseconds / 6000;
    let secs = (total_centiseconds % 6000) / 100;
    let centis = total_centiseconds % 100;
    format!("[{minutes:02}:{secs:02}.{centis:02}]")
}

/// Normalize Persian/Arabic characters and collapse redundant spaces.
pub fn normalize_persian_spacing(text: &str) -> String {
    let normalized = text
        .replace('\u{200B}', "")
        .replace('\u{FEFF}', "")
        .replace('ي', "ی")
        .replace('ك', "ک");

    let mut out = String::with_capacity(normalized.len());
    let mut prev_space = false;
    for ch in normalized.trim().chars() {
        if ch.is_whitespace() {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    out
}

/// Merge SentencePiece/BPE subword tokens (handling `▁` and leading spaces)
/// into timed words.
pub fn tokens_to_words(tokens: &[String], timestamps: &[f32]) -> Vec<TimedWord> {
    let mut words: Vec<TimedWord> = Vec::new();
    let mut current_word = String::new();
    let mut current_start: Option<f32> = None;

    for (idx, raw_token) in tokens.iter().enumerate() {
        let ts = timestamps.get(idx).copied().unwrap_or(0.0);
        if raw_token.is_empty() {
            continue;
        }

        // Ignore common special tokens
        let trimmed_special = raw_token.trim();
        if trimmed_special.starts_with('<') && trimmed_special.ends_with('>') {
            continue;
        }

        let starts_new_word = raw_token.starts_with('▁') || raw_token.starts_with(' ');
        let piece = raw_token.replace('▁', "");
        let piece_trimmed = piece.trim();

        if starts_new_word {
            if !current_word.is_empty() {
                let norm = normalize_persian_spacing(&current_word);
                if !norm.is_empty() {
                    words.push(TimedWord {
                        text: norm,
                        start: current_start.unwrap_or(ts),
                    });
                }
                current_word.clear();
                current_start = None;
            }
            if !piece_trimmed.is_empty() {
                current_word.push_str(piece_trimmed);
                current_start = Some(ts);
            }
        } else if !piece_trimmed.is_empty() {
            if current_start.is_none() {
                current_start = Some(ts);
            }
            current_word.push_str(piece_trimmed);
        }
    }

    if !current_word.is_empty() {
        let norm = normalize_persian_spacing(&current_word);
        if !norm.is_empty() {
            words.push(TimedWord {
                text: norm,
                start: current_start.unwrap_or(0.0),
            });
        }
    }

    words
}

/// Group timed words into standard line-by-line `.lrc` text using
/// `--pause-threshold` and `--max-words-per-line`.
pub fn format_words_to_lrc(
    words: &[TimedWord],
    max_words_per_line: usize,
    pause_threshold: f32,
) -> String {
    if words.is_empty() {
        return String::new();
    }

    let max_words = max_words_per_line.max(1);
    let mut lines: Vec<String> = Vec::new();
    let mut line_words: Vec<&str> = Vec::new();
    let mut line_start = words[0].start;
    let mut prev_start = words[0].start;

    for word in words {
        let gap = word.start - prev_start;
        let should_break = !line_words.is_empty()
            && (line_words.len() >= max_words || gap > pause_threshold);

        if should_break {
            let text = normalize_persian_spacing(&line_words.join(" "));
            if !text.is_empty() {
                lines.push(format!("{} {}", format_lrc_timestamp(line_start), text));
            }
            line_words.clear();
            line_start = word.start;
        }

        line_words.push(&word.text);
        prev_start = word.start;
    }

    if !line_words.is_empty() {
        let text = normalize_persian_spacing(&line_words.join(" "));
        if !text.is_empty() {
            lines.push(format!("{} {}", format_lrc_timestamp(line_start), text));
        }
    }

    lines.join("\n")
}

pub fn tokens_to_lrc(
    tokens: &[String],
    timestamps: &[f32],
    max_words_per_line: usize,
    pause_threshold: f32,
) -> String {
    let words = tokens_to_words(tokens, timestamps);
    format_words_to_lrc(&words, max_words_per_line, pause_threshold)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_lrc_timestamp() {
        assert_eq!(format_lrc_timestamp(0.0), "[00:00.00]");
        assert_eq!(format_lrc_timestamp(12.4), "[00:12.40]");
        assert_eq!(format_lrc_timestamp(75.05), "[01:15.05]");
        assert_eq!(format_lrc_timestamp(-3.0), "[00:00.00]");
    }

    #[test]
    fn test_persian_subword_merging() {
        let tokens = vec![
            "▁سل".to_string(),
            "ام".to_string(),
            "▁دو".to_string(),
            "ست".to_string(),
            "▁عزیز".to_string(),
        ];
        let timestamps = vec![1.2, 1.4, 1.6, 1.8, 2.1];
        let words = tokens_to_words(&tokens, &timestamps);
        assert_eq!(words.len(), 3);
        assert_eq!(words[0].text, "سلام");
        assert!((words[0].start - 1.2).abs() < 1e-4);
        assert_eq!(words[1].text, "دوست");
        assert_eq!(words[2].text, "عزیز");
    }

    #[test]
    fn test_lrc_grouping_pause_and_max_words() {
        let words = vec![
            TimedWord { text: "سلام".into(), start: 1.0 },
            TimedWord { text: "به".into(), start: 1.2 },
            TimedWord { text: "همه".into(), start: 1.5 },
            TimedWord { text: "شب".into(), start: 3.0 }, // pause > 0.6s
            TimedWord { text: "بخیر".into(), start: 3.3 },
            TimedWord { text: "ایران".into(), start: 3.6 },
        ];
        let lrc = format_words_to_lrc(&words, 8, 0.6);
        let expected = "[00:01.00] سلام به همه\n[00:03.00] شب بخیر ایران";
        assert_eq!(lrc, expected);

        let wrapped = format_words_to_lrc(&words, 2, 5.0);
        let expected_wrapped =
            "[00:01.00] سلام به\n[00:01.50] همه شب\n[00:03.30] بخیر ایران";
        assert_eq!(wrapped, expected_wrapped);
    }
}
