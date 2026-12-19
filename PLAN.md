# Volt Downloader — Build Plan (v1)

**App name:** Volt Downloader
**Status:** Planning locked. Build starts at M0.
**Target:** Windows desktop app — Tauri 2 + Rust core. `Volt Downloader.exe` / `.msi` (~45 MB). Light + dark UI. English only.
**Scope v1:** single video / short / reel, format + resolution picker, audio-only (MP3/WAV/M4A), download queue. Playlist/channel = v1.1.

---

## 1. The "super fast" question — Rust / C / C++?

Short answer: **language choice does not make downloads faster.** Download speed is decided by
(a) how many parallel TCP connections you open, (b) YouTube's per-connection throttle, (c) your ISP.
A downloader written in C does not move bytes faster than one written in JS — it just uses less RAM.

Where the time actually goes on a 10-minute 1080p video (~150 MB):

| Step | Share of time | Who does it best |
|---|---|---|
| Resolving URL → stream URLs (metadata) | ~2–4 s, fixed | **yt-dlp** (only thing that stays working) |
| Moving the bytes over the network | **85–95 %** | many parallel connections (aria2c / native) |
| Merging video+audio (remux, no re-encode) | 1–3 s | **ffmpeg** (`-c copy`) |
| Audio extract → MP3/WAV | 2–8 s | **ffmpeg** |
| UI/queue overhead | ~0 | irrelevant |

So the speed lever is **architecture**, not the language. And the two components that actually
do the heavy lifting are *already* godfather-tier: `aria2c` is **C++**, `ffmpeg` is **C**.

### What we do instead
- **Tauri 2 + Rust core** → app orchestration, queue, progress parsing, file ops, IPC/events.
  ~9 MB exe, ~70 MB RAM, ~0.4 s cold start. Uses the OS WebView2 (already on Windows 10/11) instead of
  shipping a whole Chromium — that is where the size/RAM win comes from.
- **yt-dlp** → the "brain" only: URL parsing + stream URL extraction. Its job is I/O-light.
  Rewriting this in Rust/C++ is the one thing we must NOT do — YouTube changes weekly and yt-dlp is
  the only project keeping up (PO tokens, SABR, signature ciphers). Every "fast" alternative dies in months.
- **aria2c (C++)** → the "muscle": 16 segmented connections per file, direct-to-disk streaming.
- **ffmpeg (C)** → remux / merge / audio extract. Never re-encode video unless the user forces it.

> **Verdict:** the *speed* comes from yt-dlp + aria2c + ffmpeg (all compiled C/C++).
> The shell language buys *size and memory*, not throughput — but those we care about, so Rust it is.
> **M0 measured: we are already at the ISP ceiling.** See 1.5 — the "3×–8×" assumption did **not** hold
> on this connection, and the plan below is corrected accordingly.

### 1.5 M0 measured results (real numbers, `SC2cEk9rJjA`, 720p60 AV1 + Opus = 166 MB)

| Run | Transport | Download time | Avg | Verdict |
|---|---|---|---|---|
| `base` | yt-dlp native, **1 connection** | 21 s + 2 s = **23 s** | **7.23 MiB/s** (58 Mbps) | ✅ fastest |
| `fast` | aria2c **16 connections** + 10 MB ranged chunks | 23 s + 10 s = **33 s** | **5.04 MiB/s** (40 Mbps) | ❌ **1.43× slower** |

Same test at 4K scale (`401` = 2160p60 AV1, **1.25 GiB**) — adds 226 s of sustained transfer,
where YouTube's throttle pattern actually has time to show up:

| Run | Transport | Download time | Avg | Verdict |
|---|---|---|---|---|
| `base` | yt-dlp native, **1 connection** | **3:46** | **5.66 MiB/s** (45 Mbps) | ✅ fastest |
| `fast` | aria2c **16 connections** | 3:56 | **5.41 MiB/s** (43 Mbps) | ❌ still slower |

The 4K log shows the throttle clearly: speed swings 8–12 MiB/s → 0.1–2 MiB/s → back up, over and over.
Longer download = more time spent in the throttled valleys, which is why 4K averages 5.66 vs 720p's 7.23.
**16 connections did not recover one bit of it** — YouTube throttles the *account/stream*, not the socket.

Independent ceiling checks on the same machine:

| Test | Result |
|---|---|
| Cloudflare 50 MB, 1 connection | 4.50 MiB/s (36 Mbps) |
| Cloudflare 4 × 25 MB in parallel | **6.48 MiB/s aggregate (52 Mbps)** ← link ceiling |

**What this means (important correction to the plan):**
1. The **ISP link (~50–60 Mbps) is the bottleneck**, not YouTube. A single yt-dlp connection already
   saturates it (7.06 MiB/s vs 6.48 MiB/s aggregate ceiling). More connections cannot help.
2. YouTube throttles the **stream**, not the socket — at 4K scale the speed visibly swings 8–12 → 0.1–2
   MiB/s, and 16 connections rode the exact same curve (5.41 vs 5.66 MiB/s). aria2 is a **liability by default**.
3. So aria2 stays in the codebase but as an **adaptive fallback**, not the default:
   run yt-dlp native → watch throughput for ~5 s → if it sits under ~1.5 MiB/s (hard-throttled ISP),
   retry with aria2 16-conn. On a healthy link we never pay the aria2 tax.
   *(Measured: the honest expectation for that fallback is "recovers to the link ceiling", not "3–8×".)*
4. **Where the real speed is won now** (all still valid):
   - never re-encode (remux only) — saves *minutes* per file, not milliseconds
   - fetch video + audio **in parallel** instead of sequentially — removes the audio leg entirely
     (~9 % of bytes → ~2 s on a 3 min video, and it scales with length)
   - skip thumbnails/subs unless requested
   - for HLS/`m3u8` sources, `--concurrent-fragments` does help; for DASH `https` it does nothing

### Why Tauri (Rust), not Electron
| Metric | Electron | **Tauri (Rust)** | Who wins |
|---|---|---|---|
| **Download speed** | identical | identical | tie — the sidecars do the work |
| Installer size | ~130 MB | **~45 MB** | **Tauri (3× smaller)** |
| RAM idle / while downloading | ~200 MB | **~70 MB** | **Tauri** |
| Cold start | ~1.5 s | **~0.4 s** | Tauri |
| Toolchain needed | Node ✅ already | Rust + MSVC ~2 GB (one-time) | Electron |
| Build time | instant | 2–10 min | Electron |

We pay the one-time toolchain cost to ship a 45 MB app that sits at 70 MB RAM instead of 200 MB.
That is the trade we chose. Download speed is unaffected either way.

### Upgrade path (optional, later)
Once the pipeline is stable we can swap `aria2c` for a **native Rust multi-connection fetcher**
(tokio + reqwest, N ranged GETs → preallocated file, ordered writes). Same URL contract from yt-dlp,
so it's a drop-in — and it removes one external binary while giving us per-connection retry and
adaptive connection count. Not needed for v1.

---

## 2. Architecture

