import type { FormatInfo, VideoInfo } from "./types";

export const KIB = 1024;
export const MIB = KIB * 1024;
export const GIB = MIB * 1024;

export function humanSize(bytes?: number | null, digits = 1): string {
  if (!bytes || bytes <= 0) return "—";
  if (bytes >= GIB) return `${(bytes / GIB).toFixed(2)} GB`;
  if (bytes >= MIB) return `${(bytes / MIB).toFixed(digits)} MB`;
  if (bytes >= KIB) return `${(bytes / KIB).toFixed(0)} KB`;
  return `${bytes} B`;
}

export function humanSpeed(bps?: number | null): string {
  if (!bps || bps <= 0) return "—";
  return `${(bps / MIB).toFixed(1)} MB/s`;
}

export function humanEta(sec?: number | null): string {
  if (!sec || sec <= 0 || !isFinite(sec)) return "—";
  const m = Math.floor(sec / 60);
  const s = Math.floor(sec % 60);
  return m > 0 ? `${m}m ${s}s` : `${s}s`;
}

export function humanDuration(sec?: number | null): string {
  if (!sec || sec <= 0) return "";
  const h = Math.floor(sec / 3600);
  const m = Math.floor((sec % 3600) / 60);
  const s = Math.floor(sec % 60);
  return h > 0
    ? `${h}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`
    : `${m}:${String(s).padStart(2, "0")}`;
}

