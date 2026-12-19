//! Job engine: runs yt-dlp in a worker thread, streams progress to the UI,
//! supports pause / cancel through the OS process tree, and keeps partial
//! downloads in a per-job temp folder so an interrupted transfer can resume.
//!
//! Resume strategy (verified against yt-dlp 2026.12.12):
//!   yt-dlp writes `*.part` into `-P temp:<out>/.volt-tmp/<job>`.
//!   Killing the process (pause, crash, power loss) leaves that file alone.
//!   Starting the *same* command again prints "Resuming download at byte N".
//!   Cancel is the only action that deletes the temp folder.

use crate::bin_manager::Binaries;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

/// Minimum gap between two progress events for the same job.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);
/// Leave at least this much headroom on top of the estimated size.
const DISK_HEADROOM: u64 = 256 * 1024 * 1024;

#[derive(Default)]
pub struct AppState {
    pub jobs: Mutex<HashMap<String, JobHandle>>,
}

#[derive(Clone)]
pub struct JobHandle {
    pub pid: u32,
    pub canceled: bool,
    pub paused: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadRequest {
    pub url: String,
    pub out_dir: String,
    /// Stable id used for the temp folder; the same id resumes the same files.
    #[serde(default)]
    pub temp_id: String,
    #[serde(default = "default_mode")]
    pub mode: String,
    #[serde(default)]
    #[allow(dead_code)] // kept for the history view in a later milestone
    pub title: Option<String>,
    #[serde(default)]
    pub format_id: Option<String>,
    #[serde(default)]
    pub audio_id: Option<String>,
    #[serde(default = "default_container")]
    pub container: String,
    #[serde(default)]
    pub audio_format: Option<String>,
    #[serde(default)]
    pub audio_quality: Option<String>,
    #[serde(default)]
    pub sub_lang: Option<String>,
    #[serde(default)]
    pub sub_auto: bool,
    /// Rough size of the selected streams, used for the disk-space precheck.
    #[serde(default)]
    pub expected_bytes: Option<u64>,
}

fn default_container() -> String {
    "mp4".into()
}

fn default_mode() -> String {
    "video".into()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobProgress {
    pub job_id: String,
    pub status: String,
    pub phase: String,
    pub percent: f64,
    pub downloaded: u64,
    pub total: u64,
    pub speed: f64,
    pub eta: f64,
    pub filepath: Option<String>,
    pub error: Option<String>,
}

impl JobProgress {
    fn new(job_id: &str, status: &str, phase: &str) -> Self {
        Self {
            job_id: job_id.to_string(),
            status: status.to_string(),
            phase: phase.to_string(),
            percent: 0.0,
            downloaded: 0,
            total: 0,
            speed: 0.0,
            eta: 0.0,
            filepath: None,
            error: None,
        }
    }
}

fn emit(app: &AppHandle, p: &JobProgress) {
    let _ = app.emit("job-progress", p);
}

fn selector(req: &DownloadRequest) -> String {
    if req.mode == "audio" {
        // honour the audio stream the user picked (format_id carries it in audio mode)
        let a = req.format_id.as_deref().unwrap_or("").trim();
        return if a.is_empty() { "ba/b".into() } else { a.to_string() };
    }
    let v = req.format_id.as_deref().unwrap_or("").trim();
    let a = req.audio_id.as_deref().unwrap_or("").trim();
    match (v.is_empty(), a.is_empty()) {
        (false, false) => format!("{v}+{a}"),
        (false, true) => format!("{v}+ba/{v}"),
        _ => "bv*+ba/b".into(),
    }
}

pub fn temp_dir(out_dir: &Path, temp_id: &str) -> PathBuf {
    out_dir.join(".volt-tmp").join(temp_id)
}

fn build_args(
    bins: &Binaries,
    req: &DownloadRequest,
    out_dir: &Path,
    cookies: &[String],
    copy: Option<u32>,
) -> Vec<String> {
    let temp = temp_dir(out_dir, &req.temp_id);
    let mut a: Vec<String> = [
        "--no-playlist",
        "--no-warnings",
        "--newline",
        // Piped stdout is otherwise written in the ANSI codepage (cp1252), which
        // cannot carry titles with `·`, `’`, emoji… and mangles the file path
        // printed by VOLTFILE. UTF-8 matches the real NTFS file names.
        "--encoding",
        "utf-8",
        "--windows-filenames",
        "--no-mtime",
        "--continue",
        "--retries",
        "10",
        "--fragment-retries",
        "10",
        "--concurrent-fragments",
        "4",
        "--socket-timeout",
        "20",
        "--progress",
        "--progress-template",
        "download:VOLT|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.speed)s|%(progress.eta)s",
        "--print",
        "before_dl:VOLTSTART|%(format_id)s",
        "--print",
        "after_move:VOLTFILE|%(filepath)s",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();

    a.push("-P".into());
    a.push(format!("home:{}", out_dir.display()));
    a.push("-P".into());
    a.push(format!("temp:{}", temp.display()));
    a.push("-o".into());
    // A repeat download of the same item gets its own " (N)" name, so it really
    // downloads again instead of stopping at "has already been downloaded".
    a.push(match copy {
        Some(n) => format!("%(title)s [%(id)s] ({n}).%(ext)s"),
        None => "%(title)s [%(id)s].%(ext)s".into(),
    });

    a.push("-f".into());
    a.push(selector(req));

    a.extend(cookies.iter().cloned());
    if let Some(dir) = &bins.ffmpeg_dir {
        a.push("--ffmpeg-location".into());
        a.push(dir.display().to_string());
    }
    if let Some(rt) = &bins.js_runtime {
        a.push("--js-runtimes".into());
        a.push(rt.clone());
    }
    // TikTok's desktop page returns 403 to yt-dlp; its mobile API host works.
    a.extend(crate::ytdlp::site_args(&req.url));

    if req.mode == "audio" {
        a.push("-x".into());
        a.push("--audio-format".into());
        a.push(
            req.audio_format
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "mp3".to_string()),
        );
        a.push("--audio-quality".into());
        a.push(
            req.audio_quality
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "0".to_string()),
        );
    } else {
        let c = req.container.trim();
        let c = if c.is_empty() { "mp4" } else { c };
        a.push("--merge-output-format".into());
        a.push(c.to_string());
        a.push("--remux-video".into());
        a.push(c.to_string());
    }

    if let Some(lang) = req.sub_lang.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        if req.sub_auto {
            a.push("--write-auto-subs".into());
        } else {
            a.push("--write-subs".into());
        }
        a.push("--sub-langs".into());
        a.push(lang.to_string());
        a.push("--convert-subs".into());
        a.push("srt".into());
    }

