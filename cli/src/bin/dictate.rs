//! `tinyasr-dictate`: push-to-talk dictation via the clipboard.
//!
//! One binary that toggles across invocations using a state dir
//! (`$XDG_STATE_HOME/tinyasr-dictate`):
//!
//!   - first run: start recording the PipeWire default mic (`pw-record` → raw
//!     f32le mono 16 kHz), verify it stays alive, and notify
//!   - second run: stop recording, transcribe with tinyasr, copy non-empty text
//!     to the clipboard (`wl-copy`), notify (`notify-send`), and print to stdout
//!
//! Bind this to a GNOME custom keyboard shortcut for push-to-talk dictation.
//! Direct synthetic text injection is blocked on Wayland/Mutter (no virtual
//! keyboard protocol), so the transcript is delivered to the clipboard instead.

use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{self, Command, Stdio};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tinyasr::DEFAULT_BEAM;
use tinyasr_cli::{build_text, load_models, transcribe};

const SAMPLE_RATE: u32 = 16_000;
const RECORDER_BIN: &str = "pw-record";
const PID_WAIT_ATTEMPTS: usize = 30;
const HEALTH_CHECK_ATTEMPTS: usize = 6;
const STOP_WAIT_ATTEMPTS: usize = 50;
const POLL_INTERVAL: Duration = Duration::from_millis(50);
const STOP_POLL_INTERVAL: Duration = Duration::from_millis(100);
const DEBOUNCE_WINDOW: Duration = Duration::from_millis(600);

#[derive(Debug, PartialEq, Eq)]
enum DictateAction {
    StartRecording,
    StopAndTranscribe(Option<u32>),
}

fn main() {
    match env::args().nth(1).as_deref() {
        Some("--help" | "-h") => {
            print_help();
            return;
        }
        Some("--version" | "-V") => {
            println!("tinyasr-dictate {}", env!("CARGO_PKG_VERSION"));
            return;
        }
        Some(other) => {
            eprintln!("error: unknown argument: {other}\nTry: tinyasr-dictate --help");
            process::exit(1);
        }
        None => {}
    }

    if let Err(error_message) = try_main() {
        notify_best_effort("Dictation error", &error_message);
        eprintln!("error: {error_message}");
        process::exit(1);
    }
}

fn print_help() {
    println!(
        "Usage: tinyasr-dictate [--help | --version]\n\
         \n\
         Toggle offline push-to-talk dictation on Linux (Wayland/PipeWire):\n\
           - First call:  start recording from the default PipeWire microphone\n\
           - Second call: stop recording, transcribe locally, copy to clipboard\n\
         \n\
         Options:\n\
           -h, --help     Show this help\n\
           -V, --version  Show version\n"
    );
}

fn try_main() -> Result<(), String> {
    let state_dir = state_dir()?;
    fs::create_dir_all(&state_dir).map_err(|error| format!("create state dir: {error}"))?;

    let lock_path = state_dir.join("lock");
    let Some(_lock_file) = acquire_lock(&lock_path)? else {
        return Ok(());
    };

    let debounce_path = state_dir.join("last-toggle");
    if is_within_debounce(&debounce_path, now_millis(), DEBOUNCE_WINDOW) {
        return Ok(());
    }

    let pid_path = state_dir.join("pid");
    let audio_path = state_dir.join("audio.raw");
    let log_path = state_dir.join("recorder.log");

    let active_pid = find_active_recorder(&pid_path, &audio_path);
    let audio_size = fs::metadata(&audio_path).ok().map(|meta| meta.len());

    match decide_action(active_pid, audio_size) {
        DictateAction::StopAndTranscribe(pid) => {
            record_toggle_timestamp(&debounce_path, now_millis());
            stop_and_transcribe(pid, &pid_path, &audio_path)?;
        }
        DictateAction::StartRecording => {
            if pid_path.exists() {
                eprintln!("clearing stale dictate state (no active recording)");
            }
            start_recording(&pid_path, &audio_path, &log_path)?;
            record_toggle_timestamp(&debounce_path, now_millis());
        }
    }

    Ok(())
}

