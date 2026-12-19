import { memo } from "react";
import { Icon } from "./Icon";
import type { JobEntry } from "../lib/types";
import { humanEta, humanSize, humanSpeed } from "../lib/format";

interface Props {
  job: JobEntry;
  onPause: (localId: string) => void;
  onCancel: (localId: string) => void;
  onResume: (localId: string) => void;
  onRetry: (localId: string) => void;
  onReveal: (path: string) => void;
  onRemove: (localId: string) => void;
  onTranscript?: (job: JobEntry) => void;
}

const LABEL: Record<string, string> = {
  waiting: "Queued",
  downloading: "Downloading",
  merging: "Merging",
  paused: "Paused",
  interrupted: "Interrupted",
  done: "Finished",
  error: "Failed",
  canceled: "Canceled",
};

export const JobRow = memo(function JobRow({
  job,
  onPause,
  onCancel,
  onResume,
  onRetry,
  onReveal,
  onRemove,
  onTranscript,
}: Props) {
  const running = job.status === "downloading" || job.status === "merging";
  const queued = job.status === "waiting";
  const resumable = job.status === "paused" || job.status === "interrupted";

  return (
    <div className={`job ${job.status}`}>
      <span className="job-icon">
        <Icon name={job.mode === "audio" ? "music" : "video"} size={15} />
      </span>

      <div className="job-main">
        <div className="job-top">
          <span className="job-title" title={job.title}>
            {job.title}
          </span>
          <span className={`job-status ${job.status}`}>{LABEL[job.status]}</span>
        </div>

        <div className="job-detail">
          <span className="muted small">{job.detail}</span>
          {running && (
            <span className="muted small">
              {" "}
              · {humanSpeed(job.speed)} · {humanSize(job.downloaded)} / {humanSize(job.total)} · ETA{" "}
              {humanEta(job.eta)}
            </span>
          )}
          {job.status === "paused" && (
            <span className="muted small"> · partial file kept, resume continues from here</span>
          )}
          {job.status === "interrupted" && (
            <span className="muted small"> · app closed mid-download, resume continues from here</span>
          )}
          {job.status === "error" && job.error && <span className="err-text"> · {job.error}</span>}
        </div>

        {(running || queued || resumable) && (
          <div className="bar thin">
            <div className="bar-fill" style={{ width: `${Math.min(100, job.percent)}%` }} />
          </div>
        )}

        {job.status === "done" && job.filepath && (
          <button className="link" onClick={() => onReveal(job.filepath as string)}>
            <Icon name="external" size={11} /> {job.filepath}
          </button>
        )}
      </div>

      <div className="job-actions">
        {running && (
          <button className="btn tiny" onClick={() => onPause(job.id)} title="Pause and keep the partial file">
            <Icon name="minus" size={12} /> Pause
          </button>
        )}

        {resumable && (
          <button className="btn tiny primary" onClick={() => onResume(job.id)} title="Continue where it stopped">
            <Icon name="play" size={11} /> Resume
          </button>
        )}

        {job.status === "error" && (
          <button className="btn tiny" onClick={() => onRetry(job.id)} title="Try the same job again">
            <Icon name="play" size={11} /> Retry
          </button>
        )}

        {(running || queued) && (
          <button className="btn tiny ghost" onClick={() => onCancel(job.id)} title="Stop and delete the partial file">
            <Icon name="cancel" size={12} /> Cancel
          </button>
        )}

        {resumable && (
          <button className="btn tiny ghost" onClick={() => onRemove(job.id)} title="Discard this job and its partial file">
            <Icon name="trash" size={12} /> Discard
          </button>
        )}

        {job.status === "done" && onTranscript && (
          <button
            className="btn tiny ghost"
            onClick={() => onTranscript(job)}
            title="Transcript — read, copy, save .txt / .srt"
          >
            <Icon name="subtitles" size={13} />
          </button>
        )}

        {(job.status === "done" || job.status === "error" || job.status === "canceled") && (
          <button className="btn tiny ghost" onClick={() => onRemove(job.id)} title="Remove from list">
            <Icon name="trash" size={13} />
          </button>
        )}
      </div>
    </div>
  );
});
