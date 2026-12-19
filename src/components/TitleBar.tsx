import { Icon } from "./Icon";
import { winClose, winMinimize, winToggleMaximize } from "../lib/window";

export function TitleBar() {
  return (
    <div className="titlebar" data-tauri-drag-region>
      <div className="tb-left" data-tauri-drag-region>
        <span className="tb-mark">
          <Icon name="download" size={13} />
        </span>
        <span className="tb-title">Volt Downloader</span>
        <span className="tb-dot">·</span>
        <span className="tb-sub">Universal Video Downloader</span>
      </div>

      <div className="tb-actions">
        <button className="tb-btn" title="Minimize" onClick={winMinimize}>
          <Icon name="minus" size={14} />
        </button>
        <button className="tb-btn" title="Maximize" onClick={winToggleMaximize}>
          <Icon name="square" size={11} />
        </button>
        <button className="tb-btn close" title="Close" onClick={winClose}>
          <Icon name="close" size={13} />
        </button>
      </div>
    </div>
  );
}
