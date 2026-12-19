import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { TitleBar } from "./components/TitleBar";
import { Sidebar, type Page, type Source } from "./components/Sidebar";
import { UrlBar } from "./components/UrlBar";
import { PreviewCard } from "./components/PreviewCard";
import { FormatSections } from "./components/FormatSections";
import { FooterBar } from "./components/FooterBar";
import { JobRow } from "./components/JobRow";
import { TranscriptModal } from "./components/TranscriptModal";
import { Icon } from "./components/Icon";
import { FinishedPage, QueuePage, SettingsPage } from "./pages/Pages";
import { buildLists, videoLabel, audioLabel, platformLabel, AUDIO_FORMATS } from "./lib/format";
import { isTauri } from "./lib/window";
import type {
  DiskInfo,
  DownloadRequest,
  JobEntry,
  JobProgress,
  JobStatus,
  Selection,
  Settings,
  SubtitleInfo,
  VideoInfo,
} from "./lib/types";

const DEFAULT_SELECTION: Selection = {
  videoId: "",
  langKey: "",
  audioId: "",
  container: "mp4",
  audioFormat: "mp3",
  audioQuality: "320K",
  subLang: "",
};

/** Shape written to queue.json (a subset of JobEntry). */
interface PersistedJob {
  id: string;
  title: string;
  mode: "video" | "audio";
  detail: string;
  req: DownloadRequest;
  status: string;
  filepath?: string | null;
  error?: string | null;
  addedAt?: number;
  subs?: SubtitleInfo[];
}

function restoreJob(raw: PersistedJob): JobEntry | null {
  if (!raw || !raw.req) return null;
  if (raw.status === "canceled") return null;

  const wasLive =
    raw.status === "downloading" || raw.status === "merging" || raw.status === "waiting";

  return {
    id: raw.id,
    jobId: null,
    title: raw.title || "Untitled",
    mode: raw.mode === "audio" ? "audio" : "video",
    detail: raw.detail || "",
    req: raw.req,
    status: wasLive ? "interrupted" : (raw.status as JobStatus),
    percent: 0,
    speed: 0,
    eta: 0,
    downloaded: 0,
    total: 0,
    filepath: raw.filepath ?? null,
    error: raw.error ?? null,
    addedAt: raw.addedAt ?? Date.now(),
    subs: raw.subs ?? [],
  };
}