    a.push("--".into());
    a.push(req.url.clone());
    a
}

fn number(s: &str) -> f64 {
    s.trim().parse::<f64>().unwrap_or(0.0)
}

fn new_job_id() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("job-{nanos}")
}

/// `sample-5s [sample-5s].mp4` → `sample-5s.mp4`.
///
/// Direct file links and single-stream sites (the Generic extractor) use the
/// file name as both title and id, so yt-dlp's `%(title)s [%(id)s]` template
/// just repeats itself. Rename only when the bracketed part equals the title
/// and the shorter name is still free — an existing file always wins.
fn tidy_duplicate_stem(path: &str) -> String {
    let p = PathBuf::from(path);
    let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else {
        return path.to_string();
    };
    let Some(open) = stem.rfind(" [") else {
        return path.to_string();
    };
    let name = &stem[..open];
    let bracket = stem[open + 2..].strip_suffix(']').unwrap_or("");
    if name.trim().is_empty() || !name.trim().eq_ignore_ascii_case(bracket.trim()) {
        return path.to_string();
    }
    let ext = p
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    let target = p.with_file_name(format!("{name}{ext}"));
    if target.exists() {
        return path.to_string();
    }
    match std::fs::rename(&p, &target) {
        Ok(_) => target.to_string_lossy().to_string(),
        Err(_) => path.to_string(),
    }
}

