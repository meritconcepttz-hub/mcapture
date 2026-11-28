export type Phase = "idle" | "connecting" | "pairing" | "confirming" | "connected" | "reconnecting" | "error";

export interface Status {
  phase: Phase;
  host: string;
  model: string;
  serial: string;
  error: string;
  pairCode: string;
  liveView: boolean;
  busy: boolean;
  af: [number, number];
  lvSize: [number, number];
}

export interface Opt {
  value: number | string;
  text: string;
}

export interface Prop {
  key: string;
  code: number;
  label: string;
  value: number | string;
  text: string;
  writable: boolean;
  options: Opt[];
}

export interface Analysis {
  histR: number[];
  histG: number[];
  histB: number[];
  histL: number[];
  highlights: number;
  shadows: number;
  mean: number;
  exposure: "under" | "ok" | "over";
  grid: number[];
  cols: number;
  rows: number;
  focusScore: number;
  bestScore: number;
  bestAt: [number, number];
  verdict: "sharp" | "check" | "soft";
  note: string;
}

export interface Exif {
  camera: string;
  lens: string;
  shutter: string;
  aperture: string;
  iso: string;
  focal: string;
  ev: string;
  taken: string;
  width: number;
  height: number;
}

export interface ShotFile {
  name: string;
  kind: string;
  size: number;
}

export interface Shot {
  id: string;
  seq: number;
  name: string;
  cameraName: string;
  files: ShotFile[];
  arrived: string;
  exif: Exif;
  analysis: Analysis | null;
  af: [number, number];
  rating: number;
  pick: number;
  label: string;
  note: string;
  status: "incoming" | "ready" | "error";
  hasPreview: boolean;
  previewW: number;
  previewH: number;
  ver: number;
  tag: string;
}

export interface Settings {
  lastHost: string;
  project: string;
  naming: string;
  reviewSeconds: number;
  autofocusOnCapture: boolean;
  lightroomFolder: string;
  writeXmp: boolean;
}

export interface Share {
  on: boolean;
  url: string;
  error: string;
}

export interface Found {
  name: string;
  host: string;
  port: number;
  paired: boolean | null;
  via: string;
}

export interface Toast {
  id: number;
  level: "info" | "ok" | "warn" | "error";
  text: string;
}
