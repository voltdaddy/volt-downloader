//! Reading video metadata + the available format list via `yt-dlp --dump-single-json`.

use crate::bin_manager::Binaries;
use crate::url_resolver;
use serde::{Deserialize, Serialize};
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormatInfo {
    pub id: String,
    pub ext: String,
    pub height: Option<u32>,
    pub width: Option<u32>,
    pub fps: Option<f64>,
    pub vcodec: Option<String>,
    pub acodec: Option<String>,
    pub filesize: Option<u64>,
    pub tbr: Option<f64>,
    pub abr: Option<f64>,
    pub language: Option<String>,
    pub format_note: Option<String>,
    pub protocol: Option<String>,
    /// "video" | "audio" | "muxed"
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleInfo {
    pub code: String,
    pub name: String,
    /// true when the track is YouTube's machine transcript (auto captions)
    pub auto: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoInfo {
    pub id: String,
    pub title: String,
    pub uploader: Option<String>,
    pub duration: Option<f64>,
    pub thumbnail: Option<String>,
    pub webpage_url: String,
    pub platform: String,
    pub view_count: Option<u64>,
    pub upload_date: Option<String>,
    pub subtitles: Vec<SubtitleInfo>,
    pub formats: Vec<FormatInfo>,
}

/// Languages worth showing in the picker. YouTube's `automatic_captions` object
/// contains every translation it can machine-generate (190+ entries), which
/// would be noise in a dropdown, so we intersect it with this list.
const SUB_LANGS: &[(&str, &str)] = &[
    ("en", "English"),
    ("bn", "Bengali"),
    ("hi", "Hindi"),
    ("ur", "Urdu"),
    ("es", "Spanish"),
    ("fr", "French"),
    ("de", "German"),
    ("pt", "Portuguese"),
    ("ru", "Russian"),
    ("ar", "Arabic"),
    ("ja", "Japanese"),
    ("ko", "Korean"),
    ("zh", "Chinese"),
    ("id", "Indonesian"),
    ("tr", "Turkish"),
    ("ta", "Tamil"),
    ("te", "Telugu"),
    ("ml", "Malayalam"),
    ("th", "Thai"),
    ("vi", "Vietnamese"),
    ("it", "Italian"),
    ("nl", "Dutch"),
    ("pl", "Polish"),
    ("uk", "Ukrainian"),
];

fn str_of(v: &serde_json::Value, key: &str) -> Option<String> {
    v.get(key).and_then(|x| x.as_str()).map(|s| s.to_string())
}

fn num_of(v: &serde_json::Value, key: &str) -> Option<f64> {
    v.get(key).and_then(|x| x.as_f64())
}

/// yt-dlp may omit `filesize` on throttled/SABR streams but still give an estimate.
fn size_of(v: &serde_json::Value) -> Option<u64> {
    v.get("filesize")
        .and_then(|x| x.as_u64())
        .or_else(|| v.get("filesize_approx").and_then(|x| x.as_u64()))
}

fn parse_format(f: &serde_json::Value) -> Option<FormatInfo> {
    let ext = str_of(f, "ext")?;
    if ext == "mhtml" {
        return None; // storyboards
    }

    // yt-dlp's JSON uses "format_id" here (the top-level "id" is the video id)
    let id = str_of(f, "format_id")
        .or_else(|| str_of(f, "id"))
        .unwrap_or_default();
    if id.is_empty() {
        return None; // storyboards and other id-less pseudo-formats
    }

    let vcodec = str_of(f, "vcodec").unwrap_or_else(|| "none".into());
    let acodec = str_of(f, "acodec").unwrap_or_else(|| "none".into());

    // HLS/DASH audio renditions often leave `acodec` empty instead of saying
    // "none", but they always advertise themselves. Trust the explicit flag so
    // an audio track never shows up in the video picker as "original file".
    let resolution = str_of(f, "resolution").unwrap_or_default().to_lowercase();
    let audio_only =
        resolution == "audio only" || str_of(f, "video_ext").as_deref() == Some("none");

    // Most non-YouTube extractors (and direct file links) leave both codec
    // fields empty. Treat that as a complete file we can download as-is;
    // calling it "audio" would hide it from the video picker.
    let no_codec_info = vcodec == "none" && acodec == "none";

    let kind = if audio_only {
        "audio"
    } else if no_codec_info || (vcodec != "none" && acodec != "none") {
        "muxed"
    } else if vcodec != "none" {
        "video"
    } else {
        "audio"
    };

    Some(FormatInfo {
        id,
        ext,
        height: num_of(f, "height").map(|h| h as u32),
        width: num_of(f, "width").map(|w| w as u32),
        fps: num_of(f, "fps"),
        vcodec: if vcodec == "none" { None } else { Some(vcodec) },
        acodec: if acodec == "none" { None } else { Some(acodec) },
        filesize: size_of(f),
        tbr: num_of(f, "tbr"),
        abr: num_of(f, "abr"),
        language: str_of(f, "language"),
        format_note: str_of(f, "format_note"),
        protocol: str_of(f, "protocol"),
        kind: kind.to_string(),
    })
}

fn lang_name(code: &str) -> Option<&'static str> {
    let base = code.split('-').next().unwrap_or(code).to_lowercase();
    SUB_LANGS
        .iter()
        .find(|(c, _)| *c == base)
        .map(|(_, name)| *name)
}

/// Human label for a caption code: "en" → English, "pt-BR" → Portuguese (BR).
fn subtitle_name(code: &str) -> String {
    match lang_name(code) {
        Some(name) => match code.split_once('-') {
            Some((_, region)) if !region.is_empty() => {
                format!("{name} ({})", region.to_uppercase())
            }
            _ => name.to_string(),
        },
        None => code.to_string(),
    }
}

fn parse_subtitles(v: &serde_json::Value) -> Vec<SubtitleInfo> {
    let manual: Vec<String> = v
        .get("subtitles")
        .and_then(|x| x.as_object())
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default();
    let auto: Vec<String> = v
        .get("automatic_captions")
        .and_then(|x| x.as_object())
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default();

    let mut out = Vec::new();

    // Manual subtitles are few and trustworthy: keep every language, even ones
    // missing from the short list above, so "Transcript" works everywhere.
    let mut manual_sorted = manual;
    manual_sorted.sort_by_key(|c| {
        let base = c.split('-').next().unwrap_or(c.as_str()).to_lowercase();
        SUB_LANGS
            .iter()
            .position(|(code, _)| *code == base.as_str())
            .unwrap_or(999)
    });
    for code in manual_sorted {
        out.push(SubtitleInfo {
            name: subtitle_name(&code),
            code,
            auto: false,
        });
    }

    // Machine captions exist for 190+ languages (YouTube translates on the
    // fly); only the useful ones, and only when no manual track covers them.
    for (base, name) in SUB_LANGS {
        if out.iter().any(|s| {
            s.code
                .split('-')
                .next()
                .unwrap_or(s.code.as_str())
                .eq_ignore_ascii_case(base)
        }) {
            continue;
        }
        if let Some(actual) = auto
            .iter()
            .find(|c| c.split('-').next().unwrap_or(c.as_str()).eq_ignore_ascii_case(base))
        {
            out.push(SubtitleInfo {
                code: actual.clone(),
                name: (*name).to_string(),
                auto: true,
            });
        }
    }
    out
}

/// Extra yt-dlp flags for sites whose default extraction path is known to fail.
///
/// TikTok's desktop webpage answers `HTTP Error 403: Forbidden` to yt-dlp's
/// plain request (and CDN URLs are signed and short-lived), so point the
/// extractor at the mobile API host — it still re-extracts fresh URLs on every run.
pub fn site_args(url: &str) -> Vec<String> {
    let lower = url.trim().to_ascii_lowercase();
    let rest = lower.split_once("://").map(|(_, r)| r).unwrap_or(&lower);
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.split('@').next().unwrap_or(host);
    let host = host.split(':').next().unwrap_or(host);
    let is_tiktok = host == "tiktok.com" || host.ends_with(".tiktok.com");
    if is_tiktok {
        vec![
            "--extractor-args".into(),
            "tiktok:api_hostname=api22-normal-c-useast2a.tiktokv.com".into(),
        ]
    } else {
        Vec::new()
    }
}

/// How long Analyze keeps retrying a transient site refusal before showing an
/// error. A TikTok WAF penalty lasts seconds to ~1 minute; during it cookie-bearing
/// requests get 403 while a fresh cookie-less request usually passes.
pub(crate) const TRANSIENT_BUDGET: std::time::Duration = std::time::Duration::from_secs(90);

struct ResolveFailure {
    msg: String,
    transient: bool,
}

pub fn resolve(bins: &Binaries, url: &str, cookies: &[String]) -> Result<VideoInfo, String> {
    let has_cookies = !cookies.is_empty();
    let mut use_cookies = has_cookies;
    let mut transient_since: Option<std::time::Instant> = None;
    let mut last_transient = String::new();
    let mut round = 0u32;

    loop {
        round += 1;
        let ck: &[String] = if use_cookies { cookies } else { &[] };
        match resolve_once(bins, url, ck) {
            Ok(info) => return Ok(info),
            Err(e) if e.transient => {
                let since = *transient_since.get_or_insert_with(std::time::Instant::now);
                last_transient = e.msg;
                let remaining = TRANSIENT_BUDGET.saturating_sub(since.elapsed());
                if remaining.is_zero() {
                    return Err(last_transient);
                }
                // Switch cookie mode first: a WAF penalty rejects cookie-bearing
                // requests while cookie-less ones pass; a login-walled page needs
                // the browser cookies back on the next round.
                if has_cookies {
                    use_cookies = !use_cookies;
                }
                let wait_ms = if round <= 1 {
                    300
                } else {
                    (round as u64 - 1).min(5) * 1000
                };
                std::thread::sleep(std::time::Duration::from_millis(wait_ms).min(remaining));
            }
            Err(e) => {
                // A cookie-less fallback can hit a login wall while the site is
                // in a penalty window; go back to cookies and keep riding it out.
                if transient_since.is_some() && has_cookies && !use_cookies {
                    use_cookies = true;
                    let since = transient_since.unwrap();
                    let remaining = TRANSIENT_BUDGET.saturating_sub(since.elapsed());
                    if remaining.is_zero() {
                        return Err(last_transient);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(1500).min(remaining));
                    continue;
                }
                return Err(e.msg);
            }
        }
    }
}

fn resolve_once(
    bins: &Binaries,
    url: &str,
    cookies: &[String],
) -> Result<VideoInfo, ResolveFailure> {
    let mut args: Vec<String> = vec![
        "--dump-single-json".into(),
        "--no-playlist".into(),
        "--no-warnings".into(),
        // titles with `·`, `’`, emoji must arrive as UTF-8, not the ANSI codepage
        "--encoding".into(),
        "utf-8".into(),
        "--ignore-errors".into(),
    ];
    args.extend(cookies.iter().cloned());
    if let Some(rt) = &bins.js_runtime {
        args.push("--js-runtimes".into());
        args.push(rt.clone());
    }
    args.extend(site_args(url));
    args.push("--".into());
    args.push(url.to_string());

    let out = Command::new(&bins.yt_dlp)
        .args(&args)
        .output()
        .map_err(|e| ResolveFailure {
            msg: format!("Could not run yt-dlp: {e}"),
            transient: false,
        })?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let last = stderr
            .lines()
            .filter(|l| l.contains("ERROR") || !l.trim().is_empty())
            .last()
            .unwrap_or("unknown error");
        return Err(ResolveFailure {
            msg: clean_error(last),
            transient: crate::job_engine::is_transient_failure(last),
        });
    }

    let v: serde_json::Value =
        serde_json::from_slice(&out.stdout).map_err(|e| ResolveFailure {
            msg: format!("Bad metadata from yt-dlp: {e}"),
            transient: false,
        })?;

    // A playlist/channel link resolves to a container, not a media item.
    if v.get("_type").and_then(|t| t.as_str()) == Some("playlist") {
        let count = v
            .get("entries")
            .and_then(|e| e.as_array())
            .map(|a| a.len())
            .unwrap_or(0);
        return Err(ResolveFailure {
            msg: format!(
                "This link is a playlist ({count} items). Bulk download comes in v1.1 — paste one video link for now."
            ),
            transient: false,
        });
    }

    let webpage_url = str_of(&v, "webpage_url")
        .or_else(|| str_of(&v, "original_url"))
        .unwrap_or_else(|| url.to_string());
    let mut formats = v
        .get("formats")
        .and_then(|f| f.as_array())
        .map(|arr| arr.iter().filter_map(parse_format).collect::<Vec<_>>())
        .unwrap_or_default();

    // Some extractors only fill the top-level fields (one direct file).
    if formats.is_empty() {
        if let Some(single) = parse_format(&v) {
            formats.push(single);
        }
    }

    if formats.is_empty() {
        return Err(ResolveFailure {
            msg: "No downloadable stream found on this page. It may need a login (set your browser in Settings → Site access) or it may be DRM-protected."
                .into(),
            transient: false,
        });
    }

    // Prefer the name of the extractor that actually handled the link
    // ("Streamable", "Wikimedia", "Generic" …) over a hostname guess.
    let platform = str_of(&v, "extractor_key")
        .or_else(|| str_of(&v, "extractor"))
        .map(|s| s.to_lowercase())
        .unwrap_or_else(|| url_resolver::detect(&webpage_url).to_string());

    Ok(VideoInfo {
        id: str_of(&v, "id").unwrap_or_default(),
        title: str_of(&v, "title").unwrap_or_else(|| "Untitled".into()),
        uploader: str_of(&v, "uploader").or_else(|| str_of(&v, "channel")),
        duration: num_of(&v, "duration"),
        thumbnail: str_of(&v, "thumbnail"),
        platform,
        view_count: v.get("view_count").and_then(|x| x.as_u64()),
        upload_date: str_of(&v, "upload_date"),
        subtitles: parse_subtitles(&v),
        webpage_url,
        formats,
    })
}

