import { Icon } from "./Icon";
import type { VideoInfo } from "../lib/types";
import { compactCount, humanDuration, platformLabel } from "../lib/format";

interface Props {
  info: VideoInfo | null;
  subLang: string;
  onSubLang: (v: string) => void;
  onTranscript: () => void;
  loading: boolean;
}

function platformIcon(p?: string | null): string {
  const s = (p ?? "").toLowerCase();
  if (s === "facebook") return "facebook";
  if (s === "youtube") return "youtube";
  return "globe";
}

/** A direct file has no uploader; the host is the most useful thing we know. */
function hostOf(url: string): string {
  try {
    return new URL(url).hostname.replace(/^www\./, "");
  } catch {
    return "";
  }
}

export function PreviewCard({ info, subLang, onSubLang, onTranscript, loading }: Props) {
  if (!info) {
    return (
      <section className="panel preview-panel">
        <h2 className="panel-title">
          <Icon name="video" size={15} />
          <span>Media Detected Preview</span>
        </h2>
        <div className="preview-empty">
          <Icon name="globe" size={26} />
          <p>{loading ? "Reading the link…" : "Paste a link above and press Analyze."}</p>
          <span className="muted small">
            YouTube, Facebook, or any other site yt-dlp can read — 1800+ of them
          </span>
        </div>
      </section>
    );
  }

  return (
    <section className="panel preview-panel">
      <h2 className="panel-title">
        <Icon name="video" size={15} />
        <span>Media Detected Preview</span>
      </h2>

      <div className="thumb-wrap">
        {info.thumbnail ? (
          <img className="thumb" src={info.thumbnail} alt="" loading="lazy" />
        ) : (
          <div className="thumb thumb-empty">
            <Icon name="file" size={26} />
            <span>No preview</span>
          </div>
        )}
        {!!info.duration && <span className="thumb-time">{humanDuration(info.duration)}</span>}
        <span className={`thumb-badge ${info.platform}`}>
          <Icon name={platformIcon(info.platform)} size={11} />
          {platformLabel(info.platform)}
        </span>
      </div>

      <h3 className="preview-title" title={info.title}>
        {info.title}
      </h3>

      <div className="preview-sub">
        <span>{info.uploader || hostOf(info.webpageUrl)}</span>
        {!!info.viewCount && <span className="muted"> · {compactCount(info.viewCount)} views</span>}
      </div>

      <label className="field">
        <span className="field-label">
          <Icon name="subtitles" size={12} /> Subtitles
        </span>
        <select value={subLang} onChange={(e) => onSubLang(e.target.value)}>
          <option value="">None</option>
          {info.subtitles.map((s) => (
            <option key={`${s.code}-${s.auto}`} value={s.code}>
              {s.name}
              {s.auto ? " (auto)" : ""}
            </option>
          ))}
        </select>
      </label>

      <button
        className="btn tiny full"
        onClick={onTranscript}
        disabled={loading || info.subtitles.length === 0}
        title={
          info.subtitles.length === 0
            ? "This video has no caption track"
            : "Read the transcript, copy it, or save .txt / .srt"
        }
      >
        <Icon name="subtitles" size={12} />
        {info.subtitles.length === 0 ? "No transcript available" : "Transcript"}
      </button>
    </section>
  );
}