```
┌──────────────────────────────────────────────────────────────┐
│  RENDERER — React + TypeScript + Tailwind (Tauri WebView2)    │
│  paste bar · format picker · queue · settings · history       │
│  light/dark theme                                             │
└───────────────────────────┬──────────────────────────────────┘
                            │ Tauri commands + events (typed IPC)
┌───────────────────────────▼──────────────────────────────────┐
│  RUST CORE                                                    │
│  ├─ url_resolver.rs   detect YouTube/Facebook, normalize URL  │
│  ├─ ytdlp.rs          `--dump-single-json` → typed metadata   │
│  ├─ job_engine.rs     queue, workers, state machine, resume   │
│  ├─ fetcher.rs        aria2c wrapper → parse progress lines   │
│  ├─ media.rs          ffmpeg merge / remux / extract          │
│  ├─ settings.rs       JSON config, download dir, concurrency  │
│  └─ bin_manager.rs    sidecar discovery + yt-dlp update       │
└───────────────────────────┬──────────────────────────────────┘
                            │ spawn (sidecars, no shell)
        ┌───────────────────┼────────────────────┐
        ▼                   ▼                    ▼
   yt-dlp.exe           aria2c.exe           ffmpeg.exe
   (metadata)           (transfer)           (merge/extract)
```

Everything is local. No server, no upload, no account. Network = only to the video host.

---

## 3. Tech stack (locked decisions)

| Layer | Choice | Why |
|---|---|---|
| Shell | **Tauri 2** | 9 MB exe, 70 MB RAM, Rust core, sidecar support built-in |
| Frontend | React + TS + Vite + Tailwind | fast to build this UI; light/dark theming |
| Core | Rust (tokio, serde) | process control, queue, precise progress parsing |
| Metadata | yt-dlp (bundled, update button) | only maintained YouTube/FB extractor |
| JS runtime | **required by yt-dlp now** (deno or node) | see 3.5 — YouTube extraction needs it |
| Transfer | aria2c (bundled) | 16-connection segmented download, C++ |
| Media | ffmpeg + ffprobe (bundled, static build) | remux/merge/extract, C |
| Storage | JSON config + SQLite (history) | zero setup |
| Packaging | Tauri bundler → NSIS `.exe` + `.msi` | normal Windows install, small |

All 3 sidecars shipped inside the app (`bundle.resources`) → user installs nothing, no PATH juggling.
Installer size: **~45 MB** (Tauri shell ~3 MB, app ~5 MB, ffmpeg static ~25 MB, yt-dlp + aria2 ~12 MB).

### 3.5 Findings from the live spike (measured, not guessed)

Everything below came out of actually running the binaries against a real video
(`SC2cEk9rJjA`), and it changes the design in places:

| # | Finding | Consequence |
|---|---|---|
| 1 | **yt-dlp now needs a JavaScript runtime.** yt-dlp `2026.12.12` fails extraction with `No supported JavaScript runtime could be found` (EJS/PO-token challenge). Only `deno` is enabled by default. | We must add `--js-runtimes node` (works today, Node 26 installed) or ship a runtime. **Packaging decision needed — see below.** |
| 2 | A machine can already have ffmpeg. This one has **Gyan FFmpeg 9.1 full_build** via winget — `ffmpeg.exe` **220 MB**, `ffprobe.exe` **220 MB**, on PATH. | Dev: just use PATH, no download. Ship: **do not** bundle the full build — use `essentials-shared` (~15 MB exe + ~20 MB DLLs) or drop `ffprobe` entirely (yt-dlp already gives us all metadata). |
| 3 | Video has **20 dubbed audio languages** → 60 audio format rows + 60 `m3u8` rows. | Format picker must group by language (already added to 4.2). |
| 4 | YouTube also exposes `m3u8`/HLS variants, sizes prefixed `~`, tagged `Untested`. | Hide by default; DASH `https` rows are the trustworthy ones. |
| 5 | Choosing `398+251-20` (AV1 video + Opus audio) merges to **`.webm`** by default. | `--merge-output-format` must always be passed explicitly (mp4/mkv) or the extension surprises the user. |

**Open packaging decision — the JS runtime.** Options:

| Option | Installer cost | Works out of the box |
|---|---|---|
| Bundle `deno.exe` | +~35 MB | ✅ always |
| Use system `node` if present, else fall back to a `tv`/`android` player client | 0 | ⚠️ depends on machine + YouTube's mood |
| Force `--extractor-args youtube:player_client=tv` and never run JS | 0 | ❌ fragile, loses formats |

Recommendation: build with `node` detection first (free), and if testing shows failures on real
videos, bundle deno and accept a ~80 MB installer. Decide at M2 when the extractor is under daily use.

---

## 4. Feature spec

### 4.1 URL intake
- Paste any of: `youtube.com/watch?v=`, `youtu.be/`, `youtube.com/shorts/`, `youtube.com/live/`,
  `m.youtube.com`, `facebook.com/watch`, `fb.watch/`, `facebook.com/reel/`, `facebook.com/*/videos/`.
- Auto-detect platform → show badge. Live clipboard monitor (toggle in settings).
- Normalize → strip tracking params, resolve `fb.watch` redirects.
- Multi-URL paste → each URL becomes a queue item (v1.1 for playlists).

### 4.2 Format picker (YouTube) — the "multiple version" requirement
Video table (one row per available stream):

| Column | Notes |
|---|---|
| Resolution | 144p → 4320p (8K), whatever the video actually has |
| FPS | 24/25/30/48/50/60, HDR flag |
| Codec | `avc1` (H.264), `vp9`, `av01` (AV1) |
| Container | MP4 / WEBM / MKV |
| Audio track | included (muxed) or "video only" |
| Size | exact bytes (from yt-dlp) or estimate |
| Bitrate | kbps |

- Grouped/collapsed by resolution; "show video-only streams" toggle.
- **Presets row:** `Best (max)`, `1080p MP4`, `720p MP4`, `4K MP4`, `Smallest`, `MP3 320`.
- **Multi-select** → each selected format becomes its own job (this is "multiple versions at once").
- Compatibility warning: AV1/VP9 in MP4 won't play in old players → suggest MKV or H.264.

> **Real-world finding (tested on `SC2cEk9rJjA`)** — multi-language videos explode the audio list:
> that video exposes **60 audio rows** (20 languages × 3 bitrates: 139/140/251 with IDs `140-0`…`140-20`)
> plus 60 `m3u8` audio rows. The UI must:
> 1. **Group audio by language**, default to the original track (`-20` / `default` flag), show a language dropdown.
> 2. **Hide `m3u8`/HLS rows by default** — they only carry an estimated size and are tagged `Untested`;
>    DASH `https` rows are the reliable ones.
> 3. Never dump 120 raw rows into a table — collapse to `Language ▸ Bitrate`.

Audio table:
`M4A (AAC, copy — instant, no re-encode)`, `Opus (webm)`, `MP3 320 / V0 / 192 / 128`, `WAV`, `FLAC`.
Show "no quality loss" badge on copy modes.

### 4.3 Download options (per job)
- Output dir (default + per-job override) · open folder on finish.
- Container: MP4 / MKV / WEBM · remux-only (default) vs re-encode (NVENC/QSV/AMF/x264).
- Audio extract: MP3 (bitrate) / WAV / FLAC / M4A copy.
- Embed thumbnail · embed metadata (title/artist/date) · embed subtitles (or sidecar `.srt`).
- Filename template: `{uploader} - {title} [{id}] [{height}p]`.
- Subtitles: manual + auto-generated, language multi-select.
- *(Trim / start–end: **deferred to v1.1**, not in v1.)*

### 4.4 Facebook specifics (be honest in UI)
- yt-dlp FB extractor → usually **SD + HD progressive MP4 only**, max 1080p (often 720p).
- No separate audio stream → MP3/WAV works, but it's a re-encode from the muxed AAC.
- Public videos + reels work. Private / age-gated / "login required" → cookies needed.
- UI text: "Facebook dey shudhu 1–2 ta quality (SD/HD). YouTube er moto 4K option thakbe na."