export default function App() {
  /* ---------- navigation (with a real back stack) ---------- */
  const [page, setPage] = useState<Page>("download");
  const pageRef = useRef<Page>("download");
  const historyRef = useRef<Page[]>([]);

  const goPage = useCallback((p: Page) => {
    if (p === pageRef.current) return;
    historyRef.current.push(pageRef.current);
    pageRef.current = p;
    setPage(p);
  }, []);

  const goBack = useCallback(() => {
    const prev = historyRef.current.pop() ?? "download";
    pageRef.current = prev;
    setPage(prev);
  }, []);

  const [source, setSource] = useState<Source>("universal");
  const [theme, setTheme] = useState<"dark" | "light">(() => {
    const saved = localStorage.getItem("volt-theme");
    return saved === "light" ? "light" : "dark";
  });

  const [url, setUrl] = useState("");
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [info, setInfo] = useState<VideoInfo | null>(null);
  const [selection, setSelection] = useState<Selection>(DEFAULT_SELECTION);
  const [transcriptFor, setTranscriptFor] = useState<{
    url: string;
    title: string;
    subs: SubtitleInfo[];
    lang?: string;
  } | null>(null);

  const [outDir, setOutDir] = useState("");
  const [disk, setDisk] = useState<DiskInfo | null>(null);
  const [cookiesBrowser, setCookiesBrowser] = useState("");

  const [jobs, setJobs] = useState<JobEntry[]>([]);
  const [hydrated, setHydrated] = useState(false);
  const startingRef = useRef(false);

  const jobsRef = useRef<JobEntry[]>([]);
  useEffect(() => {
    jobsRef.current = jobs;
  }, [jobs]);

  /* ---------- theme ---------- */
  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    localStorage.setItem("volt-theme", theme);
  }, [theme]);

  /* ---------- mouse back button / Alt+Left ---------- */
  useEffect(() => {
    const onUp = (e: MouseEvent) => {
      if (e.button === 3) {
        e.preventDefault();
        goBack();
      }
    };
    const onAux = (e: MouseEvent) => {
      if (e.button === 3) e.preventDefault();
    };
    const onKey = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement | null;
      const typing =
        !!t && (t.tagName === "INPUT" || t.tagName === "SELECT" || t.tagName === "TEXTAREA");
      if (!typing && e.altKey && e.key === "ArrowLeft") {
        e.preventDefault();
        goBack();
      }
    };
    window.addEventListener("mouseup", onUp);
    window.addEventListener("auxclick", onAux);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("mouseup", onUp);
      window.removeEventListener("auxclick", onAux);
      window.removeEventListener("keydown", onKey);
    };
  }, [goBack]);

  /* ---------- restore the queue from disk ---------- */
  useEffect(() => {
    invoke<PersistedJob[]>("load_jobs")
      .then((saved) => {
        const restored = (saved ?? [])
          .map(restoreJob)
          .filter((j): j is JobEntry => j !== null);
        if (!restored.length) return;
        // merge: a job added while the queue was still loading must not be lost
        setJobs((prev) => {
          const known = new Set(prev.map((j) => j.id));
          return [...restored.filter((j) => !known.has(j.id)), ...prev];
        });
      })
      .catch(() => {
        /* first run: no queue file yet */
      })
      .finally(() => setHydrated(true));
  }, []);

  /* ---------- persist on any status / path change (not on every tick) ---------- */
  const saveSig = useMemo(
    () => jobs.map((j) => `${j.id}:${j.status}:${j.filepath ?? ""}:${j.error ?? ""}`).join("|"),
    [jobs]
  );

  useEffect(() => {
    if (!hydrated) return;
    const timer = setTimeout(() => {
      const payload = jobsRef.current.map((j) => ({
        id: j.id,
        title: j.title,
        mode: j.mode,
        detail: j.detail,
        req: j.req,
        status: j.status,
        filepath: j.filepath,
        error: j.error,
        addedAt: j.addedAt,
        subs: j.subs,
      }));
      invoke("save_jobs", { jobs: payload }).catch(() => {});
    }, 250);
    return () => clearTimeout(timer);
  }, [saveSig, hydrated]);

  /* ---------- disk + default folder ---------- */
  useEffect(() => {
    invoke<string>("default_download_dir")
      .then(setOutDir)
      .catch(() => setOutDir(""));
  }, []);

  /* ---------- engine settings (cookie source) ---------- */
  useEffect(() => {
    invoke<Settings>("get_settings")
      .then((s) => setCookiesBrowser(s?.cookiesBrowser ?? ""))
      .catch(() => {
        /* first run: no settings file yet */
      });
  }, []);

  const changeCookies = useCallback((browser: string) => {
    setCookiesBrowser(browser);
    invoke("save_settings", { value: { cookiesBrowser: browser } }).catch((e) => setError(String(e)));
  }, []);

  const doneCount = useMemo(() => jobs.filter((j) => j.status === "done").length, [jobs]);

  const refreshDisk = useCallback(() => {
    invoke<DiskInfo>("disk_info", { path: outDir })
      .then(setDisk)
      .catch(() => setDisk(null));
  }, [outDir]);

  useEffect(() => {
    refreshDisk();
  }, [refreshDisk, doneCount]);

  /* ---------- progress stream ---------- */
  useEffect(() => {
    const un = listen<JobProgress>("job-progress", (e) => {
      const p = e.payload;

      if (p.status === "canceled") {
        setJobs((prev) => prev.filter((j) => j.jobId !== p.jobId));
        return;
      }

      setJobs((prev) =>
        prev.map((j) =>
          j.jobId === p.jobId
            ? {
                ...j,
                status: p.status,
                percent: p.percent,
                speed: p.speed,
                eta: p.eta,
                downloaded: p.downloaded,
                total: p.total,
                filepath: p.filepath ?? j.filepath,
                error: p.error ?? null,
              }
            : j
        )
      );
    });
    return () => {
      un.then((f) => f());
    };
  }, []);

  /* ---------- queue: start the next waiting job ---------- */
  useEffect(() => {
    const running = jobs.some((j) => j.status === "downloading" || j.status === "merging");
    const next = jobs.find((j) => j.status === "waiting");
    if (running || !next || startingRef.current) return;

    startingRef.current = true;
    (async () => {
      try {
        const jobId = await invoke<string>("start_download", { req: next.req });
        setJobs((prev) =>
          prev.map((j) => (j.id === next.id ? { ...j, jobId, status: "downloading" } : j))
        );
      } catch (e) {
        setJobs((prev) =>
          prev.map((j) => (j.id === next.id ? { ...j, status: "error", error: String(e) } : j))
        );
      } finally {
        startingRef.current = false;
      }
    })();
  }, [jobs]);

  /* ---------- analyze ---------- */
  const applyDefaults = useCallback((v: VideoInfo) => {
    const { videos, groups } = buildLists(v);
    const top = videos.find((f) => f.kind !== "muxed") ?? videos[0];
    const g = groups[0];
    const audio = g?.formats.find((f) => f.acodec?.startsWith("mp4a")) ?? g?.formats[0];

    setSelection((s) => ({
      ...s,
      videoId: top?.id ?? "",
      langKey: g?.key ?? "",
      audioId: audio?.id ?? "",
    }));
  }, []);

  const analyze = useCallback(async (raw?: string) => {
    const target = (raw ?? url).trim();
    if (!target) return;
    setLoading(true);
    setError(null);
    try {
      const v = await invoke<VideoInfo>("resolve_video", { url: target });
      setInfo(v);
      applyDefaults(v);
      // show the clean link, not the sentence the user pasted
      if (v.webpageUrl) setUrl(v.webpageUrl);
    } catch (e) {
      setInfo(null);
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, [url, applyDefaults]);

  /* ---------- selection helpers ---------- */
  const lists = useMemo(() => buildLists(info), [info]);
  const selectedVideo = lists.videos.find((f) => f.id === selection.videoId);
  const muxed = selectedVideo?.kind === "muxed";
  const activeGroup = lists.groups.find((g) => g.key === selection.langKey) ?? lists.groups[0];
  const selectedAudio = activeGroup?.formats.find((f) => f.id === selection.audioId);

  const patchSelection = useCallback((patch: Partial<Selection>) => {
    setSelection((s) => ({ ...s, ...patch }));
  }, []);

  /* ---------- enqueue ---------- */
  const buildRequest = useCallback(
    (mode: "video" | "audio", tempId: string): DownloadRequest | null => {
      if (!info || !outDir.trim()) return null;
      const audioFmt = AUDIO_FORMATS.find((f) => f.id === selection.audioFormat);
      const sub = info.subtitles.find((s) => s.code === selection.subLang);

      const expected =
        mode === "video"
          ? (selectedVideo?.filesize ?? null) && (selectedVideo!.filesize! + (muxed ? 0 : selectedAudio?.filesize ?? 0))
          : selectedAudio?.filesize ?? null;

      return {
        url: info.webpageUrl,
        outDir,
        tempId,
        mode,
        formatId: mode === "video" ? selection.videoId : selection.audioId || selection.videoId,
        audioId: mode === "video" && !muxed ? selection.audioId : null,
        container: selection.container,
        audioFormat: mode === "audio" ? selection.audioFormat : null,
        audioQuality: mode === "audio" && !audioFmt?.lossless ? selection.audioQuality : null,
        subLang: selection.subLang || null,
        subAuto: !!sub?.auto,
        expectedBytes: expected,
      };
    },
    [info, outDir, selection, muxed, selectedVideo, selectedAudio]
  );

  const enqueue = useCallback(
    (mode: "video" | "audio", goToQueue = false) => {
      if (!info) return;
      const localId = `job-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
      const req = buildRequest(mode, localId);
      if (!req) return;

      const detail =
        mode === "video"
          ? `${selectedVideo ? videoLabel(selectedVideo) : "Best"} → .${selection.container}`
          : `${selection.audioFormat.toUpperCase()} · ${selection.audioQuality.replace("K", " kbps")}`;

      const entry: JobEntry = {
        id: localId,
        jobId: null,
        title: info.title,
        mode,
        detail,
        req,
        status: "waiting",
        percent: 0,
        speed: 0,
        eta: 0,
        downloaded: 0,
        total: 0,
        filepath: null,
        error: null,
        addedAt: Date.now(),
        subs: info.subtitles,
      };

      setJobs((prev) => [...prev, entry]);
      if (goToQueue) goPage("queue");
    },
    [buildRequest, info, selectedVideo, selection, goPage]
  );

  /* ---------- job actions ---------- */
  const pauseJob = useCallback((localId: string) => {
    const job = jobsRef.current.find((j) => j.id === localId);
    if (job?.jobId) invoke("pause_job", { jobId: job.jobId }).catch((e) => setError(String(e)));
  }, []);

  const cancelJob = useCallback((localId: string) => {
    const job = jobsRef.current.find((j) => j.id === localId);
    if (!job) return;

    const live = job.status === "downloading" || job.status === "merging";
    if (live && job.jobId) {
      // the backend kills the tree, deletes the partials and reports "canceled"
      invoke("cancel_job", { jobId: job.jobId }).catch((e) => setError(String(e)));
      return;
    }

    invoke("clear_partials", { outDir: job.req.outDir, tempId: job.req.tempId }).catch(() => {});
    setJobs((prev) => prev.filter((j) => j.id !== localId));
  }, []);

  const resumeJob = useCallback((localId: string) => {
    setJobs((prev) =>
      prev.map((j) =>
        j.id === localId ? { ...j, status: "waiting", percent: 0, error: null } : j
      )
    );
  }, []);

  const removeJob = useCallback((localId: string) => {
    const job = jobsRef.current.find((j) => j.id === localId);
    if (job) {
      invoke("clear_partials", { outDir: job.req.outDir, tempId: job.req.tempId }).catch(() => {});
    }
    setJobs((prev) => prev.filter((j) => j.id !== localId));
  }, []);

  const revealPath = useCallback((path: string) => {
    invoke("reveal_path", { path }).catch((e) => setError(String(e)));
  }, []);

  const openTranscriptForJob = useCallback((job: JobEntry) => {
    setTranscriptFor({
      url: job.req.url,
      title: job.title,
      subs: job.subs ?? [],
      lang: job.req.subLang ?? undefined,
    });
  }, []);

  const openTranscriptForInfo = useCallback(() => {
    if (!info) return;
    setTranscriptFor({
      url: info.webpageUrl,
      title: info.title,
      subs: info.subtitles,
      lang: selection.subLang || undefined,
    });
  }, [info, selection.subLang]);

  const pickDir = useCallback(async () => {
    if (!isTauri) return;
    try {
      const picked = await open({
        directory: true,
        multiple: false,
        title: "Choose download folder",
      });
      if (typeof picked === "string" && picked) setOutDir(picked);
    } catch (e) {
      setError(String(e));
    }
  }, []);

  /* ---------- derived ---------- */
  const pendingJobs = useMemo(() => jobs.filter((j) => j.status !== "done"), [jobs]);
  const activeJob =
    jobs.find((j) => j.status === "downloading" || j.status === "merging") ?? null;
  const queueCount = pendingJobs.length;
  const ready = outDir.trim().length > 0;
  const canVideo = !!info && !!selection.videoId && ready;
  // Sites that only serve one muxed file still allow audio extraction —
  // yt-dlp runs ffmpeg on the video stream and keeps the audio.
  const canAudio =
    !!info && ready && (lists.groups.length > 0 ? !!selection.audioId : !!selection.videoId);

  const hint = info
    ? [
        platformLabel(info.platform),
        `${lists.videos.length} video${lists.videos.length === 1 ? "" : "s"}`,
        lists.groups.length
          ? `${lists.groups.length} audio language${lists.groups.length === 1 ? "" : "s"}`
          : null,
      ]
        .filter(Boolean)
        .join(" · ")
    : "YouTube, Facebook or any other site yt-dlp supports (1800+)";

  const jobActions = {
    onPause: pauseJob,
    onCancel: cancelJob,
    onResume: resumeJob,
    onRetry: resumeJob,
    onReveal: revealPath,
    onRemove: removeJob,
    onTranscript: openTranscriptForJob,
  };

  return (
    <div className="app">
      <TitleBar />

      <div className="shell">
        <Sidebar
          page={page}
          source={source}
          queueCount={queueCount}
          doneCount={doneCount}
          disk={disk}
          outDir={outDir}
          onPage={goPage}
          onSource={(s) => {
            setSource(s);
            goPage("download");
          }}
          onHome={() => {
            setSource("universal");
            goPage("download");
          }}
        />

        <main className="main">
          {page === "download" && (
            <>
              <UrlBar
                url={url}
                setUrl={setUrl}
                onAnalyze={analyze}
                loading={loading}
                hint={hint}
                theme={theme}
                onTheme={setTheme}
              />

              {error && (
                <div className="alert">
                  <span>{error}</span>
                  <button className="link" onClick={() => setError(null)}>
                    Dismiss
                  </button>
                </div>
              )}

              <div className="split">
                <PreviewCard
                  info={info}
                  subLang={selection.subLang}
                  onSubLang={(v) => patchSelection({ subLang: v })}
                  onTranscript={openTranscriptForInfo}
                  loading={loading}
                />

                <div className="right-col">
                  <FormatSections
                    videos={lists.videos}
                    groups={lists.groups}
                    selection={selection}
                    disabled={!info || loading}
                    onChange={patchSelection}
                  />

                  {pendingJobs.length > 0 && (
                    <section className="panel">
                      <h2 className="panel-title">
                        <Icon name="queue" size={15} />
                        <span>ACTIVE DOWNLOADS</span>
                        <button className="panel-note link" onClick={() => goPage("queue")}>
                          {pendingJobs.length} in queue · view all
                        </button>
                      </h2>
                      <div className="job-list">
                        {pendingJobs.slice(0, 3).map((j) => (
                          <JobRow key={j.id} job={j} {...jobActions} />
                        ))}
                      </div>
                    </section>
                  )}

                  {selectedAudio && !muxed && (
                    <div className="summary muted small">
                      Video {selectedVideo ? videoLabel(selectedVideo) : "—"} + audio{" "}
                      {audioLabel(selectedAudio)}
                    </div>
                  )}
                </div>
              </div>

              <FooterBar
                outDir={outDir}
                onPickDir={pickDir}
                disk={disk}
                active={activeJob}
                canVideo={canVideo}
                canAudio={canAudio}
                onDownloadVideo={() => enqueue("video")}
                onExtractAudio={() => enqueue("audio")}
                onAddQueue={() => enqueue("video", true)}
              />
            </>
          )}

          {page === "queue" && <QueuePage jobs={jobs} {...jobActions} />}

          {page === "finished" && <FinishedPage jobs={jobs} {...jobActions} />}

          {page === "settings" && (
            <SettingsPage
              theme={theme}
              onTheme={setTheme}
              outDir={outDir}
              onPickDir={pickDir}
              disk={disk}
              cookiesBrowser={cookiesBrowser}
              onCookies={changeCookies}
            />
          )}
        </main>
      </div>

      {transcriptFor && (
        <TranscriptModal
          url={transcriptFor.url}
          title={transcriptFor.title}
          subs={transcriptFor.subs}
          outDir={outDir}
          initialLang={transcriptFor.lang}
          onClose={() => setTranscriptFor(null)}
        />
      )}
    </div>
  );
}
