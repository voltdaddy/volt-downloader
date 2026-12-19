//! In-app yt-dlp updater.
//!
//! The app ships a pinned yt-dlp; sites change, so Settings has one button that
//! drops the latest release into `%APPDATA%\com.volt.downloader\bin`. The
//! download uses WinHTTP (part of Windows) — no HTTP crate, no extra bytes.
//! The new file only replaces the old one after `--version` proves it runs.

use std::ffi::c_void;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use windows_sys::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER,
    WINHTTP_QUERY_STATUS_CODE,
};

const HOST: &str = "github.com";
const PATH: &str = "/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";

/// Owns one WinHTTP handle and closes it on every exit path.
struct Handle(*mut c_void);

impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn fail(step: &str) -> String {
    format!("Update failed ({step}). Check your internet connection and try again.")
}

/// Downloads the latest release into `dest`, checking it before the caller swaps it in.
pub fn download_ytdlp(dest: &Path) -> Result<(), String> {
    unsafe {
        let agent = wide("Volt Downloader");
        let session = Handle(WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        ));
        if session.0.is_null() {
            return Err(fail("session"));
        }
        WinHttpSetTimeouts(session.0, 15_000, 20_000, 30_000, 60_000);

        let host = wide(HOST);
        let connect = Handle(WinHttpConnect(session.0, host.as_ptr(), 443, 0));
        if connect.0.is_null() {
            return Err(fail("connect"));
        }

        let verb = wide("GET");
        let path = wide(PATH);
        let request = Handle(WinHttpOpenRequest(
            connect.0,
            verb.as_ptr(),
            path.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ));
        if request.0.is_null() {
            return Err(fail("request"));
        }

        if WinHttpSendRequest(
            request.0,
            std::ptr::null(),
            0,
            std::ptr::null(),
            0,
            0,
            0,
        ) == 0
            || WinHttpReceiveResponse(request.0, std::ptr::null_mut()) == 0
        {
            return Err(fail("network"));
        }

        let mut status: u32 = 0;
        let mut len = std::mem::size_of::<u32>() as u32;
        let ok = WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            &mut status as *mut u32 as *mut c_void,
            &mut len,
            std::ptr::null_mut(),
        );
        if ok == 0 || status != 200 {
            return Err(format!(
                "Update failed: the download server answered HTTP {status}."
            ));
        }

        let mut file = File::create(dest).map_err(|e| format!("Cannot write the new yt-dlp: {e}"))?;
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let mut read: u32 = 0;
            if WinHttpReadData(
                request.0,
                buf.as_mut_ptr() as *mut c_void,
                buf.len() as u32,
                &mut read,
            ) == 0
            {
                let _ = std::fs::remove_file(dest);
                return Err(fail("download"));
            }
            if read == 0 {
                break;
            }
            file.write_all(&buf[..read as usize])
                .map_err(|e| format!("Cannot write the new yt-dlp: {e}"))?;
        }
        file.flush().map_err(|e| e.to_string())?;
    }

    let size = std::fs::metadata(dest).map(|m| m.len()).unwrap_or(0);
    if size < 5 * 1024 * 1024 {
        let _ = std::fs::remove_file(dest);
        return Err("Update failed: the downloaded file is too small. Try again later.".into());
    }
    Ok(())
}

/// Installs a newer yt-dlp into the writable app-data folder.
pub fn update_yt_dlp(app: &tauri::AppHandle) -> Result<String, String> {
    use tauri::Manager;

    let dir: PathBuf = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Cannot find app data folder: {e}"))?
        .join("bin");
    std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create {dir:?}: {e}"))?;

    let dest = dir.join("yt-dlp.exe");
    let tmp = dir.join("yt-dlp.new.exe");
    let _ = std::fs::remove_file(&tmp);

    download_ytdlp(&tmp)?;

    let version = binary_version(&tmp)?;
    // Windows cannot rename over a file another process holds open.
    if let Err(e) = std::fs::remove_file(&dest) {
        if e.kind() != std::io::ErrorKind::NotFound {
            let _ = std::fs::remove_file(&tmp);
            return Err("Cannot replace yt-dlp while a download is running. Cancel it, then try again.".into());
        }
    }
    std::fs::rename(&tmp, &dest).map_err(|e| format!("Cannot replace yt-dlp: {e}"))?;

    Ok(version)
}

/// `yt-dlp --version` on the currently used binary.
pub fn current_version(app: &tauri::AppHandle) -> Result<String, String> {
    let bins = crate::bin_manager::locate(app)?;
    binary_version(&bins.yt_dlp)
}

fn binary_version(exe: &Path) -> Result<String, String> {
    let out = Command::new(exe)
        .arg("--version")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("Cannot run yt-dlp: {e}"))?;
    if !out.status.success() {
        return Err("The downloaded yt-dlp does not run. Kept the previous version.".into());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}