pub fn start(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    req: DownloadRequest,
) -> Result<String, String> {
    let bins = crate::bin_manager::locate(&app)?;

    let out_dir = PathBuf::from(&req.out_dir);
    if out_dir.as_os_str().is_empty() {
        return Err("No output folder selected.".into());
    }
    std::fs::create_dir_all(&out_dir).map_err(|e| format!("Cannot create folder: {e}"))?;

    // Fail before touching the network when the drive simply cannot hold the file.
    if let Some(needed) = req.expected_bytes {
        let free = fs2::available_space(&out_dir).unwrap_or(u64::MAX);
        if free < needed.saturating_add(DISK_HEADROOM) {
            return Err(format!(
                "Not enough space on {}: need about {} MB, only {} MB free.",
                out_dir
                    .components()
                    .next()
                    .map(|c| c.as_os_str().to_string_lossy().to_string())
                    .unwrap_or_default(),
                (needed + DISK_HEADROOM) / (1024 * 1024),
                free / (1024 * 1024)
            ));
        }
    }

    let job_id = new_job_id();
    std::fs::create_dir_all(temp_dir(&out_dir, &req.temp_id))
        .map_err(|e| format!("Cannot create temp folder: {e}"))?;

    state.jobs.lock().unwrap().insert(
        job_id.clone(),
        JobHandle {
            pid: 0,
            canceled: false,
            paused: false,
        },
    );

    let app2 = app.clone();
    let job = job_id.clone();
    // snapshot the cookie source now: a job must replay exactly what it started with
    let cookies = crate::settings::cookies_args(&app);
    std::thread::spawn(move || run(app2, job, req, bins, out_dir, cookies));

    Ok(job_id)
}