### 4.5 Queue
- Jobs run N-at-a-time (default 3, configurable 1–8).
- Per job: thumbnail, title, status, % , speed (MB/s), ETA, connections used, phase
  (`queued → resolving → downloading video ‖ audio → merging → converting → done`).
- Controls: pause all / resume all, cancel, retry, remove, reorder, priority.
- Persist queue across app restart; resume `.part` files after crash.
- History tab: SQLite, searchable, re-download button.

### 4.6 Settings
Download dir · temp dir · max concurrent downloads · connections per download (1–16) ·
default preset per platform · cookies source (none / Chrome / Edge / Firefox / Brave or cookies.txt) ·
manual **"Update yt-dlp"** button (shows current version + last updated; no auto-update in v1) ·
hardware encoder · proxy · clipboard watch ·
**Theme: Light / Dark / Follow system** (instant switch, no restart, persisted).
All UI strings English, standard wording.

---

## 5. Speed engineering checklist (concrete)

These are ordered by measured impact (M0 data in 1.5), not by folklore:

**Tier 1 — real, large wins**
1. **Never re-encode by default.** `-c copy` remux only. Remux = ~1 s; a transcode = minutes and
   burns CPU for zero quality gain. Re-encode stays an explicit, warned checkbox.
2. **Video + audio in parallel**, then merge. yt-dlp does them sequentially — we fire both and treat
   the pair as one job. Removes the whole audio leg (~9 % of bytes, scales with video length).
3. **Do not download what nobody asked for** — thumbnails, subtitles, storyboards, metadata JSON.
   On a 15–20 s job those add real seconds.
4. **Stream straight to the final disk**, temp on the same volume, no post-copy.

**Tier 2 — conditional wins (only when the network misbehaves)**
5. **Adaptive transport**: start with yt-dlp native. Sample throughput for ~5 s; if it stays
   **< 1.5 MiB/s**, retry with **aria2c `-x16 -s16 -k1M`**. On a healthy link aria2 is *slower*
   (measured 1.43× slower here) — it is a fallback, never the default.
6. **`--concurrent-fragments 8–16`** — helps **HLS/`m3u8`** sources only. For DASH `https`
   (normal YouTube 1440p and below) it does nothing; don't pretend otherwise.
7. **`--http-chunk-size 10M` / `--throttled-rate 100K`** — ranged requests + throttle detection,
   same fallback bucket as aria2.
8. **Connection auto-tune** only inside the fallback: 8 → 16 while throughput climbs, back off on 403.

**Tier 0 — hygiene**
9. `.part` files kept, so resume is free after a crash.
10. Keep yt-dlp current — a stale build silently loses formats. Manual "Update yt-dlp" button +
    a non-blocking "update available" banner.
11. No artificial speed cap; no buffering the whole file in RAM.
12. Surface the real number in the UI (`7.1 MB/s`) so users stop believing the app is slow when
    the link is the limit.

> **Measured reality:** 1080p/720p downloads here run at **~7 MiB/s = 58 Mbps**, which is the ISP
> ceiling (4-connection aggregate: 6.48 MiB/s). No downloader can beat that. So on this machine
> "super fast" means *no wasted work* (no re-encode, no sequential legs, no extra requests) —
> not "more connections".

---

## 6. Format → yt-dlp selector mapping

| UI choice | Format selector |
|---|---|
| Best | `bv*+ba/b` |
| 1080p MP4 (H.264) | `bv*[height<=1080][vcodec^=avc1]+ba[acodec^=mp4a]/bv*[height<=1080]+ba/b[height<=1080]` |
| 4K anything | `bv*[height<=2160]+ba/b[height<=2160]` |
| Specific row | explicit `format_id` from the picker (`137+140`) |
| Video only | that `format_id` alone |
| M4A copy | `ba[ext=m4a]/ba` + `-x -f m4a --audio-quality 0` (no re-encode) |
| MP3 320 | `-x --audio-format mp3 --audio-quality 320K` |
| WAV | `-x --audio-format wav` |
| Container MP4 | `--merge-output-format mp4 --remux-video mp4` |

---

## 7. Job state machine

```
queued ──► resolving ──► downloading ──► merging ──► converting ──► done
             │               │               │            │
             └──────────────►│◄── paused ◄───┘            │
                             │                            │
                             └────────► failed ◄──────────┘   (retry → queued)
```
Each state emits a typed event to the UI: `{id, state, pct, speed, eta, bytes, phase, connections}`.
Progress for the download phase is a weighted blend of video + audio progress (by byte size),
so the bar doesn't jump backwards after the audio finishes early.

---

## 8. Project structure

```
D:\Video downloader\
├─ PLAN.md
├─ package.json
├─ src-tauri\
│  ├─ src\
│  │  ├─ lib.rs             tauri setup, commands, window
│  │  ├─ url_resolver.rs
│  │  ├─ ytdlp.rs           spawn + JSON parse + format mapping
│  │  ├─ job_engine.rs      queue, workers, state machine
│  │  ├─ transcript.rs      captions: fetch, json3/VTT parse, txt/srt
│  │  ├─ updater.rs         yt-dlp update via WinHTTP (no HTTP crate)
│  │  ├─ clipboard.rs       Win32 clipboard (read + write)
│  │  ├─ bin_manager.rs     sidecar paths (appdata first), default folder
│  │  └─ settings.rs
│  ├─ binaries\             yt-dlp.exe, ffmpeg.exe, deno.exe (fetched, not committed)
│  ├─ icons\
│  ├─ tauri.conf.json
│  └─ Cargo.toml
├─ src\                     React renderer
│  ├─ components\  Sidebar, PreviewCard, TranscriptModal, JobRow, Icon, …
│  ├─ pages\  Pages.tsx (Queue, Finished, Settings)
│  └─ lib\  types.ts, format.ts
└─ scripts\
   └─ fetch-binaries.ps1    downloads yt-dlp / ffmpeg / deno into src-tauri\binaries
```

---

## 9. Milestones

| # | Deliverable | Done when |
|---|---|---|
| **M0** ✅ | Speed spike — **done** | 720p: base **7.23** vs aria2 **5.04** MiB/s. 4K (1.25 GiB): **5.66** vs **5.41**. Link ceiling 6.48. **aria2 never wins → fallback only.** See 1.5 |
| **M1** ✅ | Rust core: resolve + download + merge — **done** | Verified on `SC2cEk9rJjA`: 195 formats parsed, 144p job merged to MP4, MP3 extracted (200 kbps), AV1+Opus → mp4 remux OK |
| **M2** 🚧 | UI: paste → picker → download | **Done, in review:** dark/light flat UI, language-grouped audio, sequential queue, live progress (throttled), 720p e2e 164 MB landed on disk |
| **M3** 🔄 | Universal sources + audio (MP3/WAV) + queue | **Universal sources done** (section 16): Streamable, direct files, HLS with separate audio, TikTok, Wikimedia, archive.org all verified end-to-end. Remaining: Facebook reel re-check, playlist/channel bulk (v1.1) |
| **M4** ✅ | Settings, history, resume, cancel, **light/dark theme** | **Done:** pause keeps `.part`, crash → Interrupted → Resume, cancel deletes `.part`, queue persisted to `queue.json`, theme toggle instant |
| **M4.5** ✅ | Transcripts (YouTube and any site with captions) | **Done:** memoized in-memory cache, modal with copy + .txt/.srt, works from a link and from any Finished row (source URL), 2,232-word TED transcript saved in 4.7 s cold / 0 s warm. See 17 |
| **M5** 🔄 | Package NSIS installer, sidecars, yt-dlp update button | **In progress:** per-user NSIS, bundled yt-dlp + ffmpeg + deno, WinHTTP updater, strict CSP. See 18 |
| **M6** | Git repo + first push | `.gitignore`ed binaries, README, tagged `v0.1.0` on GitHub |

