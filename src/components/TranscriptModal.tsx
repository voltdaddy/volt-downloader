import { useCallback, useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Icon } from "./Icon";
import type { SubtitleInfo, Transcript, VideoInfo } from "../lib/types";

interface Props {
  url: string;
  title: string;
  subs: SubtitleInfo[];
  outDir: string;
  initialLang?: string;
  onClose: () => void;
}

function pickLang(tracks: SubtitleInfo[], prefer?: string): string {
  if (prefer && tracks.some((t) => t.code === prefer)) return prefer;
  const isEn = (t: SubtitleInfo) => /^en(-|$)/i.test(t.code);
  const manualEn = tracks.find((t) => !t.auto && isEn(t));
  const anyEn = tracks.find(isEn);
  return (manualEn ?? anyEn ?? tracks[0])?.code ?? "";
}

function clock(seconds: number): string {
  const s = Math.max(0, Math.floor(seconds));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = s % 60;
  const mm = String(m).padStart(2, "0");
  const ss = String(sec).padStart(2, "0");
  return h > 0 ? `${h}:${mm}:${ss}` : `${mm}:${ss}`;
}

/**
 * Transcript viewer: one caption track, no video download.
 *
 * The text comes from the page's own captions (manual or auto). Because the
 * fetch is backed by a memory cache in Rust, switching language back to one
 * already opened is instant.
 */
export function TranscriptModal({ url, title, subs, outDir, initialLang, onClose }: Props) {
  const [tracks, setTracks] = useState<SubtitleInfo[]>(subs);
  const [lang, setLang] = useState(() => pickLang(subs, initialLang));
  const [data, setData] = useState<Transcript | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [flash, setFlash] = useState<string | null>(null);
  const [stamps, setStamps] = useState(false);
  const [attempt, setAttempt] = useState(0);

  /* Finished rows do not carry the caption list: resolve once, then fetch. */
  useEffect(() => {
    if (subs.length > 0) return;
    let cancelled = false;
    setBusy(true);
    (async () => {
      try {
        const info = await invoke<VideoInfo>("resolve_video", { url });
        if (cancelled) return;
        setTracks(info.subtitles);
        const code = pickLang(info.subtitles, initialLang);
        setLang(code);
        if (!code) setError("This video has no captions.");
      } catch (e) {
        if (!cancelled) setError(String(e));
      } finally {
        if (!cancelled) setBusy(false);
      }
    })();
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [url]);

  /* Fetch whenever the language changes (or Retry is pressed). */
  useEffect(() => {
    if (!lang) return;
    const auto = tracks.find((t) => t.code === lang)?.auto ?? false;
    let cancelled = false;
    setBusy(true);
    setError(null);
    setData(null);
    setFlash(null);

    invoke<Transcript>("fetch_transcript", { url, lang, auto })
      .then((t) => {
        if (!cancelled) setData(t);
      })
      .catch((e) => {
        if (!cancelled) setError(String(e));
      })
      .finally(() => {
        if (!cancelled) setBusy(false);
      });

    return () => {
      cancelled = true;
    };
  }, [url, lang, tracks, attempt]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  useEffect(() => {
    if (!flash) return;
    const t = window.setTimeout(() => setFlash(null), 4000);
    return () => window.clearTimeout(t);
  }, [flash]);

  const body = useMemo(() => {
    if (!data) return "";
    if (!stamps) return data.text;
    return data.cues.map((c) => `${clock(c.start)}  ${c.text}`).join("\n");
  }, [data, stamps]);

  const copy = useCallback(async () => {
    if (!data) return;
    try {
      await invoke("copy_text", { text: data.text });
      setFlash("Copied to clipboard");
    } catch (e) {
      setError(String(e));
    }
  }, [data]);

  const save = useCallback(
    async (kind: "txt" | "srt") => {
      if (!data) return;
      try {
        const path = await invoke<string>("save_transcript", {
          outDir,
          stem: title,
          cues: data.cues,
          kind,
        });
        setFlash(`Saved ${path}`);
      } catch (e) {
        setError(String(e));
      }
    },
    [data, outDir, title]
  );

  const track = tracks.find((t) => t.code === lang);

  return (
    <div className="modal-backdrop" onMouseDown={onClose}>
      <div
        className="modal"
        role="dialog"
        aria-modal="true"
        aria-label="Transcript"
        onMouseDown={(e) => e.stopPropagation()}
      >
        <div className="modal-head">
          <div className="modal-title">
            <Icon name="subtitles" size={16} />
            <span>Transcript</span>
            {track && <span className="pill">{track.auto ? "Auto captions" : "Captions"}</span>}
          </div>
          <button className="icon-btn" onClick={onClose} title="Close (Esc)">
            <Icon name="close" size={16} />
          </button>
        </div>

        <div className="modal-sub" title={title}>
          {title}
        </div>

        <div className="modal-tools">
          {tracks.length > 0 ? (
            <select value={lang} onChange={(e) => setLang(e.target.value)}>
              {tracks.map((t) => (
                <option key={`${t.code}-${t.auto}`} value={t.code}>
                  {t.name}
                  {t.auto ? " (auto)" : ""}
                </option>
              ))}
            </select>
          ) : (
            <span className="muted small">No caption languages</span>
          )}

          <label className="check small">
            <input type="checkbox" checked={stamps} onChange={(e) => setStamps(e.target.checked)} />
            Timestamps
          </label>

          <span className="modal-spacer" />

          {data && (
            <span className="muted small">
              {data.words.toLocaleString()} words · {data.cues.length} lines
            </span>
          )}

          <button className="btn tiny" onClick={copy} disabled={!data}>
            <Icon name="clipboard" size={12} /> Copy
          </button>
          <button className="btn tiny" onClick={() => save("txt")} disabled={!data}>
            Save .txt
          </button>
          <button className="btn tiny primary" onClick={() => save("srt")} disabled={!data}>
            Save .srt
          </button>
        </div>

        {error && (
          <div className="modal-error">
            <span>{error}</span>
            <button className="link" onClick={() => setAttempt((a) => a + 1)}>
              Retry
            </button>
          </div>
        )}

        <pre className="transcript-body">{busy && !data ? "Fetching captions…" : body}</pre>

        <div className="modal-foot">
          <span className="muted small">
            {flash ?? (data ? `Saves into ${outDir}` : "")}
          </span>
        </div>
      </div>
    </div>
  );
}
