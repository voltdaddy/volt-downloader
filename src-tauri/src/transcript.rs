//! Transcripts: pull one caption track with yt-dlp and turn it into timed cues.
//!
//! No new binary and no new crate: yt-dlp already knows where every site keeps
//! its captions, ffmpeg is not needed (we ask for the text formats directly),
//! and the parsing is plain Rust. A transcript for a 20-minute video costs one
//! caption request (~20-60 KB) instead of the whole video.
//!
//! The result is cached in memory per (url, language, auto) so opening the same
//! transcript twice is instant — and so a 429 from YouTube does not repeat.

use crate::bin_manager::Binaries;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cue {
    /// seconds from the start of the video
    pub start: f64,
    pub end: f64,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Transcript {
    pub lang: String,
    pub auto: bool,
    pub cues: Vec<Cue>,
    /// cues joined with newlines: what the modal shows and the .txt contains
    pub text: String,
    pub words: usize,
    pub chars: usize,
}

fn cache() -> &'static Mutex<HashMap<String, Transcript>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Transcript>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn cache_key(url: &str, lang: &str, auto: bool) -> String {
    format!("{url}|{lang}|{auto}")
}

fn cached(url: &str, lang: &str, auto: bool) -> Option<Transcript> {
    cache()
        .lock()
        .ok()
        .and_then(|c| c.get(&cache_key(url, lang, auto)).cloned())
}

/// Removes the temp folder even when parsing fails halfway.
struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn temp_dir() -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("volt-sub-{nanos}"))
}

pub fn fetch(
    bins: &Binaries,
    cookies: &[String],
    url: &str,
    lang: &str,
    auto: bool,
) -> Result<Transcript, String> {
    let lang = lang.trim();
    if lang.is_empty() {
        return Err("Pick a caption language first.".into());
    }
    if let Some(hit) = cached(url, lang, auto) {
        return Ok(hit);
    }

    let dir = temp_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create temp folder: {e}"))?;
    let _guard = TempDir(dir.clone());

    let mut args: Vec<String> = vec![
        "--skip-download".into(),
        "--no-playlist".into(),
        "--no-warnings".into(),
        "--encoding".into(),
        "utf-8".into(),
        if auto {
            "--write-auto-subs".into()
        } else {
            "--write-subs".into()
        },
        "--sub-langs".into(),
        lang.to_string(),
        // json3 is YouTube's cleanest machine format (one event per phrase,
        // explicit line breaks); vtt is the safe fallback everywhere else.
        "--sub-format".into(),
        "json3/vtt/best".into(),
        "-P".into(),
        dir.display().to_string(),
        "-o".into(),
        "%(id)s.%(ext)s".into(),
    ];
    args.extend(cookies.iter().cloned());
    if let Some(rt) = &bins.js_runtime {
        args.push("--js-runtimes".into());
        args.push(rt.clone());
    }
    args.extend(crate::ytdlp::site_args(url));
    args.push("--".into());
    args.push(url.to_string());

    let out = Command::new(&bins.yt_dlp)
        .args(&args)
        .output()
        .map_err(|e| format!("Could not run yt-dlp: {e}"))?;

    let file = best_file(&dir);
    let Some(file) = file else {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(friendly(&stderr, lang));
    };

    let raw = std::fs::read_to_string(&file)
        .map_err(|e| format!("Cannot read the caption file: {e}"))?;

    let mut cues = if file.extension().and_then(|e| e.to_str()) == Some("json3") {
        parse_json3(&raw)?
    } else {
        parse_vtt(&raw)
    };
    cues.retain(|c| !c.text.trim().is_empty());
    if cues.is_empty() {
        return Err(format!(
            "The caption file for \"{lang}\" is empty — the author may have only uploaded a label, not text."
        ));
    }

    let text = to_txt(&cues);
    let words = text.split_whitespace().count();
    let chars = text.chars().count();
    let transcript = Transcript {
        lang: lang.to_string(),
        auto,
        cues,
        text,
        words,
        chars,
    };

    if let Ok(mut c) = cache().lock() {
        // keep the map small; transcripts are text, but 120 * 200 KB adds up
        if c.len() > 40 {
            c.clear();
        }
        c.insert(cache_key(url, lang, auto), transcript.clone());
    }
    Ok(transcript)
}

fn friendly(stderr: &str, lang: &str) -> String {
    let low = stderr.to_lowercase();
    if low.contains("429") || low.contains("too many requests") {
        return "YouTube is throttling caption requests right now (HTTP 429). Wait a minute, then press Retry.".into();
    }
    if low.contains("could not copy chrome cookie database") || low.contains("cookie database") {
        return "Windows locks the browser's cookie file while it runs. Close Edge/Chrome/Firefox completely, then try again."
            .into();
    }
    if low.contains("no subtitles") || low.contains("requested format is not available") {
        return format!("This video has no captions in \"{lang}\". Pick another language or another video.");
    }
    if low.contains("unsupported url") {
        return "This page has no captions Volt can read. Try a YouTube link, or a site that publishes subtitles.".into();
    }
    let last = stderr
        .lines()
        .filter(|l| l.contains("ERROR"))
        .last()
        .unwrap_or("No caption file was produced.");
    last.trim().trim_start_matches("ERROR:").trim().to_string()
}