Rough effort: M0 ½ day · M1 1–2 days · M2 2–3 days · M3 1–2 days · M4 1 day · M5 ½ day · M6 1 hr.

**Order of work:** build → test locally → then `git init` + push. No auto-updater feed in v1, so no
release hosting needed yet.

**Prerequisites:** `rustup` + MSVC C++ workload. **Status checked on this machine:**
- ✅ Visual Studio 2022 Build Tools already installed — MSVC 14.44.35207 + Windows SDK 10.0.22621
- ✅ `winget` available (v1.30)
- ❌ `rustc` / `cargo` missing → install via `winget install Rustlang.Rustup` (~250 MB, not 2 GB)
- ✅ Node 26 + npm 11 (frontend build only)

---

## 10. Risks & mitigations

| Risk | Impact | Mitigation |
|---|---|---|
| YouTube "Sign in to confirm you're not a bot" | blocks downloads | cookies-from-browser setting; clear error message with 1-click "use my Chrome cookies" |
| PO token / SABR formats disappearing | missing high res | "Update yt-dlp" button + update-available banner; fallback player clients; never hardcode extractor args |
| Facebook extractor breaks (frequent) | FB fails | isolate FB errors, show "yt-dlp update available" prompt, retry button |
| Unsigned exe → SmartScreen / AV | scary install | note in README, sign later (EV cert) — v1 ships unsigned with checksum |
| Bundled binaries flagged by AV | install issues | static ffmpeg build from gyan.dev, aria2 from official release, yt-dlp standalone exe |
| Disk full / long paths on Windows | failed jobs | pre-flight free-space check, `\\?\` long-path handling |
| Re-encode accidentally triggered | 10× slower | default `-c copy`, re-encode is an explicit checkbox with a warning |

**Legal note:** personal/offline use only; app has no bundled content, no scraping of private data.
Terms of Service and copyright are the user's responsibility — a short disclaimer goes in Settings → About.

---

## 11. Locked decisions

| Decision | Choice |
|---|---|
| Name | **Volt Downloader** |
| Platform | Windows desktop, Tauri 2 + Rust core |
| UI themes | Light + Dark + Follow system, instant toggle |
| Language | All English, standard wording |
| Trim (start–end) | **Deferred to v1.1** |
| App auto-updater | **No** in v1 — build, test locally, then push to git |
| First release | `v0.1.0` on GitHub after M6 |
| Playlist / channel | v1.1 |

## 12. Git strategy (v1: manual `git push`)

Repo root = `D:\Video downloader`. Not a repo yet — `git init` happens at M6 after the app works.

```
.gitignore
  node_modules/
  dist/                   # Vite build output
  src-tauri/target/       # Rust build output (huge)
  src-tauri/binaries/     # yt-dlp.exe, aria2c.exe, ffmpeg.exe (~45 MB) — NOT committed
  *.part
```

Binaries are fetched, not committed — `scripts/fetch-binaries.ps1` downloads them from their official
sources (yt-dlp GitHub releases, aria2 official, gyan.dev static ffmpeg) and verifies size. This keeps
the repo small and keeps third-party binaries out of git history. Everyone (including CI later) runs
that one script after clone.

README covers: screenshot, features, "no prerequisites — bundled everything", legal disclaimer,
build-from-source steps.

---

## 13. Backlog (post-v1)

Playlist / channel bulk with range select · trim (start–end) · native multi-connection fetcher
(replaces aria2c) · subtitle language batch · sponsorblock skip segments · drag-and-drop URL · tray icon
with progress · app auto-updater (GitHub Releases feed) · macOS/Linux builds · code signing (EV cert).

---

## 14. UI — as built (M2)

The visual design came from the user's mockup; the only deliberate departure is that
**every glow / blur / gradient was removed** (they were AI-mockup artefacts and the
most expensive things a webview can paint). Result: flat surfaces, 1px borders, one
solid accent colour.

### Layout

```
title bar (frameless, custom buttons, drag region)
├── sidebar    brand · Universal (Any Site) / YouTube / Facebook · Downloads & Queue · Finished · Settings
│              footer: the ACTUAL download folder + its drive + free space + usage bar
└── main
    ├── URL bar + "Paste & Analyze" + theme switch (Dark / Light)
    ├── Media Detected Preview   thumbnail, duration, uploader, views, subtitles + Transcript button
    ├── DOWNLOAD VIDEO           MP4 / MKV / WebM  + Video · Audio language · Audio track
    ├── DOWNLOAD AUDIO ONLY      Format (MP3/M4A/OPUS/WAV/FLAC) · Quality
    └── footer                   Save to · live speed/ETA/bar · Download · Extract · Add to Queue
```

Long lists (25 video formats, 21 audio languages) are **dropdowns** — the mockup's card
grid does not scale to a 4K video with 20 dubs. Short lists (3 containers) stay as
segmented pills.

### Performance rules (why it stays fast)

| Rule | Why |
|---|---|
| No `box-shadow` / `backdrop-filter` / gradients anywhere | those are the only genuinely expensive paints in a webview |
| Progress events coalesced in **Rust** to 10/s | yt-dlp prints dozens of lines/s; each one used to re-render the whole tree |
| 3.7 KB gzip CSS, 62 KB gzip JS, system font | no UI kit, no icon package, no web font |
| Job rows are `memo()` components with stable callbacks | a progress tick only repaints the one row that changed |
| Solid `#0d0d0f` background instead of a painted gradient | first frame is cheap even on a weak GPU |

### Default download folder (fixed after a real bug)

`%USERPROFILE%\Downloads` is wrong when the system drive is nearly full — this machine
had **6 GB free on C:**, less than one 4K file. Rule now:

1. user's `Downloads\Volt Downloader` **if** that volume has > 20 GB free, else
2. the fixed drive with the most free space (here `F:`, 106.9 GB) → `F:\Volt Downloader`.

The sidebar and the footer always show the folder that will actually be written to,
plus that volume's free space, refreshed after every finished job.

### Verified end-to-end (real network, not mocked)

- resolve → 195 formats, 25 video / 21 audio languages, storyboards + HLS filtered
- queue → 720p60 AV1 job ran at ~6 MB/s, 164.6 MB written to `F:\Volt Downloader`
- finished view showed the real file path, disk free dropped 106.9 → 106.4 GB
- MP3 extraction → `mp3 44100 Hz 200 kbps`, 20.7 MB
- light mode and dark mode both checked visually

---

## 15. Interruptions: pause / resume / crash / power cut (M4)

The question that drove this section: *what happens if the internet dies, the app crashes, or the
PC loses power mid-download?* Answer before this milestone: the `.part` file survived but the job
list lived only in React state, so restarting the app lost the queue and there was no resume button.

### What yt-dlp gives us (measured, not assumed)

| Test | Result |
|---|---|
| `-P temp:<out>/.volt-tmp/<job>` | Final file lands in `<out>`, partials stay inside the job folder |
| Kill the process at 12 MB, rerun the same command | `[download] Resuming download at byte 12431710` — byte-exact |
| Merge after resume | ffmpeg merges from the temp folder, temp folder empties itself |

So resume is a property of the CLI as long as **the same command and the same temp folder** are used
again. That is why every job carries a stable `tempId` and the frontend replays the identical
`DownloadRequest`.

### State machine

```
waiting ──start──► downloading ──► merging ──► done
   │                   │
   │                   ├─ pause  ─► paused      (.part kept)
   │                   └─ cancel ─► canceled    (.part deleted)
   │
   └─ app dies / power cut ─► (on next launch) interrupted   (.part kept)
                                   └─ Resume ─► waiting ─► downloading (continues from byte N)
```