fn acquire_lock(lock_path: &Path) -> Result<Option<File>, String> {
    let file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(lock_path)
        .map_err(|error| format!("open lock file: {error}"))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(error)) => Err(format!("lock state dir: {error}")),
    }
}

fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0)
}

fn is_within_debounce(debounce_path: &Path, now_ms: u128, window: Duration) -> bool {
    let Ok(text) = fs::read_to_string(debounce_path) else {
        return false;
    };
    let Ok(last_ms) = text.trim().parse::<u128>() else {
        return false;
    };
    now_ms >= last_ms && now_ms.saturating_sub(last_ms) < window.as_millis()
}

fn record_toggle_timestamp(debounce_path: &Path, now_ms: u128) {
    let _ = fs::write(debounce_path, format!("{now_ms}\n"));
}

fn filter_recorder_stderr(raw_log: &str, audio_path: &Path) -> String {
    let audio_line = audio_path.to_string_lossy();
    raw_log
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && *line != audio_line)
        .collect::<Vec<_>>()
        .join("; ")
}

fn decide_action(active_pid: Option<u32>, audio_size: Option<u64>) -> DictateAction {
    if let Some(pid) = active_pid {
        return DictateAction::StopAndTranscribe(Some(pid));
    }
    if matches!(audio_size, Some(size) if size > 0) {
        return DictateAction::StopAndTranscribe(None);
    }
    DictateAction::StartRecording
}

fn parse_pid_text(text: &str) -> Option<u32> {
    let pid: u32 = text.trim().parse().ok()?;
    if pid > 0 { Some(pid) } else { None }
}

fn cmdline_matches_recorder(arguments: &[&str], audio_path: &Path) -> bool {
    let Some(program) = arguments.first() else {
        return false;
    };
    let Some(file_name) = Path::new(program).file_name() else {
        return false;
    };
    if file_name != RECORDER_BIN {
        return false;
    }
    let expected_audio = audio_path.to_string_lossy();
    arguments.iter().skip(1).any(|arg| *arg == expected_audio)
}

fn is_stat_zombie(stat_content: &str) -> bool {
    let Some(close_paren) = stat_content.rfind(')') else {
        return false;
    };
    stat_content[close_paren + 1..]
        .trim_start()
        .starts_with('Z')
}

fn is_recorder_process(pid: u32, audio_path: &Path) -> bool {
    let stat_path = format!("/proc/{pid}/stat");
    let Ok(stat_content) = fs::read_to_string(stat_path) else {
        return false;
    };
    if is_stat_zombie(&stat_content) {
        return false;
    }

    let cmdline_path = format!("/proc/{pid}/cmdline");
    let Ok(raw_cmdline) = fs::read(cmdline_path) else {
        return false;
    };
    let arguments: Vec<String> = raw_cmdline
        .split(|byte| *byte == 0)
        .filter(|part| !part.is_empty())
        .map(|part| String::from_utf8_lossy(part).into_owned())
        .collect();
    let argument_refs: Vec<&str> = arguments.iter().map(String::as_str).collect();
    cmdline_matches_recorder(&argument_refs, audio_path)
}

fn find_active_recorder(pid_path: &Path, audio_path: &Path) -> Option<u32> {
    let pid_text = fs::read_to_string(pid_path).ok()?;
    let pid = parse_pid_text(&pid_text)?;
    is_recorder_process(pid, audio_path).then_some(pid)
}

fn start_recording(pid_path: &Path, audio_path: &Path, log_path: &Path) -> Result<(), String> {
    let _ = fs::remove_file(pid_path);
    let _ = fs::remove_file(audio_path);
    let _ = fs::remove_file(log_path);

    let launcher_script = format!(
        "{RECORDER_BIN} --rate \"$1\" --channels 1 --format f32 \"$2\" \
         </dev/null >/dev/null 2>\"$3\" & \
         recorder_pid=$!; printf '%s\\n' \"$recorder_pid\" > \"$4.tmp\" && \
         mv \"$4.tmp\" \"$4\"; wait \"$recorder_pid\""
    );

    Command::new("setsid")
        .arg("-f")
        .arg("sh")
        .arg("-c")
        .arg(launcher_script)
        .arg("tinyasr-dictate-recorder")
        .arg(SAMPLE_RATE.to_string())
        .arg(audio_path)
        .arg(log_path)
        .arg(pid_path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|error| format!("spawn {RECORDER_BIN}: {error}"))?;

    let recorder_pid = wait_for_pid_file(pid_path)?;
    verify_recorder_stays_alive(recorder_pid, pid_path, audio_path, log_path)?;

    notify_best_effort("Dictation", "Recording… speak now, then press the shortcut again.");
    println!("recording (pid {recorder_pid})");
    Ok(())
}

