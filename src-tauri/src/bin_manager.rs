//! Locating the sidecars (yt-dlp, ffmpeg, deno) in dev and in a packaged build.

use std::path::{Path, PathBuf};
use std::process::Command;
use tauri::Manager;

pub struct Binaries {
    pub yt_dlp: PathBuf,
    /// Folder holding ffmpeg.exe; `None` means "let yt-dlp use PATH" (dev machines).
    pub ffmpeg_dir: Option<PathBuf>,
    /// Value for `--js-runtimes`, e.g. `deno:C:\...\binaries` or `node`.
    /// yt-dlp needs a JS runtime for YouTube since late 2025 (EJS).
    pub js_runtime: Option<String>,
}

/// Dev builds read `src-tauri/binaries`; a packaged build reads the bundled resources.
fn resource_dirs(app: &tauri::AppHandle) -> Vec<PathBuf> {
    let mut dirs = Vec::new();

    if let Ok(p) = app
        .path()
        .resolve("binaries", tauri::path::BaseDirectory::Resource)
    {
        dirs.push(p);
    }

    dirs.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("binaries"));
    dirs
}

/// `%APPDATA%\com.volt.downloader\bin` — where the in-app updater writes a newer yt-dlp.
/// Must win over the bundled copy so an update survives app upgrades.
fn app_bin_dir(app: &tauri::AppHandle) -> Option<PathBuf> {
    app.path().app_data_dir().ok().map(|d| d.join("bin"))
}

pub fn locate(app: &tauri::AppHandle) -> Result<Binaries, String> {
    let dirs = resource_dirs(app);
    let bundled = dirs
        .iter()
        .find(|d| d.join("yt-dlp.exe").exists())
        .cloned();
    let appdata_bin = app_bin_dir(app).filter(|d| d.join("yt-dlp.exe").exists());

    let yt_dlp = appdata_bin
        .as_ref()
        .map(|d| d.join("yt-dlp.exe"))
        .or_else(|| bundled.as_ref().map(|d| d.join("yt-dlp.exe")))
        .ok_or_else(|| {
            "yt-dlp.exe not found. Run: powershell -ExecutionPolicy Bypass -File scripts\\fetch-binaries.ps1"
                .to_string()
        })?;

    let ffmpeg_dir = [bundled.as_deref(), appdata_bin.as_deref()]
        .into_iter()
        .flatten()
        .find(|d| d.join("ffmpeg.exe").exists())
        .map(Path::to_path_buf);

    Ok(Binaries {
        yt_dlp,
        ffmpeg_dir,
        js_runtime: find_js_runtime(bundled.as_deref(), appdata_bin.as_deref()),
    })
}

/// The bundled deno wins (no install needed), then deno/node from PATH.
fn find_js_runtime(bundled: Option<&Path>, appdata: Option<&Path>) -> Option<String> {
    for dir in [bundled, appdata].into_iter().flatten() {
        if dir.join("deno.exe").exists() {
            return Some(format!("deno:{}", dir.display()));
        }
    }
    for name in ["deno", "node"] {
        if on_path(name) {
            return Some(name.to_string());
        }
    }
    None
}

fn on_path(exe: &str) -> bool {
    Command::new(exe)
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

const GIB: u64 = 1024 * 1024 * 1024;

/// Where downloads go by default.
///
/// The obvious choice (`%USERPROFILE%\Downloads`) is wrong on a machine whose
/// system drive is nearly full — a 4K file is 1.3 GB and the drive may have
/// less than that. So: use the user's Downloads folder only when its volume has
/// real headroom, otherwise fall back to the fixed drive with the most free
/// space.
pub fn default_download_dir() -> PathBuf {
    let home = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .unwrap_or_default();
    let user_downloads = PathBuf::from(&home).join("Downloads").join("Volt Downloader");

    if fs2::available_space(&home).map(|f| f > 20 * GIB).unwrap_or(false) {
        return user_downloads;
    }

    if let Some(best) = roomiest_drive() {
        return best.join("Volt Downloader");
    }

    user_downloads
}

/// Scan drive letters and pick the fixed volume with the most free space.
fn roomiest_drive() -> Option<PathBuf> {
    let mut best: Option<(u64, PathBuf)> = None;

    for letter in b'C'..=b'Z' {
        let root = PathBuf::from(format!("{}:\\", letter as char));
        if !root.exists() {
            continue;
        }
        let (Ok(total), Ok(free)) = (fs2::total_space(&root), fs2::available_space(&root)) else {
            continue;
        };
        if total == 0 || free < 8 * GIB {
            continue;
        }
        if best.as_ref().map(|(f, _)| free > *f).unwrap_or(true) {
            best = Some((free, root));
        }
    }

    best.map(|(_, p)| p)
}
