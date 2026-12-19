import { Icon } from "./Icon";
import type { DiskInfo, JobEntry } from "../lib/types";
import { humanEta, humanSize, humanSpeed } from "../lib/format";

interface Props {
  outDir: string;
  onPickDir: () => void;
  disk: DiskInfo | null;
  active: JobEntry | null;
  canVideo: boolean;
  canAudio: boolean;
  onDownloadVideo: () => void;
  onExtractAudio: () => void;
  onAddQueue: () => void;
}

export function FooterBar({
  outDir,
  onPickDir,
  disk,
  active,
  canVideo,
  canAudio,
  onDownloadVideo,
  onExtractAudio,
  onAddQueue,
}: Props) {
  return (
    <div className="footer">
      <div className="footer-left">
        <div className="save-row">
          <span className="muted small">Save to</span>
          <button className="save-path" onClick={onPickDir} title="Change download folder">
            <Icon name="folder" size={14} />
            <span>{outDir || "Choose a folder…"}</span>
          </button>
          <span className="muted tiny">
            {disk ? `${disk.root} · ${humanSize(disk.free, 0)} free` : ""}
          </span>
        </div>

        <div className="progress-row">
          <span className="progress-label">
            {active ? (
              <>
                <strong>{humanSpeed(active.speed)}</strong>
                <span className="muted"> · ETA {humanEta(active.eta)}</span>
              </>
            ) : (
              <span className="muted">Idle</span>
            )}
          </span>
          <div className="bar">
            <div
              className={`bar-fill ${active?.status === "error" ? "err" : ""}`}
              style={{ width: `${active ? Math.min(100, active.percent) : 0}%` }}
            />
          </div>
          <span className="progress-pct muted tiny">
            {active ? `${active.percent.toFixed(0)}%` : "0%"}
          </span>
        </div>
      </div>

      <div className="footer-actions">
        <button className="btn primary" onClick={onDownloadVideo} disabled={!canVideo}>
          <Icon name="download" size={14} /> Download Video
        </button>
        <button className="btn" onClick={onExtractAudio} disabled={!canAudio}>
          <Icon name="music" size={14} /> Extract Audio
        </button>
        <button className="btn" onClick={onAddQueue} disabled={!canVideo}>
          <Icon name="queue" size={14} /> Add to Queue
        </button>
      </div>
    </div>
  );
}
