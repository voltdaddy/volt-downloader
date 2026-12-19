# Install Volt Downloader on Windows

Volt Downloader is a free universal video downloader for **Windows 10 and Windows 11
(64-bit)**. It installs per user, so **no administrator password is required**.

## 1. Download

Open the latest release page:

**https://github.com/voltdaddy/volt-downloader/releases/latest**

Download the file named:

```
Volt Downloader_0.1.0_x64-setup.exe
```

The installer is about **108 MB** because it contains the download engine (yt-dlp), the media
engine (FFmpeg) and the JavaScript runtime (Deno), so the app works out of the box.

## 2. Install

1. Double-click the downloaded `.exe`.
2. If **Windows SmartScreen** says "Windows protected your PC", click **More info**, then
   **Run anyway**. (The build is not code-signed yet; this is normal for small open projects.)
3. The installer runs silently and installs into:

   ```
   %LOCALAPPDATA%\Volt Downloader
   ```

   No UAC / administrator prompt appears.
4. Launch **Volt Downloader** from the Start menu or the desktop shortcut.

Installed size is about **350 MB**, mostly the bundled engines in
`%LOCALAPPDATA%\Volt Downloader\binaries`.

## 3. First download

1. Copy a public video link, for example:
   - `https://www.youtube.com/watch?v=...`
   - `https://www.youtube.com/shorts/...`
   - `https://www.tiktok.com/@user/video/...`
   - `https://www.instagram.com/reels/...`
   - `https://www.facebook.com/watch/?v=...`
   - `https://www.pinterest.com/pin/...`
2. Paste it into the address box and press **Paste & Analyze**.
3. Wait for the preview and the format list.
4. Choose a resolution / container under **Download Video**, or choose **Download Audio Only**
   for MP3 / M4A / OPUS / WAV / FLAC.
5. Press **Download Video** (or **Extract Audio**).

The file is saved to the folder shown in the footer and in **Settings → Download location**.
The default is:

```
%USERPROFILE%\Downloads\Volt Downloader
```

If the C: drive has less than 20 GB free, Volt picks the drive with the most free space
instead.

## 4. Choose a different download folder

**Settings → Download location → Change…** and pick a folder. The footer shows the current
folder and the free space on that drive.

> The folder choice is currently per session: it is used for the rest of the run and reset to
> the default when the app restarts. Put downloads on another drive if C: is small.

## 5. Sites that need a login (Instagram, private Facebook, X, …)

1. Log in to the site in your browser.
2. Close that browser completely (Windows locks the cookie database while it runs).
3. In Volt: **Settings → Site access → Cookies from your browser**, choose the browser.
4. **Firefox is recommended.** Chrome, Edge and Brave 127+ encrypt cookies with Windows
   App-Bound Encryption, which yt-dlp cannot decrypt.

Cookies are read locally and never uploaded. Nothing is sent anywhere except to the site you
are downloading from.

## 6. Pause, resume, cancel and repeat downloads

- **Pause** stops yt-dlp and keeps the `.part` file in `<folder>\.volt-tmp\<job>`.
- **Resume** continues from the exact byte where it stopped.
- **Cancel** removes the partial files for that job.
- If the app crashes, the PC loses power or the internet drops, the job comes back as
  **Interrupted** after restart and can be resumed.
- Downloading the same link again creates `Title [id] (2).mp4`, `(3)`, `(4)` … unlimited
  times, without overwriting earlier files.

## 7. Update yt-dlp when a site changes

Sites change their pages often. yt-dlp is updated frequently to fix them.

**Settings → Download engine → Check for update**

The updated `yt-dlp.exe` is saved to `%APPDATA%\com.volt.downloader\bin` and used from then
on. The copy bundled with the installer remains as a fallback.

## 8. Uninstall

Use **Windows Settings → Apps → Installed apps → Volt Downloader → Uninstall**, or run:

```
%LOCALAPPDATA%\Volt Downloader\uninstall.exe
```

Uninstalling does **not** delete the videos you downloaded. To remove settings and the
updated yt-dlp as well, delete `%APPDATA%\com.volt.downloader` after uninstalling.

## 9. Troubleshooting

| Problem | What to do |
|---|---|
| "Windows protected your PC" | **More info → Run anyway** (unsigned build). |
| A site suddenly fails with `403` / "Unable to download webpage" | Open **Settings → Download engine → Check for update**, then retry. TikTok also has short WAF windows; Volt retries automatically for up to 90 seconds. |
| Instagram / private Facebook asks for login | Choose **Firefox** in **Settings → Site access** and close Firefox before analyzing. |
| "Requested format is not available" | The site changed its formats; update yt-dlp, then analyze again. |
| Download is slow | Volt downloads one job at a time by design; pause other heavy network use. Some sites throttle. |
| Antivirus warns about the installer | It is an unsigned NSIS installer that bundles yt-dlp/FFmpeg. You can build it yourself from source (see README). |
| App does not start | Install the **Microsoft Edge WebView2 Runtime** (preinstalled on Windows 11 and most Windows 10 PCs). |

## 10. System requirements

- Windows 10 or Windows 11, 64-bit
- Microsoft Edge WebView2 Runtime
- ~350 MB free disk space for the app, plus space for your downloads
- An internet connection to the site you are downloading from

## 11. Legal

Download only material you own or have permission to save, and follow each site's terms of
service. Volt Downloader does not bypass DRM, paywalls or private access, and is not
affiliated with YouTube, TikTok, Meta, Pinterest, X or any other site.
