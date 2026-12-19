export interface FormatInfo {
  id: string;
  ext: string;
  height?: number | null;
  width?: number | null;
  fps?: number | null;
  vcodec?: string | null;
  acodec?: string | null;
  filesize?: number | null;
  tbr?: number | null;
  abr?: number | null;
  language?: string | null;
  formatNote?: string | null;
  protocol?: string | null;
  kind: "video" | "audio" | "muxed";
}

export interface SubtitleInfo {
  code: string;
  name: string;
  auto: boolean;
}

/** One line of a caption track, in seconds from the start of the video. */
export interface Cue {
  start: number;
  end: number;
  text: string;
}

export interface Transcript {
  lang: string;
  auto: boolean;
  cues: Cue[];
  text: string;
  words: number;
  chars: number;
}

export interface VideoInfo {
  id: string;
  title: string;
  uploader?: string | null;
  duration?: number | null;
  thumbnail?: string | null;
  webpageUrl: string;
  platform: string;
  viewCount?: number | null;
  uploadDate?: string | null;
  subtitles: SubtitleInfo[];
  formats: FormatInfo[];
}

/**
 * `interrupted` only exists on the frontend: a job that was still running when
 * the app died. It is resumable, exactly like `paused`.
 */
export type JobStatus =
  | "waiting"
  | "downloading"
  | "merging"
  | "paused"
  | "interrupted"
  | "done"
  | "error"
  | "canceled";

/** Statuses the backend can report. */
export type BackendStatus = "downloading" | "merging" | "paused" | "done" | "error" | "canceled";

export interface JobProgress {
  jobId: string;
  status: BackendStatus;
  phase: string;
  percent: number;
  downloaded: number;
  total: number;
  speed: number;
  eta: number;
  filepath?: string | null;
  error?: string | null;
}

export interface DownloadRequest {
  url: string;
  outDir: string;
  /** Stable per-job id: the temp folder name, so a resume finds the `.part` file. */
  tempId: string;
  mode: "video" | "audio";
  formatId?: string | null;
  audioId?: string | null;
  container: string;
  audioFormat?: string | null;
  audioQuality?: string | null;
  subLang?: string | null;
  subAuto?: boolean;
  expectedBytes?: number | null;
}

export interface DiskInfo {
  root: string;
  free: number;
  total: number;
}

/** Persisted engine preferences (app-data/settings.json). */
export interface Settings {
  /** "" = no browser cookies, otherwise edge/chrome/firefox/brave/... */
  cookiesBrowser: string;
}

/** Everything the user picked in the format panels. */
export interface Selection {
  videoId: string;
  langKey: string;
  audioId: string;
  container: string;
  audioFormat: string;
  audioQuality: string;
  subLang: string;
}

export interface JobEntry {
  id: string;
  jobId: string | null;
  title: string;
  mode: "video" | "audio";
  detail: string;
  req: DownloadRequest;
  status: JobStatus;
  percent: number;
  speed: number;
  eta: number;
  downloaded: number;
  total: number;
  filepath: string | null;
  error: string | null;
  addedAt: number;
  /** Caption tracks seen at analyze time, so Finished rows can fetch a transcript. */
  subs?: SubtitleInfo[];
}
