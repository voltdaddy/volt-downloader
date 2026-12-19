import { Icon } from "./Icon";
import type { DiskInfo } from "../lib/types";
import { humanSize } from "../lib/format";

export type Page = "download" | "queue" | "finished" | "settings";
export type Source = "youtube" | "facebook" | "universal";

interface Props {
  page: Page;
  source: Source;
  queueCount: number;
  doneCount: number;
  disk: DiskInfo | null;
  outDir: string;
  onPage: (p: Page) => void;
  onSource: (s: Source) => void;
  onHome: () => void;
}

const SOURCES: { id: Source; label: string; icon: string }[] = [
  { id: "universal", label: "Universal (Any Site)", icon: "globe" },
  { id: "youtube", label: "YouTube", icon: "youtube" },
  { id: "facebook", label: "Facebook", icon: "facebook" },
];

export function Sidebar({
  page,
  source,
  queueCount,
  doneCount,
  disk,
  outDir,
  onPage,
  onSource,
  onHome,
}: Props) {
  return (
    <aside className="sidebar">
      <button className="brand" onClick={onHome} title="Back to the dashboard">
        <span className="brand-mark">
          <Icon name="download" size={18} />
        </span>
        <span className="brand-name">Volt Downloader</span>
      </button>

      <nav className="nav">
        {SOURCES.map((s) => (
          <button
            key={s.id}
            className={`nav-item ${s.id} ${page === "download" && source === s.id ? "active" : ""}`}
            onClick={() => onSource(s.id)}
          >
            <Icon name={s.icon} size={16} />
            <span>{s.label}</span>
          </button>
        ))}

        <div className="nav-sep" />

        <button
          className={`nav-item ${page === "queue" ? "active" : ""}`}
          onClick={() => onPage("queue")}
        >
          <Icon name="queue" size={16} />
          <span>Downloads &amp; Queue</span>
          {queueCount > 0 && <span className="nav-badge">{queueCount}</span>}
        </button>

        <button
          className={`nav-item ${page === "finished" ? "active" : ""}`}
          onClick={() => onPage("finished")}
        >
          <Icon name="check" size={16} />
          <span>Finished</span>
          {doneCount > 0 && <span className="nav-badge">{doneCount}</span>}
        </button>

        <button
          className={`nav-item ${page === "settings" ? "active" : ""}`}
          onClick={() => onPage("settings")}
        >
          <Icon name="settings" size={16} />
          <span>Settings</span>
        </button>
      </nav>

      <div className="sidebar-foot">
        <div className="disk-line" title={outDir}>
          <Icon name="folder" size={11} />
          <span className="disk-path">{outDir || "…"}</span>
        </div>
        <div className="disk-meta">
          {disk ? `${disk.root} · ${humanSize(disk.free, 0)} free` : ""}
        </div>
        {disk && disk.total > 0 && (
          <div className="disk-bar">
            <div
              className="disk-bar-fill"
              style={{ width: `${Math.min(100, ((disk.total - disk.free) / disk.total) * 100)}%` }}
            />
          </div>
        )}
      </div>
    </aside>
  );
}