`interrupted` is a frontend-only status: `queue.json` still says `downloading`, and `restoreJob()`
converts anything that was live into `interrupted` so nothing auto-starts behind the user's back.

### Persistence

`queue.json` in `appdata` is rewritten (atomic: `.tmp` then rename) 250 ms after any status or
path change — **not** on every progress tick. Progress percentages are intentionally not persisted;
they are re-learned from yt-dlp in the first second of a resume.

Broken JSON is renamed to `queue.json.bad` and the app starts with an empty queue instead of
failing to launch. The list is capped at 120 entries.

### Verified end-to-end on this machine

| Scenario | How it was tested | Result |
|---|---|---|
| Pause mid-download | Download 720p, pause at ~91 MB | Row shows **Paused**, `.part` stays at 91.5 MB |
| Resume | Click Resume | Continues from 30 % → 50 % → **done**, 164.6 MB final file |
| Crash | `Stop-Process -Force` on `volt.exe` while at 76.3 MB | `.part` survives, app gone |
| Restart | Relaunch | Job comes back as **Interrupted** with Resume / Discard |
| Resume after crash | Click Resume | Continues and completes, temp folder cleaned |
| Cancel | Click Cancel mid-download | Backend emits `canceled`, row disappears, `.part` deleted |
| Mouse back button | XBUTTON1 on any page | Returns to the previous page; brand click returns to the dashboard |

### Bugs found and fixed while testing this

1. **Queue hydration race** — a job added while `load_jobs` was still resolving got wiped by the
   restore. Restore now merges by id instead of replacing the array.
2. **Enqueue before the folder is known** — if the user pasted and clicked within the first second,
   the job failed with *"No output folder selected."* (the drive scan takes a moment). Now the
   download buttons stay disabled until the folder is resolved, and `buildRequest` refuses to build
   a request without one.
3. **Re-download of an existing file** — yt-dlp skips it, so `after_move` never fires and the job
   finished with no path. The engine now parses `... has already been downloaded` and reports the
   existing path, so Finished always has a clickable file.
4. **`Remove-Item "…[id].mp4"`** — PowerShell treats `[ ]` as a wildcard, so "deleting" test files
   silently did nothing and made a cached download look like a real run. `-LiteralPath` everywhere.

### Known limits (honest list)

- Pause/resume is **byte-exact, not range-exact**: a resumed file continues from the last flushed
  byte, so the last few hundred KB of the killed transfer are re-fetched.
- Resume needs the **same URL/formats**; changing the quality of a paused job starts a new file.
- If the app is killed, the yt-dlp child dies with the broken stdout pipe (observed), but a machine
  that hard-resets can leave a `.part` that is a few MB short — harmless, resume handles it.
- No automatic retry on network loss yet; the job shows **Failed** with yt-dlp's message and a
  **Retry** button (v1.1: exponential backoff).

## 16. "Any site" instead of YouTube + Facebook (M3)

The v1 spec named two platforms, but the engine underneath (`yt-dlp`) ships an extractor for
**1800+ sites**. The two-name limit was a single hard-coded check in `url_resolver::detect` — nothing
in the download pipeline actually cared where the bytes came from. Removing that gate and fixing the
assumptions that only YouTube/Facebook satisfied is the whole "universal" feature.

### The technique, layer by layer

| Layer | What it does | Where |
|---|---|---|
| 1. Extractor database | yt-dlp recognises the URL and returns formats + metadata | `ytdlp::resolve` |
| 2. Generic extractor | Any page with `<video>`, `<source>`, JSON-LD or a direct file link | yt-dlp built-in |
| 3. HLS / DASH | `.m3u8` renditions are kept when they are the only option | `format.ts: preferNonHls` |
| 4. Login walls | `--cookies-from-browser <browser>` reuses the session the user already has | `settings.rs` |
| 5. Paste hygiene | "look at this https://…" → the link is extracted; `youtu.be/x` → `https://youtu.be/x` | `url_resolver::normalize` |
| 6. Friendly errors | DRM / login / unsupported / playlist each explain the next step | `ytdlp::clean_error` |

### What had to change in code

1. **No platform gate** — `resolve_video` accepted only `youtube`/`facebook`; now anything that is a
   URL goes to yt-dlp. The sidebar lists **Universal (Any Site) first — it is the dashboard the app
   opens on** — then YouTube and Facebook. The entries no longer jump around after an analyze: the
   preview card shows the real platform badge instead.
2. **Formats with no codec info** — non-YouTube extractors often leave `vcodec`/`acodec` empty. Those
   were classified as "audio" and disappeared from the video picker. Empty + empty now means
   *complete file* (`muxed`), and `resolution: "audio only"` / `video_ext: "none"` still means audio.
3. **Direct files** — a `.mp4` link has one format, no height, no thumbnail. It now renders as
   `MP4 file · original`, the preview card shows a neutral "No preview" tile, and the host name
   (`samplelib.com`) stands in for the uploader.
4. **Audio extraction from a single file** — if the page has no separate audio track, *Extract Audio*
   uses the video stream and lets ffmpeg pull the audio out (`-x`), instead of the button going dead.
5. **Vertical video labels** — Shorts/Reels/TikTok report `height` as the tall side; the label now
   uses the short side (`1080p`, not `1920p`).
6. **HLS audio tracks** — grouped by language, best-first (`high` → `medium` → `low` when the site
   gives no bitrate), so the default pick is the good one, not `low`.
7. **Robust transfer** — `--retries 10 --fragment-retries 10 --concurrent-fragments 4
   --socket-timeout 20`; fragment concurrency is what makes HLS sites fast.
8. **Duplicate file names** — a direct file resolves with `title == id`, so yt-dlp wrote
   `sample-5s [sample-5s].mp4`. The engine now rewrites that to `sample-5s.mp4` (never overwriting an
   existing file).
9. **Paste & Analyze actually pastes** — empty field → read the clipboard through Win32
   (`clipboard.rs`, no plugin, no extra crates) and analyze it. Button says *Analyze* once there is
   text.
10. **Site access setting** — Settings → Site access picks the browser whose cookies yt-dlp may read;
    stored in `appdata/settings.json`, snapshotted per job so a resume replays the same session.

### Verified end-to-end (real downloads)

| Source | Link | Result |
|---|---|---|
| Streamable | `streamable.com/moo` | 480p muxed, 2.9 MB, plays |
| Direct file | `download.samplelib.com/mp4/sample-5s.mp4` | 2.72 MB, saved as `sample-5s.mp4` |
| HLS master (Apple) | `…img_bipbop_adv_example_fmp4/master.m3u8` | 270p video + `high` audio track merged → 53.9 MB `master.mp4`, 600 s, ffprobe-clean |
| TikTok | `tiktok.com/@scout2015/video/…` | 11 formats resolved (vertical 576×1024 labelled 576p) |
| Wikimedia Commons | `…File:Big_Buck_Bunny_4K.webm` | 6 formats (VP9/Opus) |
| archive.org | `archive.org/details/BigBuckBunny_124` | 3 formats (ogv/mp4/avi) |
| Dailymotion | `dailymotion.com/video/x8j8f7d` | `Access forbidden` → shown as the yt-dlp message |
| Pinterest | `pinterest.com/pin/664281013778109217` | 6 formats, 17.55 MB 1080×1920 h264+AAC, plays |
| Instagram (logged in) | `instagram.com/reel/Chunk8-jurw` | 9 formats; that reel is silent, but `reels/Cop84x6u7CP` with Firefox cookies merged h264+AAC 720×1280 (2.31 MB) |
| Reddit | `reddit.com/comments/6rrwyj` | `Account authentication is required` → needs a browser profile signed into Reddit |
| Threads | `threads.net/@user/post/…` | no yt-dlp extractor exists; JS-only page → out of scope for v1 |

