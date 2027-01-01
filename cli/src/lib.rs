//! Shared logic for `tinyasr-cli` (file/video transcription) and
//! `tinyasr-dictate` (push-to-talk mic dictation).
//!
//! Both binaries reuse model loading, ffmpeg PCM conversion, and the
//! tinyasr `Transcription` API.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use tempfile::Builder;

use tinyasr::{Models, Transcription, Word};

const SAMPLE_RATE: u32 = 16_000;

/// The recognizer model shipped gzipped in the repo (carries English `en`).
const RECOGNIZER_GZ: &str = "en-ru-uk.tzf.gz";
/// Silero VAD model (always required).
const VAD_GZ: &str = "silero_vad.onnx.gz";
/// Optional tinypar paragraph / line-break model.
const PARA_GZ: &str = "tinypar.tpar.gz";

/// Load the models needed for English recognition from `model_dir`.
///
/// `.gz` model files are decompressed into a randomly-named, atomically-created
/// temporary directory (avoiding predictable-path symlink races) and cleaned up
/// when the returned `TempDir` drops.
pub fn load_models(model_dir: &Path, threads: usize) -> Result<(Models, tempfile::TempDir), String> {
    let temp_dir = Builder::new().prefix("tinyasr-").tempdir().map_err(|e| format!("create temp dir: {e}"))?;

    let recognizer_gz = model_dir.join(RECOGNIZER_GZ);
    let vad_gz = model_dir.join(VAD_GZ);
    let para_gz = model_dir.join(PARA_GZ);

    if !recognizer_gz.exists() {
        return Err(format!("recognizer model not found: {:?}", recognizer_gz));
    }
    if !vad_gz.exists() {
        return Err(format!("VAD model not found: {:?}", vad_gz));
    }

    let recognizer = decompress_gz(&recognizer_gz, temp_dir.path(), "model.tzf")?;
    let vad = decompress_gz(&vad_gz, temp_dir.path(), "silero_vad.onnx")?;
    let para = if para_gz.exists() {
        Some(decompress_gz(&para_gz, temp_dir.path(), "tinypar.tpar")?)
    } else {
        None
    };

    let mut models = Models::load_file(&recognizer, &vad).map_err(|e| format!("load models: {e}"))?;
    if let Some(p) = &para {
        models
            .set_para_file(Some(Path::new(p)))
            .map_err(|e| format!("load paragraph model: {e}"))?;
    }
    models.set_threads(threads);

    Ok((models, temp_dir))
}

/// Decompress a gzipped model file into `temp_dir` with the given output name.
fn decompress_gz(gz_path: &Path, temp_dir: &Path, out_name: &str) -> Result<PathBuf, String> {
    let out_path = temp_dir.join(out_name);
    let out_file = File::create(&out_path).map_err(|e| format!("create {out_name}: {e}"))?;
    let status = Command::new("gzip")
        .arg("-dc")
        .arg(gz_path)
        .stdout(Stdio::from(out_file))
        .status()
        .map_err(|e| format!("run gzip: {e}"))?;
    if !status.success() {
        return Err(format!("gzip decompress failed for {:?}", gz_path));
    }
    Ok(out_path)
}

/// Decode `input` (any ffmpeg-supported audio/video) to mono float 16 kHz
/// little-endian PCM and return it as `Vec<f32>`.
pub fn convert_audio(input: &Path) -> Result<Vec<f32>, String> {
    let mut child = Command::new("ffmpeg")
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-i")
        .arg(input)
        .arg("-ar")
        .arg(SAMPLE_RATE.to_string())
        .arg("-ac")
        .arg("1")
        .arg("-f")
        .arg("f32le")
        .arg("-")
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|e| format!("spawn ffmpeg: {e}"))?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "ffmpeg produced no stdout".to_string())?;
    let mut bytes = Vec::new();
    std::io::BufReader::new(stdout)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("read ffmpeg output: {e}"))?;

    let status = child.wait().map_err(|e| format!("wait ffmpeg: {e}"))?;
    if !status.success() {
        return Err(format!(
            "ffmpeg failed to decode {:?} (exit {:?})",
            input,
            status.code()
        ));
    }

    if bytes.len() % 4 != 0 {
        return Err(format!(
            "ffmpeg output size {} is not a multiple of 4 bytes",
            bytes.len()
        ));
    }
    let mut samples = Vec::with_capacity(bytes.len() / 4);
    for chunk in bytes.chunks_exact(4) {
        samples.push(f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
    }
    Ok(samples)
}

/// Transcribe `samples` (16 kHz mono f32) and return all words with timestamps.
pub fn transcribe(models: &Models, samples: &[f32], lang: &str, beam: usize) -> Result<Vec<Word>, String> {
    let mut tr = Transcription::new(models, lang, beam).map_err(|e| format!("new transcription: {e}"))?;

    const CHUNK: usize = 4096;
    for c in samples.chunks(CHUNK) {
        tr.push(c);
    }
    tr.finish();

    let mut all_words: Vec<Word> = Vec::new();
    loop {
        match tr.next() {
            Some(words) => all_words.extend(words),
            None => break,
        }
    }
    Ok(all_words)
}

