<#
    Volt Downloader - M0 speed benchmark

    Compares a plain yt-dlp download against the "Volt" fast path
    (aria2c, 16 connections) on the same video + same format.

    Everything it writes stays inside .\test\ :
        test\media\      downloaded files (kept, so you can play them)
        test\logs\       raw yt-dlp output per run
        test\results.txt one line per benchmark

    Usage:
      powershell -ExecutionPolicy Bypass -File scripts\bench.ps1 -Url "https://youtu.be/XXXX" -Height 720
      powershell -ExecutionPolicy Bypass -File scripts\bench.ps1 -Url "..." -Height 2160 -Only fast
      powershell -ExecutionPolicy Bypass -File scripts\bench.ps1 -Clean        # wipe test\ first
#>

param(
    [string]$Url,
    [int]$Height = 720,
    [string]$Format,          # explicit selector, e.g. "398+251-20"
    [string]$JsRuntime = 'node',
    [ValidateSet('both', 'base', 'fast')][string]$Only = 'both',
    [switch]$Clean
)

$ErrorActionPreference = 'Continue'
$ProgressPreference   = 'SilentlyContinue'

$root  = Split-Path -Parent $PSScriptRoot
$bin   = Join-Path $root 'src-tauri\binaries'
$ytdlp = Join-Path $bin 'yt-dlp.exe'
$aria  = Join-Path $bin 'aria2c.exe'
$out   = Join-Path $root 'test'
$media = Join-Path $out 'media'
$logs  = Join-Path $out 'logs'

foreach ($p in @($ytdlp, $aria)) {
    if (-not (Test-Path $p)) { throw "missing binary: $p  (run scripts\fetch-binaries.ps1)" }
}

# ffmpeg: prefer the bundled copy, otherwise whatever is on PATH
$ffmpegLoc = $null
if (Test-Path (Join-Path $bin 'ffmpeg.exe')) {
    $ffmpegLoc = $bin
} elseif (Get-Command ffmpeg.exe -ErrorAction SilentlyContinue) {
    $ffmpegLoc = Split-Path (Get-Command ffmpeg.exe).Source -Parent
} else {
    throw 'ffmpeg not found - install it or run scripts\fetch-binaries.ps1'
}
Write-Host "  ffmpeg : $ffmpegLoc" -ForegroundColor DarkGray

if ($Clean -and (Test-Path $out)) {
    Write-Host "cleaning $out" -ForegroundColor DarkYellow
    Remove-Item $out -Recurse -Force
}
New-Item -ItemType Directory -Force -Path $media, $logs | Out-Null

if (-not $Url) { throw "no -Url given" }

# ---------------------------------------------------------------- format choice
# Same selector for both runs so we compare transport, not quality.
$fmt = if ($Format) { $Format } else { "bv*[height<=$Height]+ba/b[height<=$Height]" }

Write-Host ''
Write-Host "=== resolving video ===" -ForegroundColor Cyan
$meta = & $ytdlp --no-warnings --skip-download --print "%(title)s|%(duration)s|%(id)s" -- $Url 2>&1
if ($LASTEXITCODE -ne 0) { throw "resolve failed: $meta" }
$title, $duration, $id = ($meta | Select-Object -First 1) -split '\|'
Write-Host "  title  : $title"
Write-Host "  length : $duration s"
Write-Host "  format : $fmt"
Write-Host "  saving : $media"

$results = @()