fn best_file(dir: &PathBuf) -> Option<PathBuf> {
    let mut best: Option<(u8, PathBuf)> = None;
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        let rank = match ext.as_str() {
            "json3" => 0u8,
            "vtt" => 1,
            "srt" => 2,
            _ => continue,
        };
        if best.as_ref().map(|(r, _)| rank < *r).unwrap_or(true) {
            best = Some((rank, path));
        }
    }
    best.map(|(_, p)| p)
}

/* ------------------------------------------------------------------ */
/* parsing                                                             */
/* ------------------------------------------------------------------ */

fn parse_json3(raw: &str) -> Result<Vec<Cue>, String> {
    let v: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| format!("Bad caption JSON: {e}"))?;
    let Some(events) = v.get("events").and_then(|e| e.as_array()) else {
        return Ok(Vec::new());
    };

    let mut cues: Vec<Cue> = Vec::with_capacity(events.len());
    for ev in events {
        let start = ev
            .get("tStartMs")
            .and_then(|x| x.as_f64())
            .unwrap_or(0.0)
            / 1000.0;
        let dur = ev
            .get("dDurationMs")
            .and_then(|x| x.as_f64())
            .unwrap_or(0.0)
            / 1000.0;

        let mut line = String::new();
        if let Some(segs) = ev.get("segs").and_then(|s| s.as_array()) {
            for seg in segs {
                if let Some(u) = seg.get("utf8").and_then(|u| u.as_str()) {
                    line.push_str(u);
                }
            }
        }
        let text = clean_line(&line);
        if text.is_empty() {
            continue;
        }
        cues.push(Cue {
            start,
            end: start + dur.max(0.8),
            text,
        });
    }
    Ok(compact(cues))
}

fn parse_vtt(raw: &str) -> Vec<Cue> {
    let mut cues: Vec<Cue> = Vec::new();
    let mut current: Option<(f64, f64, Vec<String>)> = None;

    for line in raw.lines() {
        let line = line.trim_end();
        if line.contains("-->") {
            if let Some((s, e, lines)) = current.take() {
                push_vtt_cue(&mut cues, s, e, &lines);
            }
            if let Some((s, e)) = parse_ts_line(line) {
                current = Some((s, e, Vec::new()));
            }
        } else if line.trim().is_empty() {
            if let Some((s, e, lines)) = current.take() {
                push_vtt_cue(&mut cues, s, e, &lines);
            }
        } else if current.is_some() {
            if let Some((_, _, lines)) = current.as_mut() {
                lines.push(line.to_string());
            }
        }
    }
    if let Some((s, e, lines)) = current.take() {
        push_vtt_cue(&mut cues, s, e, &lines);
    }
    compact(cues)
}

fn push_vtt_cue(out: &mut Vec<Cue>, start: f64, end: f64, lines: &[String]) {
    let text = clean_line(&lines.join(" "));
    if text.is_empty() {
        return;
    }
    out.push(Cue {
        start,
        end: end.max(start + 0.4),
        text,
    });
}

fn parse_ts_line(line: &str) -> Option<(f64, f64)> {
    let (left, right) = line.split_once("-->")?;
    let end = right.split_whitespace().next()?;
    Some((ts_to_secs(left)?, ts_to_secs(end)?))
}

fn ts_to_secs(s: &str) -> Option<f64> {
    let s = s.trim().replace(',', ".");
    let parts: Vec<&str> = s.split(':').collect();
    let (h, m, sec) = match parts.len() {
        3 => (
            parts[0].parse::<f64>().ok()?,
            parts[1].parse::<f64>().ok()?,
            parts[2].parse::<f64>().ok()?,
        ),
        2 => (
            0.0,
            parts[0].parse::<f64>().ok()?,
            parts[1].parse::<f64>().ok()?,
        ),
        _ => return None,
    };
    Some(h * 3600.0 + m * 60.0 + sec)
}