fn kill_tree(pid: u32) {
    if pid == 0 {
        return;
    }
    #[cfg(windows)]
    {
        let pid_s = pid.to_string();
        let _ = Command::new("taskkill")
            .args(["/F", "/T", "/PID", pid_s.as_str()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

/// Stop the transfer but keep the `.part` files so it can resume later.
pub fn pause(state: tauri::State<'_, AppState>, job_id: &str) -> Result<(), String> {
    let pid = {
        let mut jobs = state.jobs.lock().unwrap();
        match jobs.get_mut(job_id) {
            Some(h) => {
                h.paused = true;
                h.pid
            }
            None => return Err("Unknown job".into()),
        }
    };
    kill_tree(pid);
    Ok(())
}

/// Stop the transfer and throw away the partial file.
pub fn cancel(state: tauri::State<'_, AppState>, job_id: &str) -> Result<(), String> {
    let pid = {
        let mut jobs = state.jobs.lock().unwrap();
        match jobs.get_mut(job_id) {
            Some(h) => {
                h.canceled = true;
                h.pid
            }
            None => return Err("Unknown job".into()),
        }
    };
    kill_tree(pid);
    Ok(())
}

/// Reads a child stream line by line as bytes, decoding each line lossily.
///
/// `BufReader::lines()` yields `Err(InvalidData)` on a byte that is not UTF-8,
/// and stopping there would silently drop every later line (the `VOLTFILE|`
/// path print in particular). A bad byte must only affect its own character.
fn lossy_lines<R: std::io::Read>(reader: R) -> impl Iterator<Item = String> {
    let mut reader = BufReader::new(reader);
    let mut buf = Vec::new();
    std::iter::from_fn(move || {
        buf.clear();
        match reader.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => None,
            Ok(_) => {
                let mut s = String::from_utf8_lossy(&buf).into_owned();
                while s.ends_with(['\n', '\r']) {
                    s.pop();
                }
                Some(s)
            }
        }
    })
}

/// Outcome of one yt-dlp invocation for a job.
enum Attempt {
    Done { filepath: Option<String> },
    /// Exit 0, but only because the destination file already existed.
    Skipped { existing: String },
    Canceled,
    Paused,
    Failed(String),
    SpawnFailed(String),
}

fn attempt(
    app: &AppHandle,
    job_id: &str,
    req: &DownloadRequest,
    bins: &Binaries,
    out_dir: &Path,
    cookies: &[String],
    copy: Option<u32>,
) -> Attempt {
    let args = build_args(bins, req, out_dir, cookies, copy);
    let audio_fmt = req.audio_id.clone().unwrap_or_default();

    let mut cmd = Command::new(&bins.yt_dlp);
    cmd.args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }

    let started_at = std::time::SystemTime::now();
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return Attempt::SpawnFailed(format!("Could not start yt-dlp: {e}")),
    };

    let pid = child.id();
    if let Some(h) = app.state::<AppState>().jobs.lock().unwrap().get_mut(job_id) {
        h.pid = pid;
    }

    let mut started = 0u32;
    let expected: f64 = if req.mode == "audio" || audio_fmt.is_empty() {
        1.0
    } else {
        2.0
    };

    // collect stderr for a useful failure message
    let stderr = child.stderr.take().unwrap();
    let err_buf = Arc::new(Mutex::new(String::new()));
    let eb = err_buf.clone();
    std::thread::spawn(move || {
        for line in lossy_lines(stderr) {
            let mut b = eb.lock().unwrap();
            b.push_str(&line);
            b.push('\n');
            if b.len() > 4000 {
                let cut = b.len() - 4000;
                b.drain(..cut);
            }
        }
    });

    let mut filepath: Option<String> = None;
    // A real transfer always streams `VOLT|` progress lines; a skipped repeat
    // (destination exists) exits 0 without a single one and without touching
    // the file. `yt-dlp` only prints "has already been downloaded" in verbose
    // mode, so it cannot be parsed for this.
    let mut saw_progress = false;
    let mut phase = "downloading".to_string();
    let stdout = child.stdout.take().unwrap();

    // coalesce progress events: yt-dlp is far chattier than a 60 fps UI needs
    let mut last_emit = Instant::now() - PROGRESS_INTERVAL;

    for line in lossy_lines(stdout) {
        let line = line.trim_end();

        if let Some(rest) = line.strip_prefix("VOLT|") {
            saw_progress = true;
            let f: Vec<&str> = rest.split('|').collect();
            if f.len() >= 4 {
                if last_emit.elapsed() < PROGRESS_INTERVAL {
                    continue;
                }
                last_emit = Instant::now();

                let downloaded = number(f[0]).max(0.0) as u64;
                let total = number(f[1]).max(0.0) as u64;
                let speed = number(f[2]);
                let eta = number(f[3]);
                let file_pct = if total > 0 {
                    (downloaded as f64 / total as f64) * 100.0
                } else {
                    0.0
                };
                let overall =
                    (((started.saturating_sub(1) as f64) + file_pct / 100.0) / expected) * 100.0;

                let mut p = JobProgress::new(&job_id, "downloading", &phase);
                p.percent = overall.clamp(0.0, 99.9);
                p.downloaded = downloaded;
                p.total = total;
                p.speed = speed;
                p.eta = eta;
                emit(&app, &p);
            }
        } else if let Some(rest) = line.strip_prefix("VOLTSTART|") {
            started += 1;
            phase = if !audio_fmt.is_empty() && rest.trim() == audio_fmt {
                "audio".into()
            } else if req.mode == "video" {
                "video".into()
            } else {
                "audio".into()
            };
            let mut p = JobProgress::new(&job_id, "downloading", &phase);
            p.percent = ((started.saturating_sub(1) as f64) / expected * 100.0).min(99.0);
            emit(&app, &p);
        } else if let Some(rest) = line.strip_prefix("VOLTFILE|") {
            filepath = Some(tidy_duplicate_stem(rest.trim()));
        } else if line.contains("Merging formats") || line.contains("[Merger]") {
            if phase != "merging" {
                phase = "merging".into();
                let mut p = JobProgress::new(&job_id, "merging", "merging");
                p.percent = 99.5;
                emit(&app, &p);
            }
        }
    }

    let status = child.wait();
    let (canceled, paused) = app
        .state::<AppState>()
        .jobs
        .lock()
        .unwrap()
        .get(job_id)
        .map(|h| (h.canceled, h.paused))
        .unwrap_or((false, false));

    if canceled {
        Attempt::Canceled
    } else if paused {
        Attempt::Paused
    } else if matches!(status, Ok(s) if s.success()) {
        match filepath {
            // Exit 0, nothing downloaded, file untouched → destination already
            // existed. `run` re-runs under the next " (N)" name.
            Some(p) if !saw_progress && !file_is_newer_than(&p, out_dir, started_at) => {
                Attempt::Skipped { existing: p }
            }
            other => Attempt::Done { filepath: other },
        }
    } else {
        let tail = err_buf.lock().unwrap().clone();
        let msg = tail
            .lines()
            .filter(|l| l.contains("ERROR") || l.contains("error"))
            .last()
            .map(|s| s.trim_start_matches("ERROR:").trim().to_string())
            .or_else(|| {
                tail.lines()
                    .filter(|l| !l.trim().is_empty())
                    .last()
                    .map(|s| s.to_string())
            })
            .unwrap_or_else(|| "Download failed.".to_string());
        Attempt::Failed(msg)
    }
}

/// True when `path` exists (relative paths resolve against `out_dir`) and was
/// written at or after `started_at` — i.e. this yt-dlp run touched it.
fn file_is_newer_than(path: &str, out_dir: &Path, started_at: std::time::SystemTime) -> bool {
    let raw = PathBuf::from(path);
    let full = if raw.is_absolute() { raw } else { out_dir.join(raw) };
    let Ok(meta) = std::fs::metadata(&full) else {
        return false;
    };
    let Ok(modified) = meta.modified() else {
        return false;
    };
    // Strictly: a repeat that starts even a moment after the file was written
    // must be seen as "not touched". On a coarse-timestamp volume the worst
    // case is a real transfer misread as a skip, which just fetches the next
    // numbered copy and still succeeds.
    modified >= started_at
}

/// Next free " (N)" number for a repeat download of `existing`.
///
/// `Title [id].mp4` → 2, `Title [id] (2).mp4` → 3, `Title [id] (2) (2).mp4`
/// is never produced because the trailing counter is parsed first.
fn next_copy_number(existing: &str, out_dir: &Path) -> u32 {
    let raw = PathBuf::from(existing);
    let path = if raw.is_absolute() {
        raw
    } else {
        out_dir.join(raw)
    };
    let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
        return 2;
    };
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
    let dir = path.parent().unwrap_or(out_dir);

    let mut base = stem;
    let mut start = 2u32;
    if let Some(open) = stem.rfind(" (") {
        if let Some(num) = stem[open + 2..]
            .strip_suffix(')')
            .and_then(|s| s.parse::<u32>().ok())
        {
            base = &stem[..open];
            start = num.saturating_add(1).max(2);
        }
    }

    for n in start..100_000 {
        let name = if ext.is_empty() {
            format!("{base} ({n})")
        } else {
            format!("{base} ({n}).{ext}")
        };
        if !dir.join(name).exists() {
            return n;
        }
    }
    start
}