/// yt-dlp prefixes with "ERROR: " — strip it and translate the common failures
/// into something a normal person can act on.
fn clean_error(line: &str) -> String {
    let msg = line
        .trim()
        .trim_start_matches("ERROR:")
        .trim_start_matches("[generic]")
        .trim()
        .to_string();
    let low = msg.to_lowercase();

    if low.contains("drm") {
        return "This video is DRM-protected. Volt does not bypass DRM, so it cannot be downloaded."
            .into();
    }
    if low.contains("logged-in")
        || low.contains("login required")
        || low.contains("log in")
        || low.contains("sign in")
        || low.contains("cookies")
        || low.contains("private")
    {
        return format!(
            "{msg} — this site wants a login. Open Settings → Site access and pick the browser you are signed in with."
        );
    }
    if low.contains("failed to decrypt with dpapi") {
        return "This browser protects its cookies with Windows App-Bound Encryption, which yt-dlp cannot read (Chrome/Edge/Brave 127+). Use Firefox with the site logged in, or export a cookies.txt with a browser extension and load it."
            .into();
    }
    if low.contains("could not copy chrome cookie database") || low.contains("cookie database") {
        return "Windows locks the browser's cookie file while it runs. Close Edge/Chrome/Firefox completely (check the tray), then try again.".into();
    }
    if low.contains("unsupported url") {
        return format!(
            "{msg} — no extractor knows this link yet. If the video plays on the page, right-click the player, copy the video address (.mp4/.m3u8) and paste that instead."
        );
    }
    if low.contains("unable to extract") || low.contains("no video formats found") {
        return format!(
            "{msg} — the site may be hiding the stream. Open Settings → Site access and pick the browser you are signed in with, then try again."
        );
    }
    if low.contains("playlist") {
        return format!("{msg} — bulk download comes in v1.1, paste one video link.");
    }
    msg
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn bins() -> Binaries {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("binaries");
        Binaries {
            yt_dlp: dir.join("yt-dlp.exe"),
            ffmpeg_dir: None,
            js_runtime: Some("node".into()),
        }
    }

    #[test]
    fn tiktok_gets_the_mobile_api_host() {
        assert!(site_args("https://www.tiktok.com/@scout2015/video/6718335390845095173")
            .contains(&"tiktok:api_hostname=api22-normal-c-useast2a.tiktokv.com".to_string()));
        assert!(!site_args("https://vm.tiktok.com/abc/").is_empty());
        assert!(!site_args("https://www.tiktok.com").is_empty());
        // look-alike hosts and other sites must not get TikTok flags
        assert!(site_args("https://youtube.com/watch?v=x").is_empty());
        assert!(site_args("https://not-tiktok.com/@a/video/1").is_empty());
        assert!(site_args("https://tiktok.com.evil.test/x").is_empty());
        assert!(site_args("").is_empty());
    }

    #[test]
    fn friendly_errors() {
        assert!(clean_error("ERROR: Unsupported URL: https://x.test/a")
            .contains("copy the video address"));
        assert!(clean_error("ERROR: [vimeo] 1: The web client only works when logged-in")
            .contains("Site access"));
        assert!(clean_error("ERROR: [x] This video is DRM protected").contains("DRM"));
        assert!(clean_error("ERROR: [youtube] abc: Private video").contains("Site access"));
        assert!(clean_error("ERROR: Failed to decrypt with DPAPI. See ...").contains("Firefox"));
    }

    #[test]
    #[ignore = "needs network + bundled binaries"]
    fn resolves_a_real_video() {
        let info = resolve(&bins(), "https://www.youtube.com/watch?v=SC2cEk9rJjA", &[])
            .expect("resolve");

        assert!(!info.title.is_empty(), "title missing");
        assert_eq!(info.platform, "youtube");
        assert!(info.formats.len() > 10, "too few formats");

        let max_h = info.formats.iter().filter_map(|f| f.height).max().unwrap_or(0);
        assert!(max_h >= 2160, "expected 4K available, got {max_h}");

        assert!(
            info.formats.iter().any(|f| f.kind == "audio"),
            "no audio formats"
        );
        assert!(
            info.formats.iter().all(|f| f.ext != "mhtml"),
            "storyboards leaked through"
        );

        println!(
            "resolved {} formats: {} (max {}p, {} subs)",
            info.formats.len(),
            info.title,
            max_h,
            info.subtitles.len()
        );
    }
}
