mod bin_manager;
mod clipboard;
mod job_engine;
mod settings;
mod transcript;
mod updater;
mod url_resolver;
mod ytdlp;

use job_engine::{AppState, DownloadRequest};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tauri::Manager;

#[tauri::command(async)]
fn resolve_video(app: tauri::AppHandle, url: String) -> Result<ytdlp::VideoInfo, String> {
    let normalized = url_resolver::normalize(&url);
    if normalized.is_empty() {
        return Err("Paste a link first.".into());
    }
    if !(normalized.starts_with("http://") || normalized.starts_with("https://")) {
        return Err("Paste a full link - it must start with http:// or https://".into());
    }
    let bins = bin_manager::locate(&app)?;
    let cookies = settings::cookies_args(&app);
    ytdlp::resolve(&bins, &normalized, &cookies)
}

/// Text currently on the Windows clipboard ("Paste & Analyze").
#[tauri::command]
fn read_clipboard() -> Result<String, String> {
    clipboard::read_text()
}

/// Copies text to the clipboard (transcript "Copy" button).
#[tauri::command]
fn copy_text(text: String) -> Result<(), String> {
    clipboard::write_text(&text)
}

/// Version of the yt-dlp the app is actually using (bundled or updated copy).
#[tauri::command(async)]
fn yt_dlp_version(app: tauri::AppHandle) -> Result<String, String> {
    updater::current_version(&app)
}

/// Downloads the latest yt-dlp into app data; it wins over the bundled copy.
#[tauri::command(async)]
fn update_yt_dlp(app: tauri::AppHandle) -> Result<String, String> {
    updater::update_yt_dlp(&app)
}

/// Fetches one caption track and returns it as timed cues.
///
/// Runs the CLI on a blocking thread: yt-dlp can take a second or two, and the
/// window must keep painting at 60 fps while it does.
#[tauri::command]
async fn fetch_transcript(
    app: tauri::AppHandle,
    url: String,
    lang: String,
    auto: bool,
) -> Result<transcript::Transcript, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bins = bin_manager::locate(&app)?;
        let cookies = settings::cookies_args(&app);
        transcript::fetch(&bins, &cookies, &url, &lang, auto)
    })
    .await
    .map_err(|e| format!("Transcript task failed: {e}"))?
}

/// Writes `<title>.txt` or `<title>.srt` next to the downloads.
#[tauri::command(async)]
fn save_transcript(
    out_dir: String,
    stem: String,
    cues: Vec<transcript::Cue>,
    kind: String,
) -> Result<String, String> {
    if out_dir.trim().is_empty() {
        return Err("Pick an output folder first.".into());
    }
    let ext = match kind.as_str() {
        "srt" => "srt",
        "txt" => "txt",
        _ => return Err("Transcript format must be txt or srt.".into()),
    };
    let dir = PathBuf::from(out_dir.trim());
    std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create the output folder: {e}"))?;

    let path = dir.join(format!("{}.{}", safe_stem(&stem), ext));
    let body = if ext == "srt" {
        transcript::to_srt(&cues)
    } else {
        transcript::to_txt(&cues)
    };
    std::fs::write(&path, body).map_err(|e| format!("Cannot write transcript: {e}"))?;
    Ok(path.display().to_string())
}

/// Keeps a video title usable as a Windows file name.
fn safe_stem(raw: &str) -> String {
    let mut s: String = raw
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    while s.ends_with('.') || s.ends_with(' ') {
        s.pop();
    }
    let s = s.trim();
    if s.is_empty() {
        "transcript".to_string()
    } else {
        s.chars().take(120).collect()
    }
}

/// Which browser (if any) supplies login cookies to yt-dlp.
#[tauri::command]
fn get_settings(app: tauri::AppHandle) -> settings::Settings {
    settings::load(&app)
}

#[tauri::command]
fn save_settings(app: tauri::AppHandle, value: settings::Settings) -> Result<(), String> {
    settings::save(&app, &value)
}

#[tauri::command]
fn start_download(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    req: DownloadRequest,
) -> Result<String, String> {
    job_engine::start(app, state, req)
}

#[tauri::command]
fn pause_job(state: tauri::State<'_, AppState>, job_id: String) -> Result<(), String> {
    job_engine::pause(state, &job_id)
}

#[tauri::command]
fn cancel_job(state: tauri::State<'_, AppState>, job_id: String) -> Result<(), String> {
    job_engine::cancel(state, &job_id)
}

