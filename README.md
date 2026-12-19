<p align="center">
  <img src="docs/screenshots/home-analyzed.png" alt="Volt Downloader — free universal video downloader for Windows 10 and 11" width="100%">
</p>

<h1 align="center">Volt Downloader</h1>

<p align="center">
  <strong>Free universal video downloader for Windows 10 &amp; 11.</strong><br>
  Download YouTube videos and Shorts, TikTok videos, Instagram Reels, Facebook videos,
  Pinterest videos, X/Twitter clips, Vimeo videos and 1800+ other sites —
  in 4K / 1080p MP4, or as MP3 audio up to 320 kbps. Subtitles and transcripts included.
</p>

<p align="center">
  <img alt="Platform: Windows 10 / 11" src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0078D6?logo=windows&logoColor=white">
  <img alt="Version 0.1.0" src="https://img.shields.io/badge/version-0.1.0-FFC53D">
  <img alt="Built with Tauri 2" src="https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri&logoColor=white">
  <img alt="Rust core" src="https://img.shields.io/badge/core-Rust-000000?logo=rust&logoColor=white">
  <img alt="License: free personal use" src="https://img.shields.io/badge/license-free%20personal%20use-E5484D">
  <img alt="Total downloads" src="https://img.shields.io/github/downloads/voltdaddy/volt-downloader/total?color=FFC53D">
</p>

<p align="center">
  <a href="https://github.com/voltdaddy/volt-downloader/releases/latest">
    <img src="https://img.shields.io/badge/Download%20for%20Windows-Volt%20Downloader-FFC53D?style=for-the-badge&logo=windows&logoColor=111111" alt="Download Volt Downloader for Windows">
  </a>
</p>

<p align="center">
  <a href="https://voltdaddy.github.io/volt-downloader/"><strong>Website &amp; demo</strong></a> ·
  <a href="https://github.com/voltdaddy/volt-downloader/releases/latest">Download</a> ·
  <a href="docs/INSTALL.md">Installation guide</a> ·
  <a href="LICENSE">License</a>
</p>

---

## What is Volt Downloader?

**Volt Downloader** is a free desktop **video downloader for Windows** that saves public
videos and audio from almost any site. Paste a link, press **Analyze**, choose the exact
resolution and format you want, and download — no ads, no account, no uploads to a server,
no telemetry.

It is built with **Tauri 2 (Rust core + the Windows WebView)** instead of Electron, so the
app is small and fast, and it uses the battle-tested **yt-dlp** extractor database plus
**FFmpeg** for merging and audio conversion.

Unlike random "YouTube downloader" websites, the video never passes through someone else's
server. Everything happens on your own PC, and your browser cookies never leave the machine.

<p align="center">
  <img src="docs/screenshots/demo.gif" alt="Volt Downloader demo — analyze a YouTube link, pick 4K, download, and see the queue" width="100%">
</p>

## Download & install (Windows)

> **Windows 10 or 11 (64-bit)** · per-user install · **no administrator rights required**