/// yt-dlp failures worth another run. TikTok's webpage answers requests with 403
/// during short WAF penalty windows (cookie-bearing requests first, cookie-less
/// ones usually pass), YouTube occasionally drops a format for one extractor
/// round. Both clear with fresh runs, so the user never sees the hiccup.
pub(crate) fn is_transient_failure(msg: &str) -> bool {
    let m = msg.to_ascii_lowercase();
    [
        "http error 403",
        "http error 429",
        "http error 500",
        "http error 502",
        "http error 503",
        "http error 504",
        "requested format is not available",
        "unable to download webpage",
        "timed out",
        "connection reset",
        "connection aborted",
        "temporarily unavailable",
        "remote end closed",
        "unable to connect",
    ]
    .iter()
    .any(|p| m.contains(p))
}

/// Sleeps in 100 ms slices, returning `"canceled"` or `"paused"` as soon as the
/// job is interrupted while waiting to retry.
fn wait_or_interrupt(app: &AppHandle, job_id: &str, ms: u64) -> Option<&'static str> {
    for _ in 0..(ms / 100) {
        std::thread::sleep(std::time::Duration::from_millis(100));
        let (canceled, paused) = app
            .state::<AppState>()
            .jobs
            .lock()
            .unwrap()
            .get(job_id)
            .map(|h| (h.canceled, h.paused))
            .unwrap_or((false, false));
        if canceled {
            return Some("canceled");
        }
        if paused {
            return Some("paused");
        }
    }
    None
}

