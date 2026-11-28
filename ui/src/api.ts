// The one connection to the engine, and the state the interface draws from.
import { useSyncExternalStore } from "react";
import type { Found, Prop, Settings, Share, Shot, Status, Toast } from "./types";

export interface AppState {
  online: boolean;
  role: "operator" | "client";
  platform: string;
  status: Status;
  props: Prop[];
  shots: Shot[];
  settings: Settings;
  projects: string[];
  folder: string;
  share: Share;
  transfers: Record<string, { done: number; total: number }>;
  found: Found[] | null;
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
  found: null,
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

/** A URL for a shot's preview, thumbnail or original. */
export function media(shot: Shot, kind: "preview.jpg" | "thumb.jpg" | "original" | "loupe", extra = "") {
  const q = new URLSearchParams();
  q.set("v", String(shot.ver));
  if (key) q.set("k", key);
  return `/media/${shot.id}/${kind}?${q}${extra}`;
}

export function send(msg: Record<string, unknown>) {
  if (socket?.readyState === WebSocket.OPEN) socket.send(JSON.stringify(msg));
}

export function toast(level: Toast["level"], text: string) {
  const id = toastId++;
  set((s) => ({ toasts: [...s.toasts.slice(-3), { id, level, text }] }));
  setTimeout(() => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })), level === "error" ? 9000 : 5000);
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
  });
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
        return {
          shots: upsert(s.shots, shot),
          transfers,
          ...(arrived ? { arrivals: s.arrivals + 1, lastArrived: shot.id } : {}),
        };
      });
      break;
    }
    case "transfer":
      set((s) => ({ transfers: { ...s.transfers, [m.id]: { done: m.done, total: m.total } } }));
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
    set({ online: false });
    setTimeout(connect, 1000);
  };
}

export function discover() {
  set({ searching: true, found: null });
  send({ t: "discover" });
}