fn wait_for_pid_file(pid_path: &Path) -> Result<u32, String> {
    for _ in 0..PID_WAIT_ATTEMPTS {
        if let Ok(text) = fs::read_to_string(pid_path) {
            if let Some(pid) = parse_pid_text(&text) {
                return Ok(pid);
            }
        }
        thread::sleep(POLL_INTERVAL);
    }
    Err(format!("{RECORDER_BIN} pid file never appeared (recording failed to start)"))
}

fn verify_recorder_stays_alive(
    recorder_pid: u32,
    pid_path: &Path,
    audio_path: &Path,
    log_path: &Path,
) -> Result<(), String> {
    for _ in 0..HEALTH_CHECK_ATTEMPTS {
        thread::sleep(POLL_INTERVAL);
        if !is_recorder_process(recorder_pid, audio_path) {
            let log_output = fs::read_to_string(log_path).unwrap_or_default();
            let detail = filter_recorder_stderr(&log_output, audio_path);
            let _ = fs::remove_file(pid_path);
            let _ = fs::remove_file(audio_path);
            if detail.is_empty() {
                return Err(format!("{RECORDER_BIN} exited immediately after start"));
            }
            return Err(format!("{RECORDER_BIN} failed to start: {detail}"));
        }
    }
    Ok(())
}

fn stop_recorder(pid: u32, audio_path: &Path) {
    if !is_recorder_process(pid, audio_path) {
        return;
    }
    let _ = Command::new("kill")
        .arg("-TERM")
        .arg(pid.to_string())
        .status();

    for _ in 0..STOP_WAIT_ATTEMPTS {
        if !is_recorder_process(pid, audio_path) {
            return;
        }
        thread::sleep(STOP_POLL_INTERVAL);
    }

    let _ = Command::new("kill")
        .arg("-KILL")
        .arg(pid.to_string())
        .status();
    for _ in 0..10 {
        if !is_recorder_process(pid, audio_path) {
            return;
        }
        thread::sleep(POLL_INTERVAL);
    }
}

