import { invoke } from "@tauri-apps/api/core";
import { Icon } from "./Icon";

interface Props {
  url: string;
  setUrl: (v: string) => void;
  /** `raw` lets the paste button analyze text that is not in state yet. */
  onAnalyze: (raw?: string) => void;
  loading: boolean;
  hint: string;
  theme: "dark" | "light";
  onTheme: (t: "dark" | "light") => void;
}

export function UrlBar({ url, setUrl, onAnalyze, loading, hint, theme, onTheme }: Props) {
  const dark = theme === "dark";

  // "Paste & Analyze" only pastes when the field is empty; otherwise the button
  // is just Analyze. The clipboard read happens in Rust, so it also works when
  // the WebView denies clipboard permissions.
  const analyzeClick = async () => {
    if (url.trim()) {
      onAnalyze();
      return;
    }
    try {
      const text = await invoke<string>("read_clipboard");
      const clean = (text ?? "").trim();
      if (clean) {
        setUrl(clean);
        onAnalyze(clean);
        return;
      }
    } catch {
      /* clipboard busy: fall through to the input */
    }
    document.querySelector<HTMLInputElement>(".url-input")?.focus();
  };

  return (
    <div className="urlbar">
      <div className="urlbar-row">
        <div className="url-input-wrap">
          <Icon name="clipboard" size={16} className="url-input-icon" />
          <input
            className="url-input"
            type="text"
            spellCheck={false}
            placeholder="Paste any video link — YouTube, Facebook, Vimeo, TikTok, X, or a direct .mp4 / .m3u8"
            value={url}
            onChange={(e) => setUrl(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") onAnalyze();
            }}
          />
        </div>
        <button
          className="btn primary analyze"
          onClick={analyzeClick}
          disabled={loading}
          title={url.trim() ? "Read this link" : "Paste the link from your clipboard and read it"}
        >
          {loading ? "Analyzing…" : url.trim() ? "Analyze" : "Paste & Analyze"}
        </button>
      </div>

      <div className="urlbar-meta">
        <span className="muted small">{hint}</span>

        <button
          className="theme-toggle"
          onClick={() => onTheme(dark ? "light" : "dark")}
          title={dark ? "Switch to light mode" : "Switch to dark mode"}
        >
          <Icon name={dark ? "moon" : "sun"} size={13} />
          <span>{dark ? "Dark mode" : "Light mode"}</span>
          <span className={`switch ${dark ? "on" : ""}`}>
            <span className="knob" />
          </span>
        </button>
      </div>
    </div>
  );
}