### Where "any site" honestly stops

- **JS-only players.** `7reels.cc/movie/400136/watch` returns an 82 KB HTML shell with one JS bundle:
  no `<video>`, no `<iframe>`, no `.m3u8` in the markup — the player and its token API are created at
  runtime. yt-dlp answers `Unsupported URL`, so Volt does. The only general fix is browser-side
  network capture (a WebView2 `WebResourceRequested` hook or a browser extension), which is a much
  bigger project, fragile against tokens/expiry, and is not in v1. For such a page the practical
  route is DevTools → Network → filter `m3u8`/`mp4` → copy that URL and paste it here.
- **DRM.** Netflix, Prime Video, Disney+, Apple TV are Widevine/PlayReady. No amount of extraction
  helps; Volt does not bypass DRM and never will.
- **Sites that need a login** work only through layer 4 (cookies), only if that browser is signed in,
  and only while the browser is **closed** — Windows locks the Chromium cookie database; yt-dlp's
  "Could not copy Chrome cookie database" is translated into that instruction.
- **Chromium app-bound encryption.** On this machine Edge, Brave and Chrome store cookies with Windows
  App-Bound Encryption (Chromium 127+), and yt-dlp answers `Failed to decrypt with DPAPI` even with the
  browser closed. Firefox cookies decrypt fine (137 cookies read, Instagram audio unlocked). The error
  is now translated into "use Firefox, or export a cookies.txt", and Settings → Site access says the
  same. Reddit additionally requires the browser profile to actually be signed into Reddit — Firefox
  here is not, so the honest result is still the login message.
- **Playlists/channels** are rejected with a clear message until v1.1.

Engineering note: every screenshot, error string and filename in this section was produced by the
real binary, not mocked — `test/ui-hls-done.png`, `test/ui-direct2.png`, `test/ui-7reels.png`.

## 17. Transcripts (M4.5)

Requirement: get the **text** of a video — from a pasted YouTube link, or straight from something
already in **Finished** — and be able to copy it or save `.txt` / `.srt`, without downloading the
video and without making the installer bigger.

yt-dlp already knows where every site keeps its captions, so this is a **frontend + parser** feature,
not a new engine. Binary size change: **0 bytes**, new crates: **none**.

### How it works

| Step | Command / code | Why |
|---|---|---|
| 1. Fetch one track | `yt-dlp --skip-download --write-subs` or `--write-auto-subs --sub-langs <code> --sub-format json3/vtt/best -P <temp> -o "%(id)s.%(ext)s"` | 20–60 KB instead of the whole video; `--skip-download` is what makes it a transcript request |
| 2. Parse | `transcript::parse_json3` (YouTube) / `parse_vtt` (everyone else) | json3 has explicit events and line breaks; VTT is the universal fallback |
| 3. De-duplicate | `transcript::compact` | automatic captions are *rolling*: every event repeats the previous line and appends a word, so raw output says the same sentence five times |
| 4. Show / save | modal → `to_txt` / `to_srt` | reading text must not require a media player |
| 5. Copy | `clipboard::write_text` (Win32 `SetClipboardData`) | no plugin, no `navigator.clipboard` permission dance |

Temporary folder is created per fetch and deleted by a `Drop` guard, even if parsing fails.

### Where it is reachable

1. **Universal dashboard** — analyze any link; when the page has captions, the preview card shows
   **Transcript** under the Subtitles dropdown.
2. **Finished** — every completed row has a subtitles icon. It reuses the job's stored source URL and
   the caption list snapshotted at enqueue time (`JobEntry.subs`), so a 45-language TED video opens
   with all 45 languages, no re-analysis.
3. Old queue entries without `subs` still work: the modal resolves the link once, then fetches.

### Performance (measured on this machine)

| Case | Time |
|---|---|
| Cold, 12-minute TED talk, manual English (260 cues, 2,232 words) | **4.74 s** (includes yt-dlp extractor + JS challenges) |
| Same URL/language again, same session | **0 s** — memory cache hit |
| Language switch (Spanish, 261 cues, 2,200 words) | ~4 s, then cached |
| Copy 12,360 characters | instant |
| Save `.srt` / `.txt` (21 KB / 12 KB) | instant |

The command is `async` and runs yt-dlp inside `tauri::async_runtime::spawn_blocking`, so the window
keeps painting while captions are fetched. `resolve_video` was also moved to `#[tauri::command(async)]`
for the same reason (analyzing used to run on the main thread).

### Verified in the real UI

| Test | Result |
|---|---|
| Dashboard → TED link → Transcript | 2,232 words · 260 lines, "CAPTIONS" badge, English |
| Save `.srt` | `…Daniel Levitin _ TED.srt`, 21,353 bytes, `00:00:13,240 --> 00:00:15,800` |
| Save `.txt` / Copy | 12,360 chars both, identical to the modal |
| Timestamps checkbox | `00:13  A few years ago, I broke into my own house.` |
| Switch to Spanish | 2,200 words · 261 lines, Spanish body |
| Finished row (old job, no `subs`) | resolves, then shows "This video has no captions." for a Streamable clip |
| Finished row (new job, `subs` snapshotted) | instant language list, same transcript |
| Auto-captions-only video | **HTTP 429**: "YouTube is throttling caption requests right now (HTTP 429). Wait a minute, then press Retry." |

### Honest limits

- **Automatic captions can be rate-limited.** During this session YouTube answered `429 Too Many
  Requests` on the ASR/timedtext endpoint for every player client (android, tv, ios, web_embedded) while
  **manual captions downloaded fine**. That is an IP-level throttle, not a bug; the message above is
  what the user sees, and Retry works once the throttle clears.
- **A caption track must exist.** No captions → no transcript. Speech-to-text on a local file would
  need Whisper (`whisper-cli.exe` + a model, +40–80 MB) — deliberately **not** in v1.
- Auto-caption text is machine text: no punctuation guarantees, no speaker labels.
- The transcript is cached per session only. A restart re-fetches; costing 4–5 s is acceptable and
  avoids stale files in app data.

Engineering note: screenshots `test/ui-transcript1.png` … `ui-transcript-auto2.png` and the saved
`.srt`/`.txt` in `F:\Volt Downloader` were produced by the real binary.

## 18. Shipping (M5)

Goal: a fresh Windows machine with **no prerequisites** runs the app — no yt-dlp, no ffmpeg, no
Node, no admin prompt.

### Decisions

| Question | Choice | Why |
|---|---|---|
| JS runtime for yt-dlp | **bundle deno** | YouTube needs one (EJS); deno is yt-dlp's first-class runtime. +35 MB compressed, zero setup |
| Installer | **NSIS, per-user, no admin** | Installs to `%LOCALAPPDATA%\Volt Downloader`; `installMode: currentUser`. MSI is dropped — it is per-machine only |
| ffprobe | **not bundled** | nothing in the app reads it; yt-dlp merges/extracts with ffmpeg alone |
| aria2c | **removed** | M0 showed it never beat yt-dlp's own transport; 5.4 MB and a process to supervise for nothing |
| App updater | **none in v1** | avoids signing/hosting; yt-dlp has its own update button |

### What ships