#[tauri::command]
fn default_download_dir() -> String {
    bin_manager::default_download_dir().display().to_string()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DiskInfo {
    /// drive root, e.g. "D:"
    root: String,
    free: u64,
    total: u64,
}

/// Free space of the volume that holds `path`, walking up until something exists.
#[tauri::command]
fn disk_info(path: String) -> Result<DiskInfo, String> {
    let start = if path.trim().is_empty() {
        bin_manager::default_download_dir()
    } else {
        PathBuf::from(&path)
    };

    let mut probe = start.clone();
    while !probe.exists() {
        match probe.parent() {
            Some(p) if !p.as_os_str().is_empty() => probe = p.to_path_buf(),
            _ => break,
        }
    }
    if !probe.exists() {
        probe = bin_manager::default_download_dir();
    }

    let free = fs2::available_space(&probe).map_err(|e| format!("Cannot read free space: {e}"))?;
    let total = fs2::total_space(&probe).map_err(|e| format!("Cannot read disk size: {e}"))?;

    Ok(DiskInfo {
        root: root_label(&probe),
        free,
        total,
    })
}

fn root_label(p: &Path) -> String {
    p.components()
        .next()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .unwrap_or_default()
}

#[tauri::command]
fn reveal_path(path: String) -> Result<(), String> {
    let p = PathBuf::from(&path);
    #[cfg(windows)]
    {
        if p.is_file() {
            Command::new("explorer")
                .arg(format!("/select,{}", p.display()))
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| format!("Cannot open Explorer: {e}"))?;
        } else {
            let dir = if p.is_dir() {
                p
            } else {
                p.parent().map(Path::to_path_buf).unwrap_or_default()
            };
            Command::new("explorer")
                .arg(dir.display().to_string())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| format!("Cannot open Explorer: {e}"))?;
        }
    }
    Ok(())
}

/// Removes the partial download of one job (used by "Discard").
#[tauri::command]
fn clear_partials(out_dir: String, temp_id: String) -> Result<(), String> {
    if temp_id.trim().is_empty() {
        return Ok(());
    }
    let dir = job_engine::temp_dir(Path::new(&out_dir), &temp_id);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|e| format!("Cannot delete partial file: {e}"))?;
    }
    Ok(())
}

/* ------------------------------------------------------------------ */
/* queue persistence                                                   */
/* ------------------------------------------------------------------ */

fn queue_file(app: &tauri::AppHandle) -> Option<PathBuf> {
    app.path().app_data_dir().ok().map(|d| d.join("queue.json"))
}

/// Jobs survive a crash, a power cut and a normal restart.
#[tauri::command]
fn load_jobs(app: tauri::AppHandle) -> Result<Vec<serde_json::Value>, String> {
    let Some(path) = queue_file(&app) else {
        return Ok(Vec::new());
    };
    if !path.exists() {
        return Ok(Vec::new());
    }

    let raw = std::fs::read_to_string(&path).map_err(|e| format!("Cannot read queue: {e}"))?;
    match serde_json::from_str::<Vec<serde_json::Value>>(&raw) {
        Ok(v) => Ok(v),
        Err(_) => {
            // never let one broken file break the app: keep it for inspection
            let _ = std::fs::rename(&path, path.with_extension("json.bad"));
            Ok(Vec::new())
        }
    }
}

#[tauri::command]
fn save_jobs(app: tauri::AppHandle, jobs: Vec<serde_json::Value>) -> Result<(), String> {
    let Some(path) = queue_file(&app) else {
        return Ok(());
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("Cannot create app data folder: {e}"))?;
    }

    // keep the list bounded — history grows forever otherwise
    let skip = jobs.len().saturating_sub(120);
    let trimmed: Vec<serde_json::Value> = jobs.into_iter().skip(skip).collect();
    let raw = serde_json::to_string_pretty(&trimmed).map_err(|e| e.to_string())?;

    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, raw).map_err(|e| format!("Cannot write queue: {e}"))?;
    let _ = std::fs::remove_file(&path); // Windows rename fails on an existing target
    std::fs::rename(&tmp, &path).map_err(|e| format!("Cannot replace queue: {e}"))?;
    Ok(())
}

pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            resolve_video,
            read_clipboard,
            copy_text,
            fetch_transcript,
            save_transcript,
            get_settings,
            save_settings,
            start_download,
            pause_job,
            cancel_job,
            default_download_dir,
            disk_info,
            reveal_path,
            clear_partials,
            load_jobs,
            save_jobs,
            yt_dlp_version,
            update_yt_dlp
        ])
        .build(tauri::generate_context!())
        .expect("error while building Volt Downloader");

    app.run(|handle, event| {
        // closing the window must not leave a hidden yt-dlp downloading
        if let tauri::RunEvent::Exit = event {
            let state = handle.state::<AppState>();
            job_engine::kill_all(&state);
        }
    });
}