/// Removes markup and decodes the entities YouTube puts in captions.
fn clean_line(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '<' => {
                // drop <c>, </c>, <00:00:01.000> and friends
                for n in chars.by_ref() {
                    if n == '>' {
                        break;
                    }
                }
            }
            '{' => {
                // drop karaoke timings {\\an8} ... {/...}
                for n in chars.by_ref() {
                    if n == '}' {
                        break;
                    }
                }
            }
            _ => out.push(c),
        }
    }
    let out = out
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ");
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// YouTube's automatic captions are rolling: every event repeats the line that
/// came before it and appends a word. Downloading that raw gives the same
/// sentence five times, so collapse the rolling overlaps into one line.
fn compact(cues: Vec<Cue>) -> Vec<Cue> {
    let mut out: Vec<Cue> = Vec::with_capacity(cues.len());
    for cue in cues {
        let text = cue.text.trim().to_string();
        if text.is_empty() {
            continue;
        }
        if let Some(last) = out.last_mut() {
            if text == last.text {
                last.end = last.end.max(cue.end);
                continue;
            }
            if text.starts_with(last.text.as_str()) {
                // "hello" -> "hello world": same sentence growing
                let added = text.len() - last.text.len();
                if added <= 80 {
                    last.text = text;
                    last.end = cue.end;
                    continue;
                }
            }
            if last.text.starts_with(&text) || last.text.contains(&text) {
                last.end = last.end.max(cue.end);
                continue;
            }
        }
        out.push(cue);
    }
    out
}

pub fn to_txt(cues: &[Cue]) -> String {
    cues.iter()
        .map(|c| c.text.trim())
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn fmt_ts(t: f64) -> String {
    let ms = (t.max(0.0) * 1000.0).round() as u64;
    let h = ms / 3_600_000;
    let m = (ms / 60_000) % 60;
    let s = (ms / 1000) % 60;
    let milli = ms % 1000;
    format!("{h:02}:{m:02}:{s:02},{milli:03}")
}

pub fn to_srt(cues: &[Cue]) -> String {
    let mut out = String::with_capacity(cues.len() * 80);
    for (i, cue) in cues.iter().enumerate() {
        out.push_str(&format!(
            "{}\n{} --> {}\n{}\n\n",
            i + 1,
            fmt_ts(cue.start),
            fmt_ts(cue.end),
            cue.text
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vtt_cues_are_parsed_and_deduplicated() {
        let raw = "WEBVTT\n\n00:00:01.000 --> 00:00:02.500\nhello <c>world</c>\n\n\
                   00:00:02.500 --> 00:00:04.000\nhello world\n\n\
                   00:00:04.000 --> 00:00:06.000\nnext line\n";
        let cues = parse_vtt(raw);
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[0].text, "hello world");
        assert!((cues[0].start - 1.0).abs() < 0.01);
        assert_eq!(cues[1].text, "next line");
    }

    #[test]
    fn json3_rolling_captions_collapse() {
        let raw = r#"{"events":[
            {"tStartMs":0,"dDurationMs":1200,"segs":[{"utf8":"we are"}]},
            {"tStartMs":1200,"dDurationMs":1200,"segs":[{"utf8":"we are going"}]},
            {"tStartMs":2400,"dDurationMs":1200,"segs":[{"utf8":"we are going home"}]},
            {"tStartMs":4000,"dDurationMs":1200,"segs":[{"utf8":"right now"}]}
        ]}"#;
        let cues = parse_json3(raw).unwrap();
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[0].text, "we are going home");
        assert_eq!(cues[1].text, "right now");
    }

    #[test]
    fn srt_round_trip_has_timestamps() {
        let cues = vec![
            Cue {
                start: 1.5,
                end: 3.0,
                text: "first".into(),
            },
            Cue {
                start: 3661.25,
                end: 3662.0,
                text: "second".into(),
            },
        ];
        let srt = to_srt(&cues);
        assert!(srt.starts_with("1\n00:00:01,500 --> 00:00:03,000\nfirst\n"));
        assert!(srt.contains("2\n01:01:01,250 --> 01:01:02,000\nsecond\n"));
        assert_eq!(to_txt(&cues), "first\nsecond");
    }

    #[test]
    fn entities_and_markup_are_cleaned() {
        assert_eq!(clean_line("Tom &amp; Jerry &lt;3"), "Tom & Jerry <3");
        assert_eq!(clean_line("  hello   <b>there</b> "), "hello there");
    }

    #[test]
    #[ignore = "needs network + bundled yt-dlp"]
    fn fetches_a_real_transcript() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let bins = crate::bin_manager::Binaries {
            yt_dlp: root.join("binaries").join("yt-dlp.exe"),
            ffmpeg_dir: None,
            js_runtime: Some("node".into()),
        };
        let t = fetch(
            &bins,
            &[],
            "https://www.youtube.com/watch?v=8jPQjjsBbIc",
            "en",
            false,
        )
        .expect("transcript");
        assert!(t.words > 500, "words = {}", t.words);
        assert!(t.cues.len() > 50, "cues = {}", t.cues.len());
        assert!(t.text.contains("broke into my own house"));
        // second call must be served from the cache
        let again = fetch(&bins, &[], "https://www.youtube.com/watch?v=8jPQjjsBbIc", "en", false)
            .expect("cached");
        assert_eq!(again.cues.len(), t.cues.len());
    }
}
