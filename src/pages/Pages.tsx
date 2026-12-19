import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Icon } from "../components/Icon";
import { JobRow } from "../components/JobRow";
import type { DiskInfo, JobEntry } from "../lib/types";
import { humanSize } from "../lib/format";

interface JobActions {
  onPause: (localId: string) => void;
  onCancel: (localId: string) => void;
  onResume: (localId: string) => void;
  onRetry: (localId: string) => void;
  onReveal: (path: string) => void;
  onRemove: (localId: string) => void;
  onTranscript: (job: JobEntry) => void;
}

interface JobListProps extends JobActions {
  jobs: JobEntry[];
}

function EmptyState({ icon, title, sub }: { icon: string; title: string; sub: string }) {
  return (
    <div className="empty-state">
      <Icon name={icon} size={26} />
      <p>{title}</p>
      <span className="muted small">{sub}</span>
    </div>
  );
}

function Rows({ jobs, ...actions }: JobListProps) {
  return (
    <div className="job-list">
      {jobs.map((j) => (
        <JobRow key={j.id} job={j} {...actions} />
      ))}
    </div>
  );
}

export function QueuePage({ jobs, ...actions }: JobListProps) {
  const pending = jobs.filter((j) => j.status !== "done");
  const running = pending.filter((j) => j.status === "downloading" || j.status === "merging");
  const waiting = pending.filter((j) => j.status === "waiting");
  const resumable = pending.filter((j) => j.status === "paused" || j.status === "interrupted");
  const failed = pending.filter((j) => j.status === "error");

  return (
    <div className="page">
      <div className="page-head">
        <h2>Downloads &amp; Queue</h2>
        <span className="muted small">
          {running.length} running · {waiting.length} waiting · {resumable.length} resumable ·{" "}
          {failed.length} failed
        </span>
      </div>

      {pending.length === 0 ? (
        <EmptyState
          icon="queue"
          title="Nothing in the queue"
          sub="Pick a format and press Download Video, Extract Audio or Add to Queue."
        />
      ) : (
        <Rows jobs={pending} {...actions} />
      )}
    </div>
  );
}

export function FinishedPage({ jobs, ...actions }: JobListProps) {
  const done = jobs.filter((j) => j.status === "done");
  return (
    <div className="page">
      <div className="page-head">
        <h2>Finished</h2>
        <span className="muted small">{done.length} file(s) this session</span>
      </div>
      {done.length === 0 ? (
        <EmptyState
          icon="check"
          title="No finished downloads yet"
          sub="Completed files show up here with a link to the folder."
        />
      ) : (
        <Rows jobs={done} {...actions} />
      )}
    </div>
  );
}

interface SettingsProps {
  theme: "dark" | "light";
  onTheme: (t: "dark" | "light") => void;
  outDir: string;
  onPickDir: () => void;
  disk: DiskInfo | null;
  cookiesBrowser: string;
  onCookies: (browser: string) => void;
}

const BROWSERS: { id: string; label: string }[] = [
  { id: "", label: "No cookies (public videos only)" },
  { id: "edge", label: "Microsoft Edge" },
  { id: "chrome", label: "Google Chrome" },
  { id: "firefox", label: "Firefox" },
  { id: "brave", label: "Brave" },
  { id: "opera", label: "Opera" },
  { id: "vivaldi", label: "Vivaldi" },
  { id: "chromium", label: "Chromium" },
];