function Invoke-Run {
    param([string]$Name, [string[]]$Extra, [string]$Color)

    $template = Join-Path $media "$Name.%(ext)s"
    Get-ChildItem $media -Filter "$Name.*" -ErrorAction SilentlyContinue | Remove-Item -Force

    $log   = Join-Path $logs "$Name.log"
    $clock = [Diagnostics.Stopwatch]::StartNew()

    Write-Host ''
    Write-Host "=== $Name ===" -ForegroundColor $Color
    $cli = @('-f', $fmt, '--no-playlist', '--newline', '--js-runtimes', $JsRuntime,
             '--ffmpeg-location', $ffmpegLoc, '-o', $template) + $Extra + @('--', $Url)
    & $ytdlp @cli *>&1 | Tee-Object -FilePath $log | ForEach-Object {
        if ($_ -match '\d+(\.\d+)?%|Destination|Merging') { Write-Host "  $_" }
    }
    $code = $LASTEXITCODE
    $clock.Stop()

    $dl = Get-ChildItem $media -Filter "$Name.*" |
          Where-Object { $_.Extension -notin '.part', '.ytdl' } |
          Sort-Object Length -Descending | Select-Object -First 1
    if ($code -ne 0 -or -not $dl) {
        Get-Content $log -Tail 15 | ForEach-Object { Write-Host "  $_" -ForegroundColor DarkRed }
        throw "$Name failed (exit $code) - see $log"
    }

    $secs = $clock.Elapsed.TotalSeconds
    $mb   = $dl.Length / 1MB
    $rate = $mb / $secs

    # yt-dlp's own reported average, if it printed one
    $reported = (Select-String -Path $log -Pattern 'at\s+([\d.]+)(K|M|G)iB/s' -AllMatches |
                 Select-Object -Last 1)
    $repTxt = if ($reported) { $reported.Matches[0].Value.Trim() } else { '-' }

    # download-only time: sum every stream's "100% of X MiB in MM:SS" line.
    # excludes merge/remux time, which is what we actually want to compare.
    $dlMiB = 0.0; $dlSec = 0.0
    foreach ($l in Get-Content $log) {
        # "[download] 100% of 1.25GiB in 00:03:46 at 5.66MiB/s"  (HH: optional)
        if ($l -match '100% of\s+([\d.]+)(MiB|GiB) in (?:(\d+):)?(\d+):(\d+)') {
            $v = [double]$Matches[1]; if ($Matches[2] -eq 'GiB') { $v *= 1024 }
            $h = 0; if ($Matches[3]) { $h = [int]$Matches[3] }
            $dlMiB += $v
            $dlSec += ($h * 3600) + ([int]$Matches[4] * 60) + [int]$Matches[5]
        }
    }
    $dlRate = if ($dlSec -gt 0) { $dlMiB / $dlSec } else { 0 }

    $row = [pscustomobject]@{
        Run      = $Name
        DlSec    = [math]::Round($dlSec, 1)
        DlMiBps  = [math]::Round($dlRate, 2)
        WallSec  = [math]::Round($secs, 1)
        SizeMB   = [math]::Round($mb, 1)
        File     = $dl.Name
    }
    $script:results += $row
    $row | Format-List
}

if ($Only -in @('both', 'base')) {
    # single connection, yt-dlp's own downloader
    Invoke-Run -Name 'base' -Color Yellow -Extra @(
        '--concurrent-fragments', '1'
    )
}

if ($Only -in @('both', 'fast')) {
    # Volt fast path: aria2c, 16 connections, ranged requests
    Invoke-Run -Name 'fast' -Color Green -Extra @(
        '--downloader', $aria,
        '--downloader-args', 'aria2c:-x16 -s16 -k1M --file-allocation=none --min-split-size=1M',
        '--concurrent-fragments', '16',
        '--http-chunk-size', '10M'
    )
}

Write-Host ''
Write-Host '=== RESULT ===' -ForegroundColor Cyan
$results | Format-Table -AutoSize

if ($results.Count -eq 2) {
    $b = ($results | Where-Object Run -eq 'base').DlMiBps
    $f = ($results | Where-Object Run -eq 'fast').DlMiBps
    if ($b -gt 0) {
        $gain = [math]::Round($f / $b, 2)
        Write-Host ("fast path is {0}x the baseline  ({1} -> {2} MiB/s download-only)" -f $gain, $b, $f) -ForegroundColor Green
        $line = "{0:yyyy-MM-dd HH:mm} | {1} | {2}p | base {3} MiB/s | fast {4} MiB/s | {5}x" -f (Get-Date), $id, $Height, $b, $f, $gain
        Add-Content -Path (Join-Path $out 'results.txt') -Value $line
        Write-Host "logged -> test\results.txt"
    }
}

Write-Host ''
Write-Host "files kept in: $media" -ForegroundColor DarkGray
