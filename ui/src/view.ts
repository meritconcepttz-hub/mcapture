// What this screen is showing: live or a shot, and the overlays. Kept per
// screen (the client's iPad has its own), remembered between visits.
import { useSyncExternalStore } from "react";

export type Grid = "none" | "thirds" | "golden" | "centre" | "diagonal";
export type Crop = "none" | "4:5" | "1:1" | "9:16" | "16:9" | "2:3" | "5:7";
export type Filter = "all" | "picks" | "rated" | "unrejected";

export interface ViewState {
  mode: "live" | "review";
  shotId: string | null;
  grid: Grid;
  crop: Crop;
  peaking: boolean;
  clipping: boolean;
  sharpMap: boolean;
  ghostId: string | null;
  ghostOpacity: number;
  stage: "grey" | "dark";
  loupe: [number, number] | null;
  compare: boolean;
  filter: Filter;
  /** The person is looking closely: don't jump back to live view. */
  held: boolean;
}

const saved = ["grid", "crop", "peaking", "clipping", "stage", "ghostOpacity", "filter"] as const;

function load(): Partial<ViewState> {
  try {
    return JSON.parse(localStorage.getItem("mcapture.view") || "{}");
  } catch {
    return {};
  }
}

let v: ViewState = {
  mode: "live",
  shotId: null,
  grid: "thirds",
  crop: "none",
  peaking: false,
  clipping: false,
  sharpMap: false,
  ghostId: null,
  ghostOpacity: 0.35,
  stage: "grey",
  loupe: null,
  compare: false,
  filter: "all",
  held: false,
  ...load(),
};
const ls = new Set<() => void>();

export function setView(p: Partial<ViewState> | ((v: ViewState) => Partial<ViewState>)) {
  v = { ...v, ...(typeof p === "function" ? p(v) : p) };
  try {
    localStorage.setItem("mcapture.view", JSON.stringify(Object.fromEntries(saved.map((k) => [k, v[k]]))));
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

export const GRIDS: { value: Grid; text: string }[] = [
  { value: "none", text: "None" },
  { value: "thirds", text: "Thirds" },
  { value: "golden", text: "Golden ratio" },
  { value: "centre", text: "Centre cross" },
  { value: "diagonal", text: "Diagonals" },
];

export const CROPS: { value: Crop; text: string }[] = [
  { value: "none", text: "Full frame" },
  { value: "4:5", text: "4:5 portrait post" },
  { value: "1:1", text: "1:1 square" },
  { value: "9:16", text: "9:16 story or reel" },
  { value: "16:9", text: "16:9 web banner" },
  { value: "2:3", text: "2:3 print" },
  { value: "5:7", text: "5:7 print" },
];
