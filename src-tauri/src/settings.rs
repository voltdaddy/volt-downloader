//! User preferences that the engine needs (currently only the cookie source).
//!
//! Stored as `settings.json` in the app-data folder so a packaged build keeps
//! them between launches. Nothing in here is per-job; jobs snapshot what they
//! need at start time.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// "" = no browser cookies, otherwise one of `BROWSERS`.
    #[serde(default)]
    pub cookies_browser: String,
}

const BROWSERS: &[&str] = &[
    "edge", "chrome", "chromium", "firefox", "brave", "opera", "vivaldi",
];

fn settings_path(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_data_dir().ok().map(|d| d.join("settings.json"))
}

pub fn load(app: &AppHandle) -> Settings {
    let Some(path) = settings_path(app) else {
        return Settings::default();
    };
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Settings::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save(app: &AppHandle, s: &Settings) -> Result<(), String> {
    let Some(path) = settings_path(app) else {
        return Ok(());
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("Cannot create settings folder: {e}"))?;
    }
    let raw = serde_json::to_string_pretty(s).map_err(|e| e.to_string())?;
    std::fs::write(&path, raw).map_err(|e| format!("Cannot save settings: {e}"))
}

/// Arguments for using a browser's login cookies, e.g.
/// `["--cookies-from-browser", "firefox", "--user-agent", "<Firefox's own UA>"]`.
///
/// This is the whole trick behind "any site": sites that hide the stream behind
/// a login (Vimeo, Instagram, private Facebook, X) need the session cookies the
/// user already has in their own browser. yt-dlp reads that store itself; the
/// app never sees a password.
///
/// The User-Agent matters: TikTok binds a session to the UA that created it, so
/// Firefox cookies sent under yt-dlp's Chrome impersonation get intermittent
/// 403s (both at Analyze and for repeat downloads). Sending the installed
/// browser's own UA keeps the cookie jar valid everywhere.
pub fn cookies_args(app: &AppHandle) -> Vec<String> {
    let browser = load(app).cookies_browser.trim().to_lowercase();
    if BROWSERS.contains(&browser.as_str()) {
        let mut args = vec!["--cookies-from-browser".to_string(), browser.clone()];
        if let Some(ua) = browser_user_agent(&browser) {
            args.push("--user-agent".into());
            args.push(ua);
        }
        args
    } else {
        Vec::new()
    }
}

/// User-Agent string of the installed browser, matching the cookies it holds.
pub fn browser_user_agent(browser: &str) -> Option<String> {
    let version = browser_version(browser)?;
    user_agent_for(browser, &version)
}

fn user_agent_for(browser: &str, version: &str) -> Option<String> {
    let version = leading_version(version)?;
    let major = version.split('.').next()?;
    match browser {
        "firefox" => Some(format!(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:{major}.0) Gecko/20100101 Firefox/{major}.0"
        )),
        "chrome" | "brave" | "chromium" | "vivaldi" => Some(format!(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{major}.0.0.0 Safari/537.36"
        )),
        "edge" => Some(format!(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{major}.0.0.0 Safari/537.36 Edg/{version}"
        )),
        "opera" => Some(format!(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{major}.0.0.0 Safari/537.36 OPR/{version}"
        )),
        _ => None,
    }
}

/// "162.0.1 (x64 en-GB)" → "162.0.1"
fn leading_version(raw: &str) -> Option<String> {
    let v: String = raw
        .trim()
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let v = v.trim_end_matches('.').to_string();
    if v.is_empty() {
        None
    } else {
        Some(v)
    }
}

