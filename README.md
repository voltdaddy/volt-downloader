# Volt Downloader

A fast, small Windows downloader for video and audio from **any site** yt-dlp can read —
YouTube, Facebook, Instagram, Pinterest, TikTok, Vimeo, HLS streams, direct `.mp4` links and
more than 1800 extractors. Pick resolution and format, or pull only the audio as
MP3 / M4A / OPUS / WAV / FLAC. It can also save a video's transcript as `.txt` or `.srt`.

Built with Tauri 2 (Rust core + the OS WebView). No Electron, no background service,
no account, no telemetry.

## Features

- **Universal input** — one box, any link. Resolution/format pickers are built from the
  real formats the site offers (up to 4K, 60 fps, HDR, separate audio tracks).
- **Audio extraction** — MP3, M4A, OPUS, WAV, FLAC with a quality slider.
- **Queue that survives** — pause/resume byte-exact, cancel, crash recovery: after a power
  cut the job comes back as *Interrupted* and resumes from the `.part` file.
- **Transcripts** — from the preview card or any finished download, switch languages, copy,
  or save `.txt` / `.srt`. No video download required.
- **Site access** — read the login session of Firefox (or another browser) for sites that
  hide videos behind a login. Cookies never leave the machine.
- **Dark and light themes**, flat UI, no blur or gradients.

## Requirements (development)

- Windows 10/11, Node 20+, Rust stable (`rustup`), WebView2 (preinstalled on Windows 11)
- yt-dlp, ffmpeg and deno: run the fetch script once

```powershell
powershell -ExecutionPolicy Bypass -File scripts\fetch-binaries.ps1
```

## Run

```powershell
npm install
npm run tauri dev
```

## Build the installer

```powershell
npm run tauri build
```

Produces a per-user NSIS installer in `src-tauri\target\release\bundle\nsis\`
(no administrator prompt; installs into `%LOCALAPPDATA%`).

## Project layout

```
src/                 React UI (sidebar, preview, queue, settings, transcript modal)
src-tauri/src/       Rust: yt-dlp/ffmpeg orchestration, queue, transcript parser, updater
src-tauri/binaries/  yt-dlp.exe, ffmpeg.exe, deno.exe (fetched, not committed)
PLAN.md              architecture, milestones and the engineering log
```

## Legal

Download only material you own or have permission to save, and follow each site's terms.
Volt does not bypass DRM, paywalls or private access. It is not affiliated with YouTube,
Meta or any other site it can read.

Bundled engines: [yt-dlp](https://github.com/yt-dlp/yt-dlp) (Unlicense),
[ffmpeg](https://ffmpeg.org/) (LGPL/GPL build), [deno](https://deno.com/) (MIT).