```
Volt Downloader.exe        ~3.4 MB  Tauri + Rust core + UI (release build)
binaries/yt-dlp.exe        ~22.6 MB the extractor engine
binaries/ffmpeg.exe        ~0.6 MB  BtbN shared build
binaries/av*.dll           ~184 MB  ffmpeg's codecs (unpacked; ~88 MB zipped)
binaries/deno.exe          ~96.7 MB JS runtime for YouTube (~42 MB zipped)
```

The installer is one compressed payload: **measured 108.45 MiB**
(`Volt Downloader_0.1.0_x64-setup.exe`), while the installed folder is **~310 MB**.
`scripts\fetch-binaries.ps1` fetches all of it (and never commits it).

### Runtime wiring

1. `bin_manager::locate` looks for `%APPDATA%\com.volt.downloader\bin\yt-dlp.exe` **first** — that
   folder is where the in-app updater writes — then the bundled resource folder, then the dev
   `src-tauri\binaries`.
2. `--js-runtimes deno:<folder>` is passed to every yt-dlp call (resolve, download, transcript) when
   a bundled `deno.exe` exists; otherwise deno/node on PATH.
3. `--ffmpeg-location <folder>` points at the bundled ffmpeg; on a dev machine without a local copy,
   yt-dlp falls back to PATH.
4. **Update button** (Settings → Download engine): `updater.rs` downloads
   `github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe` with **WinHTTP** — no HTTP crate,
   no size cost — checks it with `--version`, and only then replaces the old copy. A running download
   holds the file, so the friendly error asks to cancel first.

### Security

`tauri.conf.json` now sets a real CSP instead of `null`:

```
default-src 'self'; img-src 'self' https: data:; media-src 'self' https:;
style-src 'self' 'unsafe-inline'; connect-src ipc: http://ipc.localhost
```

Remote thumbnails still work; nothing can inject a script or phone home.

### Release checklist

- [x] `npm run tauri build` → NSIS installer in `src-tauri\target\release\bundle\nsis\`
      (**108.45 MiB**, built 2026-12-15; release exe 3.4 MB)
- [x] silent per-user install (`/S`, no admin) → `%LOCALAPPDATA%\Volt Downloader` with
      `volt.exe`, `uninstall.exe`, `binaries\` (yt-dlp, ffmpeg + 8 DLLs, deno)
- [x] installed build analyzed a video and ran **Extract Audio** with **PATH stripped to
      `C:\Windows\System32;C:\Windows`** (no node, no ffmpeg, no yt-dlp, no deno) → valid
      5.76 s / 320 kbps MP3 from the bundled engines; same with the normal PATH (10 s MP3)
- [x] update button in the installed app: `Checking…` → **"Updated to 2026.12.12"**;
      `%APPDATA%\com.volt.downloader\bin\yt-dlp.exe` (22.6 MB) rewritten via WinHTTP and
      `--version`-checked before replacing
- [x] uninstall leaves `F:\Volt Downloader` downloads and `%APPDATA%\com.volt.downloader`
      (queue, settings, updated yt-dlp) untouched; install folder + Start Menu shortcut removed;
      reinstalled afterwards
- [x] Finished page shows the transcript button on all rows (`test\ui-installed-finished5.png`)
- [x] README + About legal note present
- [ ] true clean Windows VM (no Rust/Node ever installed) — simulated here by stripping PATH;
      worth one VM pass before a public release
- [ ] YouTube download re-check in the installed build — blocked this IP by YouTube's
      anti-bot throttle (44 formats / 0 subtitle languages); the YouTube + deno path was
      verified earlier in dev (`--js-runtimes deno:<dir>`)

**Known observations from the M5 test pass**

- `Sample-5s` test landed in `C:\Users\ALIF\Downloads\Volt Downloader` because the default folder
  is computed at launch: C: had crossed back above the 20 GiB threshold (25.12 GB free).
  This is by design (`bin_manager::default_download_dir`), not lost state.
- The "Save to" folder is per-session (Change… is not persisted across restarts) — candidate for v1.1.
- One old finished job from the dev session (Instagram "Chief or Noble 6?") has no `filepath`
  in `queue.json` although its file exists; jobs finished by the installed build record paths
  correctly. Left as-is (old test data, not reproducible on the current build).

### Repeat downloads: unlimited fresh copies (2026-12-19)

**Requirement:** downloading the same link again and again must never error (403 etc.), must work
unlimited times, and must never overwrite the earlier file.

**How it works**

1. yt-dlp is always run with the normal template `%(title)s [%(id)s].%(ext)s`. When the file
   already exists yt-dlp exits 0 *without downloading* — nothing on disk changes.
2. `job_engine::attempt` detects that skip: exit code 0, **no `VOLT|` progress line** in the
   whole run (`!saw_progress`), and the file on disk was not written during the run
   (`!file_is_newer_than(path, out_dir, started_at)`).
3. `Attempt::Skipped { existing }` → `next_copy_number(existing, out_dir)` strips a trailing
   ` (k)` and returns the lowest free N ≥ 2 (fills gaps). `run()` loops and re-runs yt-dlp
   with `%(title)s [%(id)s] (N).%(ext)s`, e.g. `Origami [id] (2).mp4`, `(3)`, `(4)` …
   Unlimited repeats, fresh transfer each time, originals untouched.
4. The resolved file path comes from `--print after_move:VOLTFILE|%(filepath)s`, so the job
   stores the numbered path.

**Bug found while testing this: piped stdout was cp1252, not UTF-8**

On Windows, yt-dlp writes the ANSI code page (cp1252) to a pipe unless told otherwise. Titles
with `·`, `’`, `｜`, `？`, emoji produced invalid UTF-8 bytes, `BufReader::lines()` returned
`Err(InvalidData)`, and `map_while(Result::ok)` **silently stopped reading** before the
`VOLTFILE|` line → jobs ended `done` with `filepath: null` and no numbered copy on repeats.

- Fix: `--encoding utf-8` on **every** yt-dlp call (`job_engine::build_args`, `ytdlp::resolve`,
  `transcript::fetch`).
- Also: stdout/stderr are now read with a lossy byte-wise `lossy_lines()` (`read_until(b'\n')`
  + `String::from_utf8_lossy`), so one stray byte can only affect its own character and can
  never truncate the rest of the stream. Unit tests:
  `bad_utf8_byte_does_not_truncate_the_stream`, `repeat_downloads_get_the_next_free_copy_number`.

### TikTok 403 on repeat downloads: cookies vs User-Agent (2026-12-19)

**Symptom:** TikTok downloaded once, then Analyze and the next download got
`Unable to download webpage: HTTP Error 403: Forbidden` (with a JS-challenge round in between).
It always worked without cookies in CLI probes, but failed with the app's Firefox cookies.

**Root cause:** TikTok binds a logged-in session to the User-Agent of the browser that created
it. yt-dlp's TikTok extractor impersonates Chrome (`chrome-152:windows-10`), while the app sent
**Firefox** cookies from `--cookies-from-browser firefox`. The mismatch tripped TikTok's WAF.

**Measured A/B (same link, download-then-resolve cycles, 5 cycles each):**

| variant | download OK | resolve OK |
|---|---|---|
| Firefox cookies only (old app behavior) | 1/5 | 1/5 |
| no cookies | 4/5 | 4/5 |
| **Firefox cookies + Firefox's own UA** | **5/5** | **5/5** |

**Fix:** `settings::cookies_args` now appends `--user-agent <installed browser's UA>` whenever
a cookies browser is selected. Version comes from the registry (`Mozilla\Mozilla Firefox`
CurrentVersion, `Google\Chrome\BLBeacon`, `Microsoft\Edge\BLBeacon`,
`BraveSoftware\Brave-Browser\BLBeacon`, etc.; Firefox falls back to `application.ini`).
Firefox 162.0.1 → `Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:162.0) Gecko/20100101 Firefox/162.0`
(unit test `user_agents_match_the_browser_version`). This also matches the cookie jar for every
other site.