fn decode_f32le_samples(bytes: &[u8]) -> (Vec<f32>, bool) {
    let had_trailing_bytes = !bytes.len().is_multiple_of(4);
    let samples = bytes
        .chunks_exact(4)
        .map(|chunk| f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
        .collect();
    (samples, had_trailing_bytes)
}

fn audio_stats(samples: &[f32]) -> (f32, f32, f32) {
    if samples.is_empty() {
        return (0.0, 0.0, 0.0);
    }
    let mut sum_sq = 0.0_f64;
    let mut peak = 0.0_f32;
    for &sample in samples {
        let value = f64::from(sample);
        sum_sq += value * value;
        peak = peak.max(sample.abs());
    }
    let duration_secs = samples.len() as f32 / SAMPLE_RATE as f32;
    let rms = (sum_sq / samples.len() as f64).sqrt() as f32;
    (duration_secs, rms, peak)
}

fn stop_and_transcribe(
    active_pid: Option<u32>,
    pid_path: &Path,
    audio_path: &Path,
) -> Result<(), String> {
    if let Some(pid) = active_pid {
        stop_recorder(pid, audio_path);
    }

    let bytes = fs::read(audio_path).unwrap_or_default();

    // Clean up state before transcribing so a crash leaves us re-armable.
    let _ = fs::remove_file(pid_path);
    let _ = fs::remove_file(audio_path);

    let (samples, had_trailing_bytes) = decode_f32le_samples(&bytes);
    if had_trailing_bytes {
        eprintln!("warning: ignored {} trailing byte(s) in captured audio", bytes.len() % 4);
    }
    if samples.is_empty() {
        notify_best_effort("Dictation", "No audio captured.");
        println!("(no audio captured)");
        return Ok(());
    }

    let (duration_secs, rms, peak) = audio_stats(&samples);
    eprintln!(
        "captured {duration_secs:.2}s ({} samples, rms={rms:.5}, peak={peak:.5})",
        samples.len()
    );

    notify_best_effort("Dictation", "Transcribing…");

    let start_time = std::time::Instant::now();
    let model_dir = default_model_dir();
    let threads = thread::available_parallelism().map(|count| count.get()).unwrap_or(1);
    let (models, _temp_dir) = load_models(&model_dir, threads)?;

    let all_words = transcribe(&models, &samples, "en", DEFAULT_BEAM)?;
    eprintln!(
        "transcribed {} words in {:.2}s",
        all_words.len(),
        start_time.elapsed().as_secs_f32()
    );
    let text = build_text(&all_words);

    if text.is_empty() {
        notify_best_effort("Dictation", "Nothing recognized.");
        return Ok(());
    }

    copy_to_clipboard(&text)?;
    notify_best_effort("Dictation", &text);
    println!("{text}");
    Ok(())
}

/// State directory: `$XDG_STATE_HOME/tinyasr-dictate` (or `~/.local/state/...`).
fn state_dir() -> Result<PathBuf, String> {
    let home = env::var_os("HOME").ok_or_else(|| "HOME not set".to_string())?;
    let base = env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(home).join(".local").join("state"));
    Ok(base.join("tinyasr-dictate"))
}

/// Resolve `models/` relative to the executable first so a GNOME shortcut
/// works regardless of CWD, falling back to `models/` in the CWD.
fn default_model_dir() -> PathBuf {
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            let candidate = dir.join("../../../models");
            if candidate.join("en-ru-uk.tzf.gz").exists() {
                return candidate;
            }
        }
    }
    PathBuf::from("models")
}

/// Copy `text` to the clipboard via `wl-copy`.
fn copy_to_clipboard(text: &str) -> Result<(), String> {
    let mut child = Command::new("wl-copy")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|error| format!("spawn wl-copy: {error}"))?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| "wl-copy had no stdin".to_string())?;
    stdin
        .write_all(text.as_bytes())
        .map_err(|error| format!("write to wl-copy: {error}"))?;
    drop(stdin);
    let status = child
        .wait()
        .map_err(|error| format!("wait wl-copy: {error}"))?;
    if !status.success() {
        return Err(format!("wl-copy failed (exit {:?})", status.code()));
    }
    Ok(())
}