export function SettingsPage({
  theme,
  onTheme,
  outDir,
  onPickDir,
  disk,
  cookiesBrowser,
  onCookies,
}: SettingsProps) {
  const [engine, setEngine] = useState("");
  const [updating, setUpdating] = useState(false);
  const [engineMsg, setEngineMsg] = useState<string | null>(null);

  useEffect(() => {
    invoke<string>("yt_dlp_version")
      .then(setEngine)
      .catch(() => {});
  }, []);

  const updateEngine = async () => {
    setUpdating(true);
    setEngineMsg(null);
    try {
      const v = await invoke<string>("update_yt_dlp");
      setEngine(v);
      setEngineMsg(`Updated to ${v}`);
    } catch (e) {
      setEngineMsg(String(e));
    } finally {
      setUpdating(false);
    }
  };

  return (
    <div className="page">
      <div className="page-head">
        <h2>Settings</h2>
      </div>

      <section className="panel">
        <h3 className="settings-title">Appearance</h3>
        <div className="setting-row">
          <div>
            <div className="setting-name">Theme</div>
            <div className="muted small">Dark is the default; light mode is fully supported.</div>
          </div>
          <div className="seg compact">
            <button
              className={`seg-btn ${theme === "dark" ? "active" : ""}`}
              onClick={() => onTheme("dark")}
            >
              <Icon name="moon" size={12} /> Dark
            </button>
            <button
              className={`seg-btn ${theme === "light" ? "active" : ""}`}
              onClick={() => onTheme("light")}
            >
              <Icon name="sun" size={12} /> Light
            </button>
          </div>
        </div>
      </section>

      <section className="panel">
        <h3 className="settings-title">Download location</h3>
        <div className="setting-row">
          <div style={{ minWidth: 0 }}>
            <div className="setting-name">Folder</div>
            <div className="muted small path-text">{outDir}</div>
            {disk && (
              <div className="muted small">
                {humanSize(disk.free, 0)} free of {humanSize(disk.total, 0)} on {disk.root}
              </div>
            )}
          </div>
          <button className="btn" onClick={onPickDir}>
            <Icon name="folder" size={14} /> Change…
          </button>
        </div>
      </section>

      <section className="panel">
        <h3 className="settings-title">Site access</h3>
        <div className="setting-row">
          <div style={{ minWidth: 0 }}>
            <div className="setting-name">Cookies from your browser</div>
            <div className="muted small">
              Anything public (YouTube, most news sites, direct links) needs nothing. Sites that hide
              the video behind a login — Vimeo, Instagram, private Facebook, X — work when Volt reads
              the session your browser already has. Your password never leaves the browser; only the
              cookie store is read. Close the browser first: Windows locks that file while it runs.
              <br />
              Firefox is the reliable choice: newer Chrome/Edge/Brave builds encrypt cookies with
              Windows App-Bound Encryption, which yt-dlp cannot decrypt yet.
            </div>
          </div>
          <label className="field" style={{ minWidth: 220 }}>
            <select value={cookiesBrowser} onChange={(e) => onCookies(e.target.value)}>
              {BROWSERS.map((b) => (
                <option key={b.id} value={b.id}>
                  {b.label}
                </option>
              ))}
            </select>
          </label>
        </div>
        <div className="setting-row">
          <div>
            <div className="setting-name">Supported sites</div>
            <div className="muted small">
              Volt hands the link to yt-dlp's extractor database — 1800+ sites including Vimeo,
              TikTok, X, Reddit, Twitch clips, Dailymotion, SoundCloud, Bilibili and plain
              <code>.mp4/.m3u8</code> links. DRM-protected services (Netflix, Prime, Disney+) are not
              supported and never will be.
            </div>
          </div>
          <span className="chip">Universal</span>
        </div>
      </section>

      <section className="panel">
        <h3 className="settings-title">Download engine</h3>
        <div className="setting-row">
          <div style={{ minWidth: 0 }}>
            <div className="setting-name">yt-dlp {engine && <span className="muted small">· {engine}</span>}</div>
            <div className="muted small">
              Every site is handled by yt-dlp; when a site changes, a newer build fixes it. The update
              goes to <code>%APPDATA%\com.volt.downloader\bin</code> and is used from then on — the
              bundled copy stays as a fallback.
            </div>
            {engineMsg && (
              <div className={engineMsg.startsWith("Updated") ? "muted small" : "alert small"}>
                {engineMsg}
              </div>
            )}
          </div>
          <button className="btn" onClick={updateEngine} disabled={updating}>
            <Icon name="download" size={14} /> {updating ? "Checking…" : "Check for update"}
          </button>
        </div>
      </section>

      <section className="panel">
        <h3 className="settings-title">Interruptions</h3>
        <div className="setting-row">
          <div>
            <div className="setting-name">Pause / Resume</div>
            <div className="muted small">
              Pause stops yt-dlp and keeps the <code>.part</code> file in{" "}
              <code>&lt;folder&gt;\.volt-tmp\&lt;job&gt;</code>. Resume starts from the exact byte it
              stopped at.
            </div>
          </div>
          <span className="chip">Byte-exact</span>
        </div>
        <div className="setting-row">
          <div>
            <div className="setting-name">Crash, power cut, lost internet</div>
            <div className="muted small">
              The queue is written to disk as it changes. On the next launch those jobs come back as
              <strong> Interrupted</strong> with a Resume button — same command, same temp folder.
            </div>
          </div>
          <span className="chip">Auto-detected</span>
        </div>
        <div className="setting-row">
          <div>
            <div className="setting-name">Cancel / Discard</div>
            <div className="muted small">
              The only actions that delete data: Cancel stops a running job and removes its partial
              file, Discard removes a paused job.
            </div>
          </div>
          <span className="chip">Deletes .part</span>
        </div>
      </section>

      <section className="panel">
        <h3 className="settings-title">Engine</h3>
        <div className="setting-row">
          <div>
            <div className="setting-name">Queue</div>
            <div className="muted small">
              One transfer at a time — a single YouTube stream already saturates the link, so Extra
              jobs in parallel only slow each other down.
            </div>
          </div>
          <span className="chip">1 at a time</span>
        </div>
        <div className="setting-row">
          <div>
            <div className="setting-name">Transport</div>
            <div className="muted small">
              Direct HTTPS transfer through yt-dlp (no proxy, no re-encode). ffmpeg only remuxes or
              extracts audio.
            </div>
          </div>
          <span className="chip">Native</span>
        </div>
        <div className="setting-row">
          <div>
            <div className="setting-name">Merging</div>
            <div className="muted small">
              Streams are remuxed with ffmpeg (<code>-c copy</code>) — no quality loss, no re-encode.
            </div>
          </div>
          <span className="chip">Lossless</span>
        </div>
        <div className="setting-row">
          <div>
            <div className="setting-name">Disk check</div>
            <div className="muted small">
              Before a job starts, the estimated size is compared with free space (256 MB headroom).
            </div>
          </div>
          <span className="chip">Pre-flight</span>
        </div>
      </section>

      <section className="panel">
        <h3 className="settings-title">About</h3>
        <div className="setting-row">
          <div>
            <div className="setting-name">Volt Downloader 0.1.0</div>
            <div className="muted small">Rust core · Tauri 2 · yt-dlp · ffmpeg · deno</div>
          </div>
        </div>
        <div className="setting-row">
          <div>
            <div className="setting-name">Legal</div>
            <div className="muted small">
              Download only what you own or have permission to save. Volt does not bypass DRM,
              paywalls or private access, and it is not affiliated with YouTube, Meta or any site it
              can read. Bundled engines: yt-dlp (Unlicense), ffmpeg (LGPL/GPL build), deno (MIT).
            </div>
          </div>
          <span className="chip">Your responsibility</span>
        </div>
      </section>
    </div>
  );
}