**What the UA fix alone did not cover:** occasional TikTok WAF windows still occur
(~1 in 10 requests). Measured during a persistent block: canonical, `/share/`, and `@_` URLs
with Firefox cookies all returned **403**, while the same URL **without cookies returned OK
immediately**; the cookie-bearing path recovered ~11 s later (another window lasted ~45 s).

**Transient retries with cookie-mode alternation** (`ytdlp::resolve` and `job_engine::run`):
- Transient failures (403/429/500/502/503/504, `requested format is not available`,
  `unable to download webpage`, timeouts/resets) are retried for up to **90 s** (`TRANSIENT_BUDGET`).
- On each transient failure the retry **flips cookie mode** (browser cookies ↔ no cookies):
  the first switch happens after ~0.3 s, then backoff 1, 2, 3, 4, 5 s. A login wall hit while
  cookies are off flips back to cookies and keeps riding out the window instead of erroring.
- Analyze (resolve) and downloads both use this; pause/cancel interrupts the job backoff.
  Unit test `only_transient_failures_are_retried`.

### Final verification in the installed build

- Installer rebuilt `2026-12-19 16:06` (108.42 MiB), installed per-user
  (`%LOCALAPPDATA%\Volt Downloader`), settings: browser cookies = **Firefox**, `--user-agent`
  matching Firefox 162 (`rv:162.0`, verified by the live-UA detection test).
- Output folder: **`F:\Volt Test`** (selected via Settings → Change…).
- Suite 1 (`test\run-suite.ps1`), 6 sites × 4 consecutive downloads = **24 / 24 OK**, zero
  harness-level analyze retries (any site hiccup was absorbed inside the app):
  - YouTube `Me at the zoo` → base, `(2)`, `(3)`, `(4)` (336.2 KB each)
  - YouTube Shorts `Wait for end …` → base, `(2)`, `(3)`, `(4)` (2735.9 KB each)
  - TikTok `Scramble up ur name …` → base, `(2)`, `(3)`, `(4)` (1506.0 KB each) — one took 32 s
    while the app rode out a WAF window, still displayed OK with no error
  - Facebook `… Chief or Noble 6? …` → base, `(2)`, `(3)`, `(4)` (4371.9 KB each; Unicode `·｜？` names intact)
  - Pinterest `Origami` → base, `(2)`, `(3)`, `(4)` (17972.5 KB each)
  - Instagram `Video by enbiggen` → base, `(2)`, `(3)`, `(4)` (2367.9 KB each)
- Suite 2: **TikTok × 8 more repeats immediately after → 8 / 8 OK**, copies `(5)`–`(12)`,
  one took 14 s (internal retry, no error).
- Old pre-fix failed jobs (`etjd8` Shorts format flake, `qr6s5` TikTok 403) were **retried from
  the UI** on the new build: both finished as `done` and produced `Shorts … (5).mp4` and
  `TikTok … (13).mp4`. Queue now: **97 done / 0 error**.
- Disk check: 34 files in `F:\Volt Test`; within each site group all copies have identical
  SHA-256 (fresh downloads, not renames); TikTok has 13 copies, Shorts 5, others 4 each;
  no `.part`/`.ytdl` leftovers.
- Evidence: `test\suite-log.txt`, `test\suite-final-finished.png`, `test\queue-after-retry.png`,
  `test\ui-final-settings-folder.png`.


## 19. Public GitHub release, SEO and license (2026-12-19)

- **Cache cleanup before publishing** (user request): removed `F:\Volt Test`,
  `F:\Volt Downloader`, `C:\Users\ALIF\Downloads\Volt Downloader`, `%LOCALAPPDATA%\com.volt.downloader`
  (WebView2 cache), `%APPDATA%\com.volt.downloader\queue.json` (test history), 30 `%TEMP%` project
  artifacts, `test\media`, `test\sites`, `test\logs`, `src-tauri\target`, `node_modules`, `dist` —
  **19.19 GB freed**. Kept: source, `settings.json` (Firefox), updated `bin\yt-dlp.exe`, installed app,
  `test\` scripts + final evidence, and the final installer copied to `release\` (git-ignored).
- **GitHub:** https://github.com/voltdaddy/volt-downloader — public, `main`, account `voltdaddy`
  (device login via Brave, `gh` credential helper). Commits: `c4af637` initial, `47d89d8` README/
  screenshots/install guide/license, `b94f752` GitHub Pages landing page (+ later README/PLAN).
- **License:** `LICENSE` = Volt Downloader License v1.0 — free personal non-commercial use,
  source-available; no redistribution, no derivative works / incorporation, no commercial use, no
  claiming authorship; third-party engines keep their own licenses (yt-dlp Unlicense, FFmpeg
  LGPL/GPL, Deno MIT). `package.json` → `SEE LICENSE IN LICENSE`; `Cargo.toml` → `license-file`.
- **Release:** https://github.com/voltdaddy/volt-downloader/releases/tag/v0.1.0 (`latest`), asset
  `Volt-Downloader_0.1.0_x64-setup.exe` (108.42 MB, SHA-256
  `22E40717ED6B3C45C0866156703C7644799D7F9BA597D2CCABD4249616EBE9C8`), plus `SHA256SUMS.txt`.
  (GitHub replaced spaces with dots on first upload, so the asset was re-uploaded with hyphens.)
- **GitHub Pages:** https://voltdaddy.github.io/volt-downloader/ served from `/docs` on `main`
  (legacy build, `.nojekyll`): `docs/index.html` with meta description/keywords, Open Graph, Twitter
  card, `SoftwareApplication` + `FAQPage` JSON-LD, screenshots, demo GIF, install steps, FAQ;
  `robots.txt`, `sitemap.xml`, `icon.png`. Repo homepage set to the Pages URL.
- **SEO metadata:** repo description (keywords: free universal video downloader Windows, YouTube,
  YouTube Shorts, TikTok, Instagram, Facebook, Pinterest, 4K MP4, MP3 320 kbps, subtitles, repeat
  downloads); 20 topics (`video-downloader`, `youtube-downloader`, `youtube-shorts-downloader`,
  `youtube-to-mp3`, `tiktok-downloader`, `instagram-downloader`, `facebook-downloader`,
  `pinterest-downloader`, `twitter-downloader`, `vimeo-downloader`, `4k-video-downloader`,
  `mp3-downloader`, `subtitle-downloader`, `windows`, `tauri`, `rust`, `yt-dlp`, `ffmpeg`,
  `desktop-app`, `free-video-downloader`).
- **README rewritten** (SEO headings + FAQ): direct download badge → latest release, demo GIF,
  install steps, supported-sites table, features, screenshots, FAQ, build-from-source, license/legal.
  `docs/INSTALL.md`: full install, first download, folder, cookies, pause/resume, yt-dlp update,
  uninstall, troubleshooting, requirements.
- **Fresh screenshots** from the final installed build (`docs/screenshots/`):
  `home-analyzed.png` (YouTube 2160p60 picker, Universal sidebar first), `downloads-queue.png`,
  `repeat-downloads.png` (Me at the zoo + (2).mp4), `settings.png`; `demo.gif` built with bundled
  FFmpeg (1100×744, 120 frames, ~288 KB). Screenshot session's test downloads/queue/cache cleaned
  again afterwards. `package.json` + `Cargo.toml` metadata updated (description/keywords/repo/license).