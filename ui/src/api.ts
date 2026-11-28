// The one connection to the engine, and the state the interface draws from.
import { useSyncExternalStore } from "react";
import type { Found, Prop, Settings, Share, Shot, Status, Toast } from "./types";

export interface Project {
  name: string;
  count: number;
}

export interface AppState {
  online: boolean;
  role: "operator" | "client";
  platform: string;
  status: Status;
  props: Prop[];
  shots: Shot[];
  settings: Settings;
  projects: Project[];
  folder: string;
  share: Share;
  transfers: Record<string, { done: number; total: number }>;
  found: Found[];
  /** Cameras on a USB cable. */
  usb: Found[];
  appVersion: string;
  /** Installed from the App Store, which updates it. */
  store: boolean;
  /** A newer version installed and waiting for a restart. */
  update: string | null;
  searching: boolean;
  toasts: Toast[];
  /** Bumped each time a new shot finishes arriving. */
  arrivals: number;
  lastArrived: string | null;
}

const initial: AppState = {
  online: false,
  role: "operator",
  platform: "",
  status: { phase: "idle", host: "", model: "", serial: "", error: "", pairCode: "", liveView: false, busy: false, af: [0.5, 0.5], lvSize: [0, 0] },
  props: [],
  shots: [],
  settings: { lastHost: "", project: "", naming: "{project}_{seq}", reviewSeconds: 3, autofocusOnCapture: true, lightroomFolder: "", writeXmp: true },
  projects: [],
  folder: "",
  share: { on: false, url: "", error: "" },
  transfers: {},
  found: [],
  usb: [],
  appVersion: "",
  store: false,
  update: null,
  searching: false,
  toasts: [],
  arrivals: 0,
  lastArrived: null,
};

let state = initial;
const listeners = new Set<() => void>();
const frameListeners = new Set<(jpeg: Blob) => void>();
let socket: WebSocket | null = null;
let toastId = 1;
let helloSeen = false;

function set(patch: Partial<AppState> | ((s: AppState) => Partial<AppState>)) {
  const p = typeof patch === "function" ? patch(state) : patch;
  state = { ...state, ...p };
  listeners.forEach((l) => l());
}

export function getState() {
  return state;
}

export function useApp<T>(select: (s: AppState) => T): T {
  return useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    () => select(state),
  );
}

export function onFrame(f: (jpeg: Blob) => void) {
  frameListeners.add(f);
  return () => {
    frameListeners.delete(f);
  };
}

const key = new URLSearchParams(location.search).get("k");

/** A URL for a shot's preview, thumbnail, original or a 100% crop. */
export function media(shot: Shot, kind: "preview.jpg" | "thumb.jpg" | "original" | "loupe", extra = "") {
  const q = new URLSearchParams();
  q.set("v", String(shot.ver));
  if (key) q.set("k", key);
  return `/media/${shot.id}/${kind}?${q}${extra}`;
}

// Messages sent before the connection is open wait for it.
let pending: string[] = [];

export function send(msg: Record<string, unknown>) {
  const text = JSON.stringify(msg);
  if (socket?.readyState === WebSocket.OPEN) socket.send(text);
  else pending.push(text);
}

export function toast(level: Toast["level"], text: string) {
  const id = toastId++;
  set((s) => ({ toasts: [...s.toasts.slice(-2), { id, level, text }] }));
  setTimeout(() => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })), level === "error" ? 8000 : 4000);
}

/** Open a shot (or, with app "folder", the project's folder) in another app on the Mac. */
export async function openIn(app: string, id = "") {
  const r = await fetch("/api/open", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ id, app }) }).catch(() => null);
  if (!r?.ok) {
    const j = await r?.json().catch(() => ({}));
    toast("warn", j?.error || "That app is not on this Mac.");
  }
}

function upsert(shots: Shot[], shot: Shot) {
  const i = shots.findIndex((s) => s.id === shot.id);
  if (i < 0) return [...shots, shot];
  const next = shots.slice();
  next[i] = shot;
  return next;
}

function hello(m: any) {
  set({
    online: true,
    role: m.role ?? state.role,
    platform: m.platform ?? state.platform,
    status: m.status ?? state.status,
    props: m.props ?? [],
    shots: m.shots ?? [],
    settings: m.settings ?? state.settings,
    projects: m.projects ?? [],
    folder: m.folder ?? "",
    share: m.share ?? state.share,
    usb: m.usb ?? state.usb,
    appVersion: m.appVersion ?? state.appVersion,
    store: m.store ?? state.store,
    update: m.update ?? state.update,
  });
  // Reconnect to the last camera by itself, once, when the app opens.
  if (!helloSeen && state.role === "operator" && state.status.phase === "idle" && state.settings.lastHost) {
    send({ t: "connect", host: state.settings.lastHost, quiet: true });
  }
  helloSeen = true;
}

function onMessage(m: any) {
  switch (m.t) {
    case "hello":
      hello(m);
      break;
    case "project":
      hello({ ...m, role: state.role });
      break;
    case "status":
      set({ status: m.status });
      break;
    case "props":
      set({ props: m.props });
      break;
    case "shot": {
      const shot: Shot = m.shot;
      set((s) => {
        const before = s.shots.find((x) => x.id === shot.id);
        const arrived = shot.status === "ready" && before?.status !== "ready";
        const transfers = { ...s.transfers };
        if (shot.status !== "incoming") delete transfers[shot.id];
        const projects = !before ? s.projects.map((p) => (p.name === s.settings.project ? { ...p, count: p.count + 1 } : p)) : s.projects;
        return {
          shots: upsert(s.shots, shot),
          transfers,
          projects,
          ...(arrived ? { arrivals: s.arrivals + 1, lastArrived: shot.id } : {}),
        };
      });
      break;
    }
    case "transfer":
      set((s) => ({ transfers: { ...s.transfers, [m.id]: { done: m.done, total: m.total } } }));
      break;
    case "update":
      set({ update: m.version });
      break;
    case "usb":
      set({ usb: m.cameras });
      break;
    case "discovered":
      set({ found: m.cameras, searching: false });
      break;
    case "share":
      set({ share: m.share });
      break;
    case "toast":
      toast(m.level, m.text);
      break;
  }
}

export function connect() {
  const proto = location.protocol === "https:" ? "wss" : "ws";
  const ws = new WebSocket(`${proto}://${location.host}/ws${key ? `?k=${encodeURIComponent(key)}` : ""}`);
  ws.binaryType = "blob";
  socket = ws;
  ws.onopen = () => {
    const queued = pending;
    pending = [];
    queued.forEach((t) => ws.send(t));
  };
  ws.onmessage = (ev) => {
    if (typeof ev.data === "string") {
      try {
        onMessage(JSON.parse(ev.data));
      } catch {
        /* ignore malformed */
      }
    } else {
      const b = ev.data as Blob;
      // First byte is the message kind (1 = live view JPEG).
      const jpeg = b.slice(1, b.size, "image/jpeg");
      frameListeners.forEach((f) => f(jpeg));
    }
  };
  ws.onclose = () => {
    set({ online: false, searching: false });
    setTimeout(connect, 1000);
  };
}

export function discover() {
  if (state.searching) return;
  set({ searching: true });
  send({ t: "discover" });
}

/** Tap to focus: move the focus point there and focus. */
export function focusAt(x: number, y: number) {
  send({ t: "afPoint", x, y });
  if (state.props.find((p) => p.key === "focus")?.value !== 1) send({ t: "autofocus" });
}

export function rate(id: string, pick: number) {
  send({ t: "rate", id, pick });
}

/** Stars, 0 to 5 (0 clears them). */
export function stars(id: string, rating: number) {
  send({ t: "rate", id, rating });
}
