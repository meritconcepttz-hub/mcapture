// What this screen is showing. Kept per screen (the client's iPad has its
// own), and the viewing choices are remembered between visits.
import { useSyncExternalStore } from "react";

export type Crop = "none" | "4:5" | "1:1" | "9:16" | "16:9" | "2:3";

export interface ViewState {
  mode: "live" | "review";
  shotId: string | null;
  grid: boolean;
  crop: Crop;
  peaking: boolean;
  clipping: boolean;
  histogram: boolean;
  /** A shot shown faintly over live view, to match a series. */
  ghostId: string | null;
  inspector: boolean;
  /** Zoomed to 100% around this point of the shot. */
  zoom: [number, number] | null;
  /** Which shots the filmstrip shows. */
  filter: "all" | "favorites" | "rated";
  /** The person chose this shot: don't jump back to live view. */
  held: boolean;
}

const saved = ["grid", "crop", "peaking", "clipping", "histogram", "inspector"] as const;

function load(): Partial<ViewState> {
  try {
    return JSON.parse(localStorage.getItem("mcapture.view2") || "{}");
  } catch {
    return {};
  }
}

let v: ViewState = {
  mode: "live",
  shotId: null,
  grid: true,
  crop: "none",
  peaking: false,
  clipping: false,
  histogram: true,
  ghostId: null,
  inspector: false,
  zoom: null,
  filter: "all",
  held: false,
  ...load(),
};
const ls = new Set<() => void>();

export function setView(p: Partial<ViewState> | ((v: ViewState) => Partial<ViewState>)) {
  v = { ...v, ...(typeof p === "function" ? p(v) : p) };
  try {
    localStorage.setItem("mcapture.view2", JSON.stringify(Object.fromEntries(saved.map((k) => [k, v[k]]))));
  } catch {
    /* private mode */
  }
  ls.forEach((l) => l());
}

export function getView() {
  return v;
}

export function useView<T>(sel: (v: ViewState) => T): T {
  return useSyncExternalStore(
    (l) => {
      ls.add(l);
      return () => ls.delete(l);
    },
    () => sel(v),
  );
}

export const CROPS: { value: Crop; text: string }[] = [
  { value: "none", text: "None" },
  { value: "4:5", text: "4:5 Portrait" },
  { value: "1:1", text: "1:1 Square" },
  { value: "9:16", text: "9:16 Story" },
  { value: "16:9", text: "16:9 Wide" },
  { value: "2:3", text: "2:3 Print" },
];

/** Show the live view. */
export const goLive = () => setView({ mode: "live", zoom: null, held: false });
/** Show a shot and keep it on screen. */
export const showShot = (id: string) => setView({ mode: "review", shotId: id, zoom: null, held: true });