/// Send a desktop notification via `notify-send` without failing dictation.
fn notify_best_effort(summary: &str, body: &str) {
    let result = Command::new("notify-send")
        .arg("-a")
        .arg("tinyasr-dictate")
        .arg(summary)
        .arg(body)
        .status();
    match result {
        Ok(status) if !status.success() => {
            eprintln!("notify-send exited {:?}", status.code());
        }
        Err(error) => {
            eprintln!("spawn notify-send: {error}");
        }
        Ok(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decide_action_prioritizes_active_recorder() {
        assert_eq!(
            decide_action(Some(42), None),
            DictateAction::StopAndTranscribe(Some(42))
        );
        assert_eq!(
            decide_action(Some(42), Some(0)),
            DictateAction::StopAndTranscribe(Some(42))
        );
        assert_eq!(
            decide_action(Some(42), Some(1024)),
            DictateAction::StopAndTranscribe(Some(42))
        );
    }

    #[test]
    fn decide_action_handles_inactive_recorder() {
        assert_eq!(
            decide_action(None, Some(512)),
            DictateAction::StopAndTranscribe(None)
        );
        assert_eq!(decide_action(None, Some(0)), DictateAction::StartRecording);
        assert_eq!(decide_action(None, None), DictateAction::StartRecording);
    }

    #[test]
    fn parse_pid_text_validates_positive_integers() {
        assert_eq!(parse_pid_text("12345\n"), Some(12345));
        assert_eq!(parse_pid_text("0"), None);
        assert_eq!(parse_pid_text("-5"), None);
        assert_eq!(parse_pid_text(""), None);
        assert_eq!(parse_pid_text("not-a-pid"), None);
    }

    #[test]
    fn cmdline_matches_expected_recorder_and_audio_path() {
        let audio_path = Path::new("/home/user/.local/state/tinyasr-dictate/audio.raw");
        assert!(cmdline_matches_recorder(
            &[
                "pw-record",
                "--rate",
                "16000",
                "/home/user/.local/state/tinyasr-dictate/audio.raw",
            ],
            audio_path,
        ));
        assert!(cmdline_matches_recorder(
            &[
                "/usr/bin/pw-record",
                "/home/user/.local/state/tinyasr-dictate/audio.raw",
            ],
            audio_path,
        ));
        assert!(!cmdline_matches_recorder(
            &["pw-record", "/tmp/other.raw"],
            audio_path,
        ));
        assert!(!cmdline_matches_recorder(
            &["ffmpeg", "/home/user/.local/state/tinyasr-dictate/audio.raw"],
            audio_path,
        ));
        assert!(!cmdline_matches_recorder(&[], audio_path));
    }

    #[test]
    fn is_stat_zombie_handles_comm_with_parens_and_spaces() {
        assert!(is_stat_zombie("123 (pw record (1)) Z 1 2 3"));
        assert!(!is_stat_zombie("123 (pw-record) S 1 2 3"));
        assert!(!is_stat_zombie("123 (pw-record) R 1 2 3"));
        assert!(!is_stat_zombie("malformed"));
    }

    #[test]
    fn decode_f32le_samples_handles_complete_and_trailing_bytes() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&0.5_f32.to_le_bytes());
        bytes.extend_from_slice(&(-0.25_f32).to_le_bytes());
        assert_eq!(decode_f32le_samples(&bytes), (vec![0.5, -0.25], false));

        bytes.push(0xaa);
        assert_eq!(decode_f32le_samples(&bytes), (vec![0.5, -0.25], true));
        assert_eq!(decode_f32le_samples(&[]), (vec![], false));
    }

    #[test]
    fn filter_recorder_stderr_drops_benign_output_path() {
        let audio_path = Path::new("/tmp/tinyasr/audio.raw");
        assert_eq!(
            filter_recorder_stderr("/tmp/tinyasr/audio.raw\n", audio_path),
            ""
        );
        assert_eq!(
            filter_recorder_stderr(
                "/tmp/tinyasr/audio.raw\nerror: can't connect: Host is down\n",
                audio_path
            ),
            "error: can't connect: Host is down"
        );
    }

    #[test]
    fn debounce_skips_rapid_repeat_invocations() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("last-toggle");
        assert!(!is_within_debounce(&path, 1000, Duration::from_millis(600)));

        record_toggle_timestamp(&path, 1000);
        assert!(is_within_debounce(&path, 1200, Duration::from_millis(600)));
        assert!(!is_within_debounce(&path, 1600, Duration::from_millis(600)));
        assert!(!is_within_debounce(&path, 900, Duration::from_millis(600)));
    }

    #[test]
    fn acquire_lock_rejects_second_concurrent_holder() {
        let dir = tempfile::tempdir().expect("temp dir");
        let lock_path = dir.path().join("lock");
        let first = acquire_lock(&lock_path).expect("first lock result");
        assert!(first.is_some());

        let second = acquire_lock(&lock_path).expect("second lock result");
        assert!(second.is_none());

        drop(first);
        let third = acquire_lock(&lock_path).expect("third lock result");
        assert!(third.is_some());
    }

    #[test]
    fn audio_stats_computes_duration_rms_and_peak() {
        assert_eq!(audio_stats(&[]), (0.0, 0.0, 0.0));
        let mut samples = vec![0.0_f32; 16_000];
        samples[0] = 0.5;
        samples[1] = -0.5;
        let (duration, rms, peak) = audio_stats(&samples);
        assert!((duration - 1.0).abs() < 1e-6);
        assert!((peak - 0.5).abs() < 1e-6);
        assert!(rms > 0.0 && rms < 0.01);
    }
}