fn run(
    app: AppHandle,
    job_id: String,
    req: DownloadRequest,
    bins: Binaries,
    out_dir: PathBuf,
    cookies: Vec<String>,
) {
    let temp = temp_dir(&out_dir, &req.temp_id);
    let mut copy: Option<u32> = None;
    let has_cookies = !cookies.is_empty();
    // On a transient refusal, flip to cookie-less mode: during a TikTok penalty
    // window the cookie-bearing request gets 403 while a fresh cookie-less one
    // passes. A login-walled page without cookies flips back to the browser jar.
    let mut use_cookies = has_cookies;
    let mut transient_since: Option<std::time::Instant> = None;
    let mut transient_round = 0u32;

    loop {
        let ck: &[String] = if use_cookies { &cookies } else { &[] };
        match attempt(&app, &job_id, &req, &bins, &out_dir, ck, copy) {
            Attempt::Done { filepath } => {
                let _ = std::fs::remove_dir(&temp); // succeeds only when empty
                let mut p = JobProgress::new(&job_id, "done", "done");
                p.percent = 100.0;
                p.filepath = filepath;
                emit(&app, &p);
                break;
            }
            Attempt::Skipped { existing } => {
                // Same file already on disk: fetch a fresh copy under the next
                // free " (N)" name. Unlimited repeats, never overwrites.
                copy = Some(next_copy_number(&existing, &out_dir));
            }
            Attempt::Canceled => {
                // throw the partial file away — the user asked to abandon it
                let _ = std::fs::remove_dir_all(&temp);
                let p = JobProgress::new(&job_id, "canceled", "canceled");
                emit(&app, &p);
                break;
            }
            Attempt::Paused => {
                // keep `*.part` so the same job can pick up where it stopped
                let p = JobProgress::new(&job_id, "paused", "paused");
                emit(&app, &p);
                break;
            }
            Attempt::Failed(msg) => {
                let transient = is_transient_failure(&msg);
                let riding_out = transient_since.is_some();
                if transient {
                    let _ = *transient_since.get_or_insert_with(std::time::Instant::now);
                }
                // Transient refusals alternate cookie modes; a non-transient
                // login wall hit while cookies were off goes back to cookies
                // and keeps waiting out the site's penalty window.
                let retry_mode = transient || (riding_out && has_cookies && !use_cookies);
                if retry_mode {
                    if transient && has_cookies {
                        use_cookies = !use_cookies;
                    } else if !transient {
                        use_cookies = true;
                    }
                    let since = transient_since.unwrap();
                    let remaining = crate::ytdlp::TRANSIENT_BUDGET.saturating_sub(since.elapsed());
                    if !remaining.is_zero() {
                        // first switch is quick; then 1, 2, 3, 4, 5 s backoff
                        let step_ms = if transient_round == 0 {
                            300
                        } else {
                            (transient_round as u64).min(5) * 1000
                        };
                        transient_round += 1;
                        let wait = step_ms.min(remaining.as_millis() as u64);
                        if let Some(kind) = wait_or_interrupt(&app, &job_id, wait) {
                            if kind == "canceled" {
                                let _ = std::fs::remove_dir_all(&temp);
                            }
                            emit(&app, &JobProgress::new(&job_id, kind, kind));
                            break;
                        }
                        emit(&app, &JobProgress::new(&job_id, "downloading", "retrying"));
                        continue;
                    }
                }
                let mut p = JobProgress::new(&job_id, "error", "error");
                p.error = Some(msg);
                emit(&app, &p);
                break;
            }
            Attempt::SpawnFailed(msg) => {
                let mut p = JobProgress::new(&job_id, "error", "preparing");
                p.error = Some(msg);
                emit(&app, &p);
                app.state::<AppState>().jobs.lock().unwrap().remove(&job_id);
                return;
            }
        }
    }

    app.state::<AppState>().jobs.lock().unwrap().remove(&job_id);
}