/// Join words into a single line of text (no space before a `join` word).
pub fn build_text(words: &[Word]) -> String {
    let mut s = String::new();
    for (i, w) in words.iter().enumerate() {
        if i > 0 && !w.join {
            s.push(' ');
        }
        s.push_str(&w.text);
    }
    s
}

/// Print one decoded piece (a Vec<Word>) with its time range.
pub fn print_piece(words: &[Word]) {
    if words.is_empty() {
        return;
    }
    let start = words.first().map(|w| w.start).unwrap_or(0.0);
    let end = words.last().map(|w| w.end).unwrap_or(0.0);
    let text = build_text(words);
    println!("[{:>7.2} - {:>7.2}] {}", start, end, text);
}

/// Group words into SRT subtitle entries: (start_s, end_s, text).
pub fn srt_entries(words: &[Word]) -> Vec<(f32, f32, String)> {
    let mut entries: Vec<(f32, f32, String)> = Vec::new();
    let mut cur: Vec<Word> = Vec::new();
    let mut cur_start = 0.0;

    for w in words {
        let add_len = if cur.is_empty() {
            w.text.len()
        } else {
            w.text.len() + 1
        };
        let cur_len: usize = cur.iter().map(|w| w.text.len()).sum::<usize>() + cur.len().saturating_sub(1);
        let too_long = !cur.is_empty() && cur_len + add_len > 32;
        let too_long_dur = !cur.is_empty() && w.start - cur_start > 2.0;

        if too_long || too_long_dur {
            flush_entry(&mut cur, cur_start, &mut entries);
            cur_start = w.start;
        }
        if cur.is_empty() {
            cur_start = w.start;
        }
        let ends_sentence = w.text.ends_with(['.', '?', '!']);
        cur.push(w.clone());
        if ends_sentence {
            flush_entry(&mut cur, cur_start, &mut entries);
        }
    }
    flush_entry(&mut cur, cur_start, &mut entries);
    entries
}

fn flush_entry(cur: &mut Vec<Word>, cur_start: f32, entries: &mut Vec<(f32, f32, String)>) {
    if cur.is_empty() {
        return;
    }
    let end = cur.last().map(|w| w.end).unwrap_or(0.0);
    entries.push((cur_start, end, build_text(cur)));
    cur.clear();
}

/// Write SRT subtitles to `path` from `words`.
pub fn write_srt(path: &Path, words: &[Word]) -> Result<(), String> {
    let entries = srt_entries(words);
    let mut out = String::new();
    for (i, (start, end, text)) in entries.iter().enumerate() {
        out.push_str(&format!("{}\n", i + 1));
        out.push_str(&format!("{} --> {}\n", srt_timestamp(*start), srt_timestamp(*end)));
        out.push_str(&format!("{text}\n\n"));
    }
    fs::write(path, out).map_err(|e| format!("write {path:?}: {e}"))?;
    Ok(())
}

/// SRT timestamp: HH:MM:SS,mmm from seconds.
pub fn srt_timestamp(secs: f32) -> String {
    let mut total_ms = (secs * 1000.0).round() as i64;
    if total_ms < 0 {
        total_ms = 0;
    }
    let h = total_ms / 3_600_000;
    let m = (total_ms % 3_600_000) / 60_000;
    let s = (total_ms % 60_000) / 1000;
    let ms = total_ms % 1000;
    format!("{h:02}:{m:02}:{s:02},{ms:03}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, start: f32, end: f32, join: bool) -> Word {
        Word {
            text: text.to_string(),
            start,
            end,
            join,
        }
    }

    #[test]
    fn build_text_respects_join_flag() {
        let words = vec![
            word("Hello", 0.0, 0.3, false),
            word(",", 0.3, 0.35, true),
            word("world", 0.4, 0.8, false),
            word("!", 0.8, 0.85, true),
        ];
        assert_eq!(build_text(&words), "Hello, world!");
        assert_eq!(build_text(&[]), "");
    }

    #[test]
    fn srt_entries_keeps_sentence_ending_word_in_current_cue() {
        let words = vec![
            word("One", 0.0, 0.3, false),
            word("two.", 0.3, 0.6, false),
            word("Three", 0.7, 1.0, false),
            word("four!", 1.0, 1.4, false),
        ];
        let entries = srt_entries(&words);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0], (0.0, 0.6, "One two.".to_string()));
        assert_eq!(entries[1], (0.7, 1.4, "Three four!".to_string()));
    }

    #[test]
    fn srt_timestamp_formats_and_clamps_negative_values() {
        assert_eq!(srt_timestamp(-1.5), "00:00:00,000");
        assert_eq!(srt_timestamp(0.0), "00:00:00,000");
        assert_eq!(srt_timestamp(3723.456), "01:02:03,456");
    }
}
