import { useEffect, useRef, useState } from "react";
import { getState, rate, send, stars, useApp } from "./api";
import { getView, goLive, setView, showShot, useView } from "./view";
import { Sidebar, ShareSheet } from "./components/Sidebar";
import { Bar } from "./components/Bar";
import { Viewer } from "./components/Viewer";
import { Readout } from "./components/Readout";
import { Filmstrip, visible } from "./components/Filmstrip";
import { Inspector } from "./components/Inspector";
import { SettingsSheet } from "./components/SettingsSheet";

// How long a new shot stays on screen before live view comes back.
const REVIEW_MS = 3000;

export function App() {
  const role = useApp((s) => s.role);
  const toasts = useApp((s) => s.toasts);
  const inspector = useView((v) => v.inspector);
  const [settings, setSettings] = useState(false);
  const [share, setShare] = useState(false);
  const [side, setSide] = useState(false);
  useAutoReview();
  useKeys(() => setSettings(true));
  useEffect(() => {
    if (role === "client") setView({ mode: "review" });
  }, [role]);
  // The mSuite menu is mLibrary's own script; it fills in its button once the page is drawn.
  useEffect(() => {
    if (role !== "operator" || document.querySelector("script[data-suite-js]")) return;
    const s = document.createElement("script");
    s.src = "/suite.js";
    s.dataset.suiteJs = "";
    document.body.appendChild(s);
  }, [role]);

  const inApp = navigator.userAgent.includes("mCapture");
  return (
    <div className={`app role-${role} ${inspector ? "with-panel" : ""} ${side ? "side-open" : ""} ${inApp ? "in-app" : ""}`} onClick={(e) => side && (e.target as HTMLElement).closest(".side") === null && setSide(false)}>
      {role === "operator" && <Sidebar onSettings={() => setSettings(true)} onShare={() => setShare(true)} />}
      <main>
        <Bar onMenu={() => setSide(true)} />
        {role === "operator" && <UpdateBar />}
        <Viewer />
        <Readout />
        <Filmstrip />
      </main>
      {inspector && <Inspector />}
      <div className="toasts" aria-live="polite">
        {toasts.map((t) => (
          <div key={t.id} className={`toast toast-${t.level}`} role={t.level === "error" ? "alert" : "status"}>
            {t.text}
          </div>
        ))}
      </div>
      {role === "operator" && <SettingsSheet open={settings} onClose={() => setSettings(false)} />}
      {role === "operator" && <ShareSheet open={share} onClose={() => setShare(false)} />}
    </div>
  );
}

/** A newer version is installed: offer the restart, never force it. */
function UpdateBar() {
  const update = useApp((s) => s.update);
  const [later, setLater] = useState(false);
  if (!update || later) return null;
  return (
    <div className="updatebar" role="status">
      <span>
        mCapture {update} is installed. Restart to use it, or it starts next time you open mCapture.
      </span>
      <button className="btn outline small" onClick={() => setLater(true)}>
        Later
      </button>
      <button className="btn small" onClick={() => send({ t: "restart" })}>
        Restart now
      </button>
    </div>
  );
}

/** Each new shot takes the viewer for a moment, then live view returns,
 * unless the person has started looking at it. */
function useAutoReview() {
  const arrivals = useApp((s) => s.arrivals);
  const last = useApp((s) => s.lastArrived);
  const role = useApp((s) => s.role);
  const held = useView((v) => v.held);
  const timer = useRef<number>();
  useEffect(() => {
    if (!arrivals || !last) return;
    const v = getView();
    if (role === "client") {
      if (!v.held) setView({ shotId: last });
      return;
    }
    if (v.mode === "review" && v.held) return;
    setView({ mode: "review", shotId: last, zoom: null, held: false });
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => {
      const now = getView();
      if (now.mode === "review" && !now.held && getState().status.phase === "connected") goLive();
    }, REVIEW_MS);
  }, [arrivals]); // eslint-disable-line
  useEffect(() => {
    if (held) window.clearTimeout(timer.current);
  }, [held]);
}

function useKeys(openSettings: () => void) {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement;
      if (t.closest("input, textarea, select, dialog[open], [role=menu]")) return;
      if (e.metaKey || e.ctrlKey) {
        if (e.key === ",") (openSettings(), e.preventDefault());
        return;
      }
      if (e.altKey) return;
      const s = getState();
      const v = getView();
      const operator = s.role === "operator";
      const shots = visible(s.shots, v.filter);
      const curId = v.shotId ?? s.shots[s.shots.length - 1]?.id;
      const cur = shots.findIndex((x) => x.id === curId);
      const shot = shots[cur];
      const reviewing = v.mode === "review" || !operator;
      switch (e.key) {
        case " ":
          if (operator && !t.closest("button")) (send({ t: "capture" }), e.preventDefault());
          break;
        case "l":
        case "L":
          if (operator) v.mode === "live" ? shot && showShot(shot.id) : goLive();
          break;
        case "f":
        case "F":
          if (reviewing && shot) rate(shot.id, shot.pick === 1 ? 0 : 1), setView({ held: true });
          break;
        case "Backspace":
        case "Delete":
          if (reviewing && shot) rate(shot.id, shot.pick === -1 ? 0 : -1), setView({ held: true });
          break;
        case "0":
        case "1":
        case "2":
        case "3":
        case "4":
        case "5":
          if (reviewing && shot) stars(shot.id, Number(e.key)), setView({ held: true });
          break;
        case "z":
        case "Z":
          if (shot) setView({ mode: "review", shotId: shot.id, zoom: v.zoom ? null : shot.af, held: true });
          break;
        case "p":
        case "P":
          setView({ peaking: !v.peaking });
          break;
        case "c":
        case "C":
          setView({ clipping: !v.clipping });
          break;
        case "g":
        case "G":
          setView({ grid: !v.grid });
          break;
        case "h":
        case "H":
          setView({ histogram: !v.histogram });
          break;
        case "i":
        case "I":
          setView({ inspector: !v.inspector });
          break;
        case "ArrowLeft":
        case "ArrowRight": {
          const n = shots[cur + (e.key === "ArrowLeft" ? -1 : 1)] ?? (v.mode === "live" ? shots[shots.length - 1] : undefined);
          if (n) showShot(n.id);
          e.preventDefault();
          break;
        }
        case "Escape":
          if (v.zoom) setView({ zoom: null });
          else if (operator && v.mode === "review") goLive();
          break;
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [openSettings]);
}