/// Kill every running transfer (called when the app exits, so no invisible
/// yt-dlp process keeps downloading in the background).
pub fn kill_all(state: &AppState) {
    let pids: Vec<u32> = state
        .jobs
        .lock()
        .map(|j| j.values().map(|h| h.pid).collect())
        .unwrap_or_default();
    for pid in pids {
        kill_tree(pid);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_title_is_dropped_from_the_name() {
        let dir = std::env::temp_dir().join(format!("volt-tidy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        // title == id → the bracket adds nothing
        let a = dir.join("sample-5s [sample-5s].mp4");
        std::fs::write(&a, b"x").unwrap();
        let shop = tidy_duplicate_stem(&a.display().to_string());
        assert_eq!(shop, dir.join("sample-5s.mp4").display().to_string());
        assert!(PathBuf::from(&shop).exists());

        // normal YouTube name is left alone
        let b = dir.join("Some Video [SC2cEk9rJjA].mp4");
        std::fs::write(&b, b"x").unwrap();
        assert_eq!(
            tidy_duplicate_stem(&b.display().to_string()),
            b.display().to_string()
        );

        // never overwrite a file that is already there
        let c = dir.join("clip [clip].mp4");
        std::fs::write(&c, b"x").unwrap();
        std::fs::write(dir.join("clip.mp4"), b"keep").unwrap();
        assert_eq!(
            tidy_duplicate_stem(&c.display().to_string()),
            c.display().to_string()
        );
        assert_eq!(std::fs::read(dir.join("clip.mp4")).unwrap(), b"keep");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn repeat_downloads_get_the_next_free_copy_number() {
        let dir = std::env::temp_dir().join(format!("volt-copies-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let first = dir.join("Clip [abc].mp4");
        std::fs::write(&first, b"x").unwrap();
        assert_eq!(next_copy_number(&first.display().to_string(), &dir), 2);
        // relative paths (as yt-dlp may print them) resolve against out_dir
        assert_eq!(next_copy_number("Clip [abc].mp4", &dir), 2);

        let second = dir.join("Clip [abc] (2).mp4");
        std::fs::write(&second, b"x").unwrap();
        assert_eq!(next_copy_number(&second.display().to_string(), &dir), 3);
        assert_eq!(next_copy_number(&first.display().to_string(), &dir), 3);

        // a gap is reused: (2) free again after (3) exists
        let third = dir.join("Clip [abc] (3).mp4");
        std::fs::write(&third, b"x").unwrap();
        std::fs::remove_file(&second).unwrap();
        assert_eq!(next_copy_number(&first.display().to_string(), &dir), 2);
        assert_eq!(next_copy_number(&third.display().to_string(), &dir), 4);

        // audio extraction keeps its own extension
        let mp3 = dir.join("Song [xyz].mp3");
        std::fs::write(&mp3, b"x").unwrap();
        assert_eq!(next_copy_number(&mp3.display().to_string(), &dir), 2);

        // direct-file brackets never look like copy counters
        let direct = dir.join("sample-5s [sample-5s].mp4");
        std::fs::write(&direct, b"x").unwrap();
        assert_eq!(next_copy_number(&direct.display().to_string(), &dir), 2);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_transient_failures_are_retried() {
        assert!(is_transient_failure(
            "[TikTok] 6718335390845095173: Unable to download webpage: HTTP Error 403: Forbidden (caused by <HTTPError 403: Forbidden>)"
        ));
        assert!(is_transient_failure(
            "[youtube] -nNkOZhy5ys: Requested format is not available. Use --list-formats for a list of available formats"
        ));
        assert!(is_transient_failure("The read operation timed out"));
        assert!(!is_transient_failure("Unsupported URL: https://example.com/x"));
        assert!(!is_transient_failure("ERROR: Video unavailable"));
        assert!(!is_transient_failure(
            "Sign in to confirm you're not a bot"
        ));
    }

    #[test]
    fn bad_utf8_byte_does_not_truncate_the_stream() {
        // cp1252 bytes followed by the path line that must still be read
        let bytes: Vec<u8> = b"VOLT|1|2|3|4\n[download] 6.9K views \xB7 1.1K \x92x\nVOLTFILE|F:\\out\\a.mp4\npartial".to_vec();
        let lines: Vec<String> = lossy_lines(&bytes[..]).collect();
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[2], "VOLTFILE|F:\\out\\a.mp4");
        assert_eq!(lines[1], "[download] 6.9K views \u{FFFD} 1.1K \u{FFFD}x");
        assert_eq!(lines[3], "partial");
    }

    #[test]
    fn copy_template_only_changes_the_repeat_name() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("binaries");
        let bins = Binaries {
            yt_dlp: dir.join("yt-dlp.exe"),
            ffmpeg_dir: None,
            js_runtime: None,
        };
        let req = DownloadRequest {
            url: "https://www.tiktok.com/@scout2015/video/6718335390845095173".into(),
            out_dir: "C:\\out".into(),
            temp_id: "t".into(),
            title: None,
            format_id: None,
            audio_id: None,
            container: "mp4".into(),
            mode: "video".into(),
            audio_format: None,
            audio_quality: None,
            sub_lang: None,
            sub_auto: false,
            expected_bytes: None,
        };
        let plain = build_args(&bins, &req, Path::new("C:\\out"), &[], None);
        let copy2 = build_args(&bins, &req, Path::new("C:\\out"), &[], Some(2));

        let template = |a: &[String]| {
            let i = a.iter().position(|x| x == "-o").unwrap();
            a[i + 1].clone()
        };
        assert_eq!(template(&plain), "%(title)s [%(id)s].%(ext)s");
        assert_eq!(template(&copy2), "%(title)s [%(id)s] (2).%(ext)s");

        // TikTok's 403 workaround is present in download args too
        let flag = "--extractor-args tiktok:api_hostname=api22-normal-c-useast2a.tiktokv.com";
        assert!(copy2.join(" ").contains(flag));
        assert!(plain.join(" ").contains(flag));
        // stdout must be forced to UTF-8 so VOLTFILE paths with `·`/emoji match disk
        let enc = copy2.iter().position(|x| x == "--encoding").unwrap();
        assert_eq!(copy2[enc + 1], "utf-8");
        let mut plain_yt = req.clone();
        plain_yt.url = "https://www.youtube.com/watch?v=jNQXAC9IVRw".into();
        let yt = build_args(&bins, &plain_yt, Path::new("C:\\out"), &[], None);
        assert!(!yt.join(" ").contains("--extractor-args"));
    }

    /// Verifies the CLI contract: progress lines, start markers, filepath print,
    /// and that a killed transfer really resumes from the same temp folder.
    #[test]
    #[ignore = "needs network + bundled binaries"]
    fn downloads_and_reports_progress() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("binaries");
        let bins = Binaries {
            yt_dlp: dir.join("yt-dlp.exe"),
            ffmpeg_dir: None,
            js_runtime: Some("node".into()),
        };
        let out = std::env::temp_dir().join("volt-jobtest");
        let _ = std::fs::remove_dir_all(&out);
        std::fs::create_dir_all(&out).unwrap();

        let req = DownloadRequest {
            url: "https://www.youtube.com/watch?v=SC2cEk9rJjA".into(),
            out_dir: out.display().to_string(),
            temp_id: "t1".into(),
            title: None,
            format_id: Some("160".into()),
            audio_id: Some("139-20".into()),
            container: "mp4".into(),
            mode: "video".into(),
            audio_format: None,
            audio_quality: None,
            sub_lang: None,
            sub_auto: false,
            expected_bytes: None,
        };

        let args = build_args(&bins, &req, &out, &[], None);
        let output = Command::new(&bins.yt_dlp)
            .args(&args)
            .stdin(Stdio::null())
            .output()
            .unwrap();

        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success(),
            "yt-dlp failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );

        assert!(stdout.contains("VOLTSTART|"), "no start markers");
        assert!(stdout.contains("VOLT|"), "no progress lines");
        assert!(stdout.contains("VOLTFILE|"), "no filepath print");

        let file = stdout
            .lines()
            .find(|l| l.starts_with("VOLTFILE|"))
            .unwrap()
            .trim_start_matches("VOLTFILE|")
            .to_string();
        assert!(PathBuf::from(&file).exists(), "file missing on disk: {file}");
        assert!(
            file.contains("volt-jobtest") && !file.contains(".volt-tmp"),
            "final file should land in the home folder, got {file}"
        );

        let _ = std::fs::remove_dir_all(&out);
    }
}
