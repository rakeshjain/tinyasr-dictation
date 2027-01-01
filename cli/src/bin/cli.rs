//! `tinyasr-cli`: transcribe any audio or video file with the tinyasr library.
//!
//! Usage:
//!     tinyasr-cli <input> [--lang CODE] [--srt PATH] [--model-dir DIR] [--beam N] [--threads N]
//!
//! Audio is converted with ffmpeg to mono float 16 kHz PCM (the format the library expects),
//! then transcribed with the `Transcription` (full-context, word-timestamp) API.

use std::env;
use std::path::PathBuf;
use std::process;

use tinyasr::DEFAULT_BEAM;
use tinyasr_cli::{build_text, convert_audio, load_models, transcribe, write_srt};

struct Args {
    input: PathBuf,
    lang: String,
    srt: Option<PathBuf>,
    model_dir: PathBuf,
    beam: usize,
    threads: usize,
}

fn main() {
    if let Err(e) = try_main() {
        eprintln!("error: {e}");
        process::exit(1);
    }
}

fn try_main() -> Result<(), String> {
    let args = parse_args()?;

    let (models, _temp_dir) = load_models(&args.model_dir, args.threads)?;

    // Convert the input (audio or video) to 16 kHz mono f32le PCM via ffmpeg.
    let samples = convert_audio(&args.input)?;

    // Transcribe, collecting every word with its timestamps.
    let all_words = transcribe(&models, &samples, &args.lang, args.beam)?;

    // Print the transcript.
    let text = build_text(&all_words);
    println!("{text}");

    // Optionally write SRT subtitles from the word timestamps.
    if let Some(path) = &args.srt {
        write_srt(path, &all_words).map_err(|e| format!("write SRT: {e}"))?;
        let entries = tinyasr_cli::srt_entries(&all_words);
        eprintln!("wrote {} subtitle entries to {:?}", entries.len(), path);
    }

    Ok(())
}

fn parse_args() -> Result<Args, String> {
    parse_args_from(env::args().skip(1))
}

fn parse_args_from(mut args: impl Iterator<Item = String>) -> Result<Args, String> {

    let mut input = None;
    let mut lang = "en".to_string();
    let mut srt = None;
    let mut model_dir = PathBuf::from("models");
    let mut beam = DEFAULT_BEAM;
    let mut threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--lang" => lang = next_val(&mut args, "--lang")?,
            "--srt" => srt = Some(PathBuf::from(next_val(&mut args, "--srt")?)),
            "--model-dir" => model_dir = PathBuf::from(next_val(&mut args, "--model-dir")?),
            "--beam" => beam = next_val(&mut args, "--beam")?
                .parse::<usize>()
                .map_err(|_| format!("invalid --beam: expected a positive integer"))?,
            "--threads" => threads = next_val(&mut args, "--threads")?
                .parse::<usize>()
                .map_err(|_| format!("invalid --threads: expected a positive integer"))?,
            "--help" | "-h" => {
                print_help();
                process::exit(0);
            }
            v if !v.starts_with('-') => {
                if input.is_some() {
                    return Err("only one input file is allowed".to_string());
                }
                input = Some(PathBuf::from(v));
            }
            v => return Err(format!("unknown argument: {v}")),
        }
    }

    let input = input.ok_or_else(|| "missing input file. Try: tinyasr-cli <input>".to_string())?;

    let model_dir = if model_dir == PathBuf::from("models") {
        default_model_dir()
    } else {
        model_dir
    };

    Ok(Args {
        input,
        lang,
        srt,
        model_dir,
        beam,
        threads,
    })
}

fn default_model_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let candidate = dir.join("../../../models");
            if candidate.join("en-ru-uk.tzf.gz").exists() {
                return candidate;
            }
        }
    }
    PathBuf::from("models")
}

fn next_val(iter: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, String> {
    iter.next().ok_or_else(|| format!("{flag} expects a value"))
}

fn print_help() {
    println!(
        "Usage: tinyasr-cli <input> [--lang CODE] [--srt PATH] [--model-dir DIR] [--beam N] [--threads N]\n\
         \n\
         Transcribe an audio or video file with tinyasr (English model by default).\n\
         \n\
         Arguments:\n\
           <input>        Audio or video file to transcribe (any ffmpeg-supported format).\n\
         \n\
         Options:\n\
           --lang CODE    Language code (default: en).\n\
           --srt PATH     Write SRT subtitles to PATH using the word timestamps.\n\
           --model-dir DIR Directory holding the .gz model files (default: models).\n\
           --beam N       Beam width for decoding (default: 4; 1 = greedy, fastest).\n\
           --threads N    CPU threads to use (default: number of available cores).\n\
           --help         Show this help.\n"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to_args(items: &[&str]) -> impl Iterator<Item = String> {
        items.iter().map(|item| (*item).to_string()).collect::<Vec<_>>().into_iter()
    }

    #[test]
    fn parse_args_parses_input_and_options() {
        let parsed = parse_args_from(to_args(&[
            "sample.mp4",
            "--lang",
            "en",
            "--srt",
            "out.srt",
            "--beam",
            "1",
            "--threads",
            "2",
        ]))
        .expect("valid args");

        assert_eq!(parsed.input, PathBuf::from("sample.mp4"));
        assert_eq!(parsed.lang, "en");
        assert_eq!(parsed.srt, Some(PathBuf::from("out.srt")));
        assert_eq!(parsed.beam, 1);
        assert_eq!(parsed.threads, 2);
    }

    #[test]
    fn parse_args_rejects_missing_or_duplicate_input() {
        assert!(parse_args_from(to_args(&[])).is_err());
        assert!(parse_args_from(to_args(&["a.wav", "b.wav"])).is_err());
        assert!(parse_args_from(to_args(&["a.wav", "--unknown"])).is_err());
        assert!(parse_args_from(to_args(&["a.wav", "--beam", "zero"])).is_err());
    }
}
