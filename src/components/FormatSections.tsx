import { Icon } from "./Icon";
import type { FormatInfo, Selection } from "../lib/types";
import type { AudioGroup } from "../lib/format";
import {
  AUDIO_FORMATS,
  AUDIO_QUALITIES,
  audioLabel,
  humanSize,
  isOriginal,
  videoLabel,
} from "../lib/format";

interface Props {
  videos: FormatInfo[];
  groups: AudioGroup[];
  selection: Selection;
  disabled: boolean;
  onChange: (patch: Partial<Selection>) => void;
}

const CONTAINERS = [
  { id: "mp4", label: "MP4", note: "Recommended" },
  { id: "mkv", label: "MKV", note: "" },
  { id: "webm", label: "WebM", note: "" },
];

export function FormatSections({ videos, groups, selection, disabled, onChange }: Props) {
  const selectedVideo = videos.find((f) => f.id === selection.videoId);
  const group = groups.find((g) => g.key === selection.langKey) ?? groups[0];
  const audios = group?.formats ?? [];
  const muxed = selectedVideo?.kind === "muxed";

  const audioFmt = AUDIO_FORMATS.find((f) => f.id === selection.audioFormat) ?? AUDIO_FORMATS[0];
  const lossless = audioFmt.lossless;

  return (
    <>
      <section className="panel">
        <h2 className="panel-title">
          <Icon name="video" size={15} />
          <span>DOWNLOAD VIDEO</span>
          <span className="panel-note">Multiple resolutions &amp; formats</span>
        </h2>

        <div className="seg">
          {CONTAINERS.map((c) => (
            <button
              key={c.id}
              className={`seg-btn ${selection.container === c.id ? "active" : ""}`}
              disabled={disabled}
              onClick={() => onChange({ container: c.id })}
            >
              <Icon name={c.id === "mp4" ? "download" : c.id === "mkv" ? "video" : "play"} size={12} />
              {c.label}
              {c.note && <em>{c.note}</em>}
            </button>
          ))}
        </div>

        <div className="grid-3">
          <label className="field">
            <span className="field-label">Video</span>
            <select
              value={selection.videoId}
              disabled={disabled || videos.length === 0}
              onChange={(e) => onChange({ videoId: e.target.value })}
            >
              {videos.map((f) => (
                <option key={f.id} value={f.id}>
                  {videoLabel(f)} — {humanSize(f.filesize)}
                </option>
              ))}
            </select>
          </label>

          <label className="field">
            <span className="field-label">Audio language</span>
            <select
              value={group?.key ?? ""}
              disabled={disabled || groups.length === 0 || muxed}
              onChange={(e) => {
                const g = groups.find((x) => x.key === e.target.value);
                onChange({ langKey: e.target.value, audioId: g?.formats[0]?.id ?? "" });
              }}
            >
              {groups.length === 0 && <option value="">From the selected video</option>}
              {groups.map((g) => (
                <option key={g.key} value={g.key}>
                  {g.label}
                </option>
              ))}
            </select>
          </label>

          <label className="field">
            <span className="field-label">Audio track</span>
            <select
              value={selection.audioId}
              disabled={disabled || audios.length === 0 || muxed}
              onChange={(e) => onChange({ audioId: e.target.value })}
            >
              {audios.length === 0 && <option value="">Bundled with the video</option>}
              {audios.map((f) => (
                <option key={f.id} value={f.id}>
                  {audioLabel(f)}
                  {isOriginal(f) ? " · original" : ""}
                </option>
              ))}
            </select>
          </label>
        </div>
      </section>

      <section className="panel">
        <h2 className="panel-title">
          <Icon name="music" size={15} />
          <span>DOWNLOAD AUDIO ONLY</span>
          <span className="panel-note">Separate extraction</span>
        </h2>

        <div className="grid-2">
          <label className="field">
            <span className="field-label">Format</span>
            <select
              value={selection.audioFormat}
              disabled={disabled}
              onChange={(e) => onChange({ audioFormat: e.target.value })}
            >
              {AUDIO_FORMATS.map((f) => (
                <option key={f.id} value={f.id}>
                  {f.label}
                </option>
              ))}
            </select>
          </label>

          <label className="field">
            <span className="field-label">Quality</span>
            <select
              value={lossless ? "" : selection.audioQuality}
              disabled={disabled || lossless}
              onChange={(e) => onChange({ audioQuality: e.target.value })}
            >
              {lossless ? (
                <option value="">Lossless</option>
              ) : (
                AUDIO_QUALITIES.map((q, i) => (
                  <option key={q} value={q}>
                    {q.replace("K", "")} kbps{i === 0 ? " (best)" : ""}
                  </option>
                ))
              )}
            </select>
          </label>
        </div>
      </section>
    </>
  );
}