export function compactCount(n?: number | null): string {
  if (!n || n <= 0) return "";
  if (n >= 1_000_000_000) return `${(n / 1_000_000_000).toFixed(1)}B`;
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`;
  if (n >= 1_000) return `${(n / 1_000).toFixed(1)}K`;
  return String(n);
}

/** DASH/HTTPS streams only — m3u8 duplicates only add noise. */
export function usable(f: FormatInfo): boolean {
  const p = (f.protocol ?? "").toLowerCase();
  return !p.includes("m3u8") && !p.includes("mhtml");
}

/**
 * Some sites (and any direct .mp4/.m3u8 link) only offer one kind of stream.
 * Filtering HLS duplicates is only safe while something else is left.
 */
function preferNonHls(list: FormatInfo[]): FormatInfo[] {
  const clean = list.filter(usable);
  return clean.length ? clean : list;
}

export function codecName(v?: string | null): string {
  if (!v) return "";
  if (v.startsWith("av01")) return "AV1";
  if (v.startsWith("avc1")) return "H.264";
  if (v.startsWith("vp9") || v.startsWith("vp09")) return "VP9";
  if (v.startsWith("mp4a")) return "AAC";
  if (v.startsWith("opus")) return "Opus";
  if (v.startsWith("vorbis")) return "Vorbis";
  return v.split(".")[0];
}

export function videoLabel(f: FormatInfo): string {
  const fps = f.fps && f.fps > 30 ? `${Math.round(f.fps)}` : "";
  const muxed = f.kind === "muxed" ? "muxed" : "";
  // Vertical clips (Shorts, Reels, TikTok) report the tall side as height, so
  // "1920p" would be nonsense — name the short side, the way people do.
  const shortSide = f.height && f.width && f.height > f.width ? f.width : f.height;
  if (!shortSide) {
    const ext = f.ext ? f.ext.toUpperCase() : "";
    return ext ? `${ext} file · original` : (f.formatNote ?? "Original file");
  }
  return [`${shortSide}p${fps}`, codecName(f.vcodec), f.ext, muxed].filter(Boolean).join(" · ");
}

/** "streamable" → "Streamable", "generic" → "Website", "youtube" → "YouTube" */
export function platformLabel(p?: string | null): string {
  const s = (p ?? "").trim().toLowerCase();
  if (!s) return "Website";
  if (s === "youtube") return "YouTube";
  if (s === "facebook") return "Facebook";
  if (s === "generic") return "Website";
  return s.charAt(0).toUpperCase() + s.slice(1);
}

/** "English (US) original (default)" → "English (US)"; "Hebrew, medium" → "Hebrew" */
export function langLabel(f: FormatInfo): string {
  const head = (f.formatNote ?? "").split(",")[0] ?? "";
  const cleaned = head
    .replace(/\s*\(original\)/gi, "")
    .replace(/\s*original\s*\(default\)/gi, "")
    .replace(/\s*\(default\)/gi, "")
    .trim();
  return cleaned || f.language || "Unknown";
}

export function isOriginal(f: FormatInfo): boolean {
  return /original/i.test(f.formatNote ?? "");
}

export function audioLabel(f: FormatInfo): string {
  const kbps = f.abr ? `${Math.round(f.abr)} kbps` : "";
  // HLS renditions carry their quality in format_note ("English, high") and
  // have no bitrate; when a real bitrate exists the note is just noise.
  const note = (f.formatNote ?? "").trim();
  const hint = !f.abr && note.includes(",") ? note.split(",").slice(1).join(",").trim() : "";
  const parts = [kbps, hint, codecName(f.acodec), f.ext].filter(Boolean);
  return parts.length > 1 ? parts.join(" · ") : (parts[0] ?? "Audio");
}

/** AV1 (smallest) → H.264 (most compatible) → VP9 */
export function codecRank(f: FormatInfo): number {
  const c = f.vcodec ?? "";
  if (c.startsWith("av01")) return 0;
  if (c.startsWith("avc1")) return 1;
  return 2;
}

export interface AudioGroup {
  key: string;
  label: string;
  original: boolean;
  formats: FormatInfo[];
}

function groupAudio(formats: FormatInfo[]): AudioGroup[] {
  const map = new Map<string, AudioGroup>();
  for (const f of formats) {
    const key = f.language ?? langLabel(f);
    let g = map.get(key);
    if (!g) {
      g = { key, label: langLabel(f), original: false, formats: [] };
      map.set(key, g);
    }
    if (isOriginal(f)) {
      g.original = true;
      g.label = `${langLabel(f)} (original)`;
    }
    g.formats.push(f);
  }
  const list = [...map.values()];
  // best first: real bitrates when the site gives them, otherwise the
  // "high/medium/low" hint that HLS renditions carry in format_note
  const hint = (f: FormatInfo) => {
    const n = (f.formatNote ?? "").toLowerCase();
    return n.includes("high") ? 3 : n.includes("medium") ? 2 : n.includes("low") ? 1 : 0;
  };
  for (const g of list) g.formats.sort((a, b) => (b.abr ?? 0) - (a.abr ?? 0) || hint(b) - hint(a));
  list.sort((a, b) => Number(b.original) - Number(a.original) || a.label.localeCompare(b.label));
  return list;
}

export interface FormatLists {
  videos: FormatInfo[];
  groups: AudioGroup[];
}

export function buildLists(info?: VideoInfo | null): FormatLists {
  const formats = info?.formats ?? [];
  // A direct file link has no height and no separate streams: keep it visible
  // as the one "muxed" choice instead of showing an empty picker.
  const videoish = formats.filter((f) => f.kind !== "audio" && (f.height || f.kind === "muxed"));
  const videos = preferNonHls(videoish).sort(
    (a, b) =>
      (b.height ?? 0) - (a.height ?? 0) ||
      Number(a.kind === "muxed") - Number(b.kind === "muxed") ||
      codecRank(a) - codecRank(b) ||
      (b.tbr ?? 0) - (a.tbr ?? 0)
  );
  const audio = formats.filter((f) => f.kind === "audio");
  return { videos, groups: groupAudio(preferNonHls(audio)) };
}

export const AUDIO_FORMATS = [
  { id: "mp3", label: "MP3", lossless: false },
  { id: "m4a", label: "M4A (AAC)", lossless: false },
  { id: "opus", label: "OPUS", lossless: false },
  { id: "wav", label: "WAV (lossless)", lossless: true },
  { id: "flac", label: "FLAC (lossless)", lossless: true },
] as const;

export const AUDIO_QUALITIES = ["320K", "256K", "192K", "128K"] as const;