1. Open **[Releases → latest](https://github.com/voltdaddy/volt-downloader/releases/latest)**.
2. Download **`Volt-Downloader_0.1.0_x64-setup.exe`**.
3. Run the installer. It installs into `%LOCALAPPDATA%\Volt Downloader` — no admin prompt.
4. If Windows SmartScreen appears (the build is not code-signed yet), click
   **More info → Run anyway**.
5. Launch **Volt Downloader**, paste a video link, and press **Paste & Analyze**.
6. Pick the resolution / format (or choose audio-only) and press **Download Video**.

The full guide — first run, choosing a folder, browser cookies, updates, uninstall and
troubleshooting — is in **[docs/INSTALL.md](docs/INSTALL.md)**.

**Disk space:** the installer is ~108 MB; the installed app is ~350 MB including the bundled
yt-dlp, FFmpeg and Deno engines. Downloads themselves need whatever space the videos take.

## Supported sites

Volt uses the **yt-dlp** extractor database, so the same app works for **1800+ sites**.
Tested and verified in the shipped build:

| Site | What you can download | Notes |
|---|---|---|
| **YouTube** | Videos, YouTube Shorts, music videos, up to **4K / 2160p60**, HDR, MP4 / MKV / WebM | Separate video + audio tracks are merged automatically |
| **TikTok** | TikTok videos | Watermark-free where TikTok provides it; login cookies supported |
| **Instagram** | Reels, posts and IGTV videos | Public posts work without login; cookies help for restricted posts |
| **Facebook** | Videos, Reels and `fb.watch` links | Public videos; cookies help for private pages |
| **Pinterest** | Pin videos | Direct pin links |
| **X / Twitter** | Tweets with video | Public posts |
| **Vimeo** | Vimeo videos | Public videos |
| **Reddit, Twitch clips, Dailymotion, Streamable, SoundCloud, Bandcamp, Bilibili** | Videos, clips and audio | Handled by yt-dlp extractors |
| **Direct links** | `.mp4`, `.m3u8` (HLS) and other direct media URLs | One file per link |

Also works with **YouTube to MP3** and other audio-only downloads: MP3, M4A, OPUS, WAV and
FLAC, with a quality selector up to **320 kbps**.

**Not supported:** DRM-protected streaming services (Netflix, Prime Video, Disney+, etc.),
paid content, private videos you cannot access, and playlists/channels (single links only in
v1.0). Volt does not bypass DRM, paywalls or private access.

## Features

- **One box, any site** — paste a YouTube, TikTok, Instagram, Facebook, Pinterest, X or direct
  video link; the format list is built from what the site actually offers.
- **Real quality choices** — 2160p60, 1440p, 1080p60, 720p, 480p, AV1 / H.264 / VP9,
  HDR, MP4 / MKV / WebM, plus separate audio languages and audio tracks.
- **Audio extraction** — MP3, M4A, OPUS, WAV, FLAC with a bitrate/quality slider
  (up to 320 kbps).
- **Subtitles & transcripts** — view captions for a video before downloading, switch
  languages, copy the text, or save **`.txt`** / **`.srt`** (with or without timestamps).
  Works from the preview card or from any finished download. No Whisper model, no extra
  download, no app bloat.
- **Queue that survives interruptions** — pause and resume byte-exactly, cancel cleanly, and
  recover after a crash, power cut or internet loss. The job comes back as *Interrupted* and
  continues from the `.part` file.
- **Unlimited repeat downloads** — downloading the same link again never overwrites or errors:
  Volt creates `Title [id] (2).mp4`, `(3)`, `(4)` … as many times as you want.
- **Built-in retries** — temporary `403` / `429` / `5xx`, timeouts and TikTok WAF windows are
  retried automatically (with cookie-mode fallback), so the user sees a finished download
  instead of an error.
- **Browser cookies for login-walled sites** — read the session of Firefox (recommended),
  Chrome, Edge, Brave or another installed browser. Cookies stay on your PC.
- **Automatic yt-dlp updates** — Settings → Download engine → **Check for update** fetches a
  newer yt-dlp when a site changes, without reinstalling the app.
- **Small, native-feeling UI** — Tauri 2 + Rust, dark and light themes, flat design, no ads,
  no account, no background service, no telemetry.
- **Per-user installer** — installs in `%LOCALAPPDATA%`, no administrator password.

## Screenshots

| Analyze a link & pick the format | Downloads & Queue |
|---|---|
| ![Volt Downloader analyzing a YouTube video and showing 2160p60 formats](docs/screenshots/home-analyzed.png) | ![Volt Downloader downloads and queue with pause and cancel](docs/screenshots/downloads-queue.png) |

| Finished downloads (repeat copies) | Settings |
|---|---|
| ![Volt Downloader finished downloads with numbered repeat copies](docs/screenshots/repeat-downloads.png) | ![Volt Downloader settings: theme, folder, browser cookies, yt-dlp updates](docs/screenshots/settings.png) |

## Frequently asked questions

### How do I download a YouTube video for free on Windows?

Install Volt Downloader, copy the YouTube link, paste it into the app and press
**Paste & Analyze**. Choose a resolution such as 1080p or 2160p60, then press
**Download Video**. The MP4 is saved to the folder shown at the bottom of the window.

### Can I download YouTube Shorts?

Yes. Paste the `youtube.com/shorts/...` link exactly as copied; Shorts are handled like any
other YouTube video, including vertical resolution and audio.

### How do I download TikTok, Instagram Reels, Facebook or Pinterest videos?

Paste the public post/video/reel/pin link into the same box and press **Analyze**. No separate
"TikTok mode" or "Instagram mode" is needed — the universal input detects the site.

### How do I convert a video to MP3?

Analyze the link, then use **Download Audio Only** and choose **MP3** (up to 320 kbps),
M4A, OPUS, WAV or FLAC. The audio is extracted with FFmpeg after download.

### Does it work without administrator rights?

Yes. The NSIS installer is per-user and installs into `%LOCALAPPDATA%\Volt Downloader`.
No UAC prompt and no system-wide changes.

### Can I download the same video more than once?

Yes, unlimited times. Volt detects that the file already exists and creates a numbered copy
instead of failing or overwriting: `Title [id] (2).mp4`, `(3)`, `(4)` and so on. This also
avoids the `403` errors that some sites return on repeated requests.

### Why is Firefox recommended for browser cookies?

Newer Chromium browsers (Chrome, Edge, Brave 127+) encrypt cookies with Windows App-Bound
Encryption, which yt-dlp cannot read. Firefox cookies are readable and work reliably for
Instagram, private Facebook videos, X and similar login-walled pages. Volt sends the
browser's own User-Agent together with its cookies, which avoids TikTok's session mismatch
`403` errors.

### Is Volt Downloader safe? Does it contain ads or telemetry?

There are no ads, no accounts, no analytics and no background service. The app only contacts
the site you paste (and GitHub for optional yt-dlp updates). The source code is public in
this repository. Browser cookies are read locally and are never uploaded anywhere.

### What is not supported?

DRM-protected services (Netflix, Prime Video, Disney+), paid or private content you cannot
access, and playlist/channel URLs (bulk download is planned for v1.1). Volt does not bypass
DRM, paywalls or private access.

### How do I update yt-dlp when a site stops working?

Open **Settings → Download engine → Check for update**. The new `yt-dlp.exe` is stored in
`%APPDATA%\com.volt.downloader\bin` and used from then on; the bundled copy stays as a
fallback.

### How do I uninstall it?

Windows **Settings → Apps → Installed apps → Volt Downloader → Uninstall**, or run
`uninstall.exe` from `%LOCALAPPDATA%\Volt Downloader`. Your downloaded videos are not deleted.

## Build from source

Requirements: Windows 10/11, Node.js 20+, Rust stable (`rustup`), and the WebView2 runtime.

```powershell
# 1. fetch yt-dlp, FFmpeg and Deno into src-tauri\binaries (once)
powershell -ExecutionPolicy Bypass -File scripts\fetch-binaries.ps1

# 2. install frontend dependencies
npm install

# 3. run in development
npm run tauri dev

# 4. build the per-user NSIS installer
npm run tauri build
```

The installer is written to `src-tauri\target\release\bundle\nsis\`.

```
src/                 React UI (sidebar, preview, queue, settings, transcript modal)
src-tauri/src/       Rust: yt-dlp/FFmpeg orchestration, queue, transcript parser, updater
src-tauri/binaries/  yt-dlp.exe, ffmpeg.exe, deno.exe (fetched, not committed)
docs/                installation guide and screenshots
PLAN.md              architecture, milestones and the engineering log
```

## License

**Free for personal use — source-available, not open source.**

Copyright © 2026 [voltdaddy](https://github.com/voltdaddy). All rights reserved.

You may download and use Volt Downloader free of charge for personal, non-commercial
purposes. You may **not** copy, redistribute, republish, sell, sublicense, modify or claim
this project or its source code as your own, or use it in another product. See
**[LICENSE](LICENSE)** for the full terms.

Bundled third-party engines keep their own licenses:
[yt-dlp](https://github.com/yt-dlp/yt-dlp) (Unlicense),
[FFmpeg](https://ffmpeg.org/) (LGPL/GPL build),
[Deno](https://deno.com/) (MIT). Tauri, React and other dependencies are used under their
respective licenses.

## Legal

Download only material you own or have permission to save, and follow each site's terms of
service. Volt Downloader is not affiliated with YouTube, Google, TikTok, ByteDance, Meta,
Instagram, Facebook, Pinterest, X or any other site it can read.

---

<p align="center">
  <strong>Volt Downloader</strong> — free video downloader for Windows · YouTube · YouTube Shorts · TikTok · Instagram Reels · Facebook · Pinterest · X/Twitter · Vimeo · MP3 · 4K · subtitles
</p>
