<#
    Volt Downloader - fetch third-party binaries
    Downloads yt-dlp, ffmpeg and deno into src-tauri\binaries.
    Binaries are NOT committed to git - run this after cloning.

    Usage:
      powershell -ExecutionPolicy Bypass -File scripts\fetch-binaries.ps1
      powershell -ExecutionPolicy Bypass -File scripts\fetch-binaries.ps1 -BundleFfmpeg

    -BundleFfmpeg  copy the ffmpeg found on PATH into binaries\ instead of downloading.
                   For dev, this saves a ~90 MB download. Release builds want the
                   stamped essentials build fetched by the default path.
#>

param([switch]$BundleFfmpeg)

$ErrorActionPreference = 'Stop'
$ProgressPreference   = 'SilentlyContinue'   # much faster Invoke-WebRequest

$root = Split-Path -Parent $PSScriptRoot
$bin  = Join-Path $root 'src-tauri\binaries'
$tmp  = Join-Path $env:TEMP 'volt-bin-fetch'

New-Item -ItemType Directory -Force -Path $bin, $tmp | Out-Null

function Get-File($url, $out) {
    if (Test-Path $out) { Write-Host "  skip (exists): $(Split-Path -Leaf $out)"; return }
    Write-Host "  downloading: $url"
    Invoke-WebRequest -Uri $url -OutFile $out -UseBasicParsing
}

function Expand-Find($zip, $pattern, $dest) {
    $dir = Join-Path $tmp ([IO.Path]::GetFileNameWithoutExtension($zip))
    if (Test-Path $dir) { Remove-Item $dir -Recurse -Force }
    Expand-Archive -Path $zip -DestinationPath $dir -Force
    $f = Get-ChildItem -Path $dir -Recurse -Filter $pattern |
         Where-Object { $_.DirectoryName -match 'bin' } | Select-Object -First 1
    if (-not $f) { $f = Get-ChildItem -Path $dir -Recurse -Filter $pattern | Select-Object -First 1 }
    if (-not $f) { throw "not found in archive: $pattern" }
    Copy-Item $f.FullName (Join-Path $bin $pattern) -Force
    return (Join-Path $bin $pattern)
}

# find a real ffmpeg.exe on this machine (winget Links are symlinks/shim)
function Find-SystemFfmpeg {
    $cmd = Get-Command ffmpeg.exe -ErrorAction SilentlyContinue
    if (-not $cmd) { return $null }
    $item = Get-Item $cmd.Source -ErrorAction SilentlyContinue
    if ($item -and $item.LinkTarget) { return (Resolve-Path $item.LinkTarget -ErrorAction SilentlyContinue).Path }
    $pkg = Get-ChildItem "$env:LOCALAPPDATA\Microsoft\WinGet\Packages" -Directory -ErrorAction SilentlyContinue |
            Where-Object Name -match 'ffmpeg' | Select-Object -First 1
    if ($pkg) {
        $exe = Get-ChildItem $pkg.FullName -Recurse -Filter ffmpeg.exe -ErrorAction SilentlyContinue |
                Select-Object -First 1
        if ($exe) { return $exe.FullName }
    }
    return $cmd.Source
}

Write-Host ''
Write-Host '=== yt-dlp ==='
Get-File 'https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe' (Join-Path $bin 'yt-dlp.exe')

Write-Host ''
Write-Host '=== ffmpeg (shared GPL build: ffmpeg.exe + its DLLs; ffprobe is not used) ==='
$sys = Find-SystemFfmpeg
if (Test-Path (Join-Path $bin 'ffmpeg.exe')) {
    Write-Host '  skip (exists): ffmpeg.exe'
}
elseif ($sys -and $BundleFfmpeg) {
    Write-Host "  copying system ffmpeg: $sys"
    Copy-Item $sys (Join-Path $bin 'ffmpeg.exe') -Force
}
else {
    # BtbN's GitHub release is fast; gyan.dev redirects to a ~20 KB/s host.
    $ffZip = Join-Path $tmp 'ffmpeg.zip'
    Get-File 'https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl-shared.zip' $ffZip
    $dir = Join-Path $tmp 'ffmpeg'
    if (Test-Path $dir) { Remove-Item $dir -Recurse -Force }
    Expand-Archive -Path $ffZip -DestinationPath $dir -Force
    $fbin = Get-ChildItem $dir -Recurse -Directory -Filter bin | Select-Object -First 1
    if (-not $fbin) { throw 'ffmpeg bin folder not found in archive' }
    Copy-Item (Join-Path $fbin.FullName 'ffmpeg.exe') (Join-Path $bin 'ffmpeg.exe') -Force
    Get-ChildItem $fbin.FullName -Filter *.dll | Copy-Item -Destination $bin -Force
}

Write-Host ''
Write-Host '=== deno (JS runtime for YouTube challenges) ==='
$denoZip = Join-Path $tmp 'deno.zip'
Get-File 'https://github.com/denoland/deno/releases/latest/download/deno-x86_64-pc-windows-msvc.zip' $denoZip
Expand-Find $denoZip 'deno.exe' $bin

Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue

Write-Host ''
Write-Host '=== installed ==='
Get-ChildItem $bin -Filter *.exe | ForEach-Object {
    '{0,-14} {1,8:N1} MB' -f $_.Name, ($_.Length / 1MB)
}
Write-Host "target: $bin"