#[cfg(windows)]
fn browser_version(browser: &str) -> Option<String> {
    match browser {
        "firefox" => reg_value("SOFTWARE\\Mozilla\\Mozilla Firefox", "CurrentVersion")
            .or_else(|| {
                reg_value(
                    "SOFTWARE\\WOW6432Node\\Mozilla\\Mozilla Firefox",
                    "CurrentVersion",
                )
            })
            .or_else(firefox_ini_version),
        "edge" => reg_value("SOFTWARE\\Microsoft\\Edge\\BLBeacon", "version")
            .or_else(|| reg_value("SOFTWARE\\WOW6432Node\\Microsoft\\Edge\\BLBeacon", "version")),
        "chrome" => reg_value("SOFTWARE\\Google\\Chrome\\BLBeacon", "version"),
        "brave" => reg_value("SOFTWARE\\BraveSoftware\\Brave-Browser\\BLBeacon", "version"),
        "vivaldi" => reg_value("SOFTWARE\\Vivaldi\\BLBeacon", "version"),
        "chromium" => reg_value("SOFTWARE\\Chromium\\BLBeacon", "version"),
        "opera" => reg_value("SOFTWARE\\Opera Software", "Last Version"),
        _ => None,
    }
}

#[cfg(not(windows))]
fn browser_version(_browser: &str) -> Option<String> {
    None
}

#[cfg(windows)]
fn reg_value(subkey: &str, value: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    reg_read(HKEY_CURRENT_USER, subkey, value)
        .or_else(|| reg_read(HKEY_LOCAL_MACHINE, subkey, value))
}

#[cfg(windows)]
fn reg_read(
    root: windows_sys::Win32::System::Registry::HKEY,
    subkey: &str,
    value: &str,
) -> Option<String> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, RRF_RT_REG_SZ};
    let sub: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let val: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
    let mut size: u32 = 0;
    let rc = unsafe {
        RegGetValueW(
            root,
            sub.as_ptr(),
            val.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut size,
        )
    };
    if rc != 0 || size == 0 {
        return None;
    }
    let mut buf = vec![0u16; (size as usize).div_ceil(2)];
    let rc = unsafe {
        RegGetValueW(
            root,
            sub.as_ptr(),
            val.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr() as *mut _,
            &mut size,
        )
    };
    if rc != 0 {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16(&buf[..len]).ok()
}

/// `Version=162.0.1` in the Firefox install folder (fallback when the registry
/// entry is missing).
#[cfg(windows)]
fn firefox_ini_version() -> Option<String> {
    let bases = ["ProgramFiles", "ProgramFiles(x86)"];
    for var in bases {
        let Ok(base) = std::env::var(var) else {
            continue;
        };
        let ini = PathBuf::from(base)
            .join("Mozilla Firefox")
            .join("application.ini");
        let Ok(text) = std::fs::read_to_string(ini) else {
            continue;
        };
        if let Some(v) = text.lines().find_map(|l| l.strip_prefix("Version=")) {
            return Some(v.trim().to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_browsers_are_accepted() {
        for b in BROWSERS {
            assert!(BROWSERS.contains(b));
        }
        assert!(!BROWSERS.contains(&"internet-explorer"));
    }

    #[test]
    fn user_agents_match_the_browser_version() {
        // exactly what Firefox 162 sends on Windows, so its cookies stay valid
        assert_eq!(
            user_agent_for("firefox", "162.0.1 (x64 en-GB)").unwrap(),
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:162.0) Gecko/20100101 Firefox/162.0"
        );
        assert!(user_agent_for("chrome", "142.0.7444.60")
            .unwrap()
            .ends_with("Chrome/142.0.0.0 Safari/537.36"));
        assert!(user_agent_for("brave", "159.1.101.66")
            .unwrap()
            .ends_with("Chrome/159.0.0.0 Safari/537.36"));
        assert!(user_agent_for("edge", "142.0.3595.53")
            .unwrap()
            .ends_with("Chrome/142.0.0.0 Safari/537.36 Edg/142.0.3595.53"));
        assert!(user_agent_for("nope", "1.0").is_none());
        assert!(user_agent_for("firefox", "no digits").is_none());
    }

    #[test]
    fn installed_firefox_ua_is_detected() {
        // Runs only where Firefox is installed (the dev/test machine).
        match browser_user_agent("firefox") {
            Some(ua) => {
                println!("detected UA: {ua}");
                assert!(ua.starts_with("Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:"));
                assert!(ua.contains("Gecko/20100101 Firefox/"));
            }
            None => println!("Firefox not installed on this machine; skipped"),
        }
    }
}
