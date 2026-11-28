import { useEffect, useRef, useState } from "react";
import { getState, send, useApp } from "./api";
import { getView, setView, useView } from "./view";
import { TopBar } from "./components/TopBar";
import { Stage, openLoupe } from "./components/Stage";
import { Readout } from "./components/Readout";
import { Panel } from "./components/Panel";
import { Filmstrip, visible } from "./components/Filmstrip";
import { SettingsDialog } from "./components/SettingsDialog";

export function App() {
  const role = useApp((s) => s.role);
  const toasts = useApp((s) => s.toasts);
  const [settings, setSettings] = useState(false);
  useAutoReview();
  useKeys(() => setSettings(true));
  useEffect(() => {
    if (role === "client") setView({ mode: "review" });
  }, [role]);

  return (
    <div className={`app role-${role}`}>
      <TopBar onSettings={() => setSettings(true)} />
      <div className="work">
        <div className="center">
          <Stage />
          <Readout />
          <Filmstrip />
        </div>
        <Panel />
      </div>
      <div className="toasts" aria-live="polite">
        {toasts.map((t) => (
          <div key={t.id} className={`toast toast-${t.level}`} role={t.level === "error" ? "alert" : "status"}>
            {t.text}
          </div>
        ))}
      </div>
      <SettingsDialog open={settings} onClose={() => setSettings(false)} />
    </div>
  );
}

/** Each new shot takes the stage for a few seconds, then live view returns
 * (unless the person is looking at it closely). */
function useAutoReview() {
  const arrivals = useApp((s) => s.arrivals);
  const last = useApp((s) => s.lastArrived);
  const seconds = useApp((s) => s.settings.reviewSeconds);
  const role = useApp((s) => s.role);
  const held = useView((v) => v.held);
  const timer = useRef<number>();
  useEffect(() => {
    if (!arrivals || !last) return;
    const v = getView();
    // A client screen always follows the newest shot unless they picked one.
    if (role === "client") {
      if (!v.held) setView({ shotId: last });
      return;
    }
    if (v.mode === "review" && v.held) return;
    setView({ mode: "review", shotId: last, loupe: null, held: false });
    window.clearTimeout(timer.current);
    if (seconds > 0) {
      timer.current = window.setTimeout(() => {
        const now = getView();
        if (now.mode === "review" && !now.held && getState().status.phase === "connected") setView({ mode: "live" });
      }, seconds * 1000);
    }
  }, [arrivals]); // eslint-disable-line
  useEffect(() => {
    if (held) window.clearTimeout(timer.current);
  }, [held]);
}

function useKeys(openSettings: () => void) {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement;
      if (t.closest("input, textarea, select, dialog[open]")) return;
      if (e.metaKey || e.ctrlKey || e.altKey) {
        if (e.key === "," && e.metaKey) (openSettings(), e.preventDefault());
        return;
      }
      const s = getState();
      const v = getView();
      const operator = s.role === "operator";
      const shots = visible(s.shots, v.filter);
      const cur = shots.findIndex((x) => x.id === (v.shotId ?? s.shots[s.shots.length - 1]?.id));
      const shot = shots[cur];
      const rate = (p: Record<string, unknown>) => shot && (send({ t: "rate", id: shot.id, ...p }), setView({ held: true }));
      switch (e.key) {
        case " ":
          if (operator && !t.closest("button")) (send({ t: "capture" }), e.preventDefault());
          break;
        case "l":
        case "L":
          if (operator) setView({ mode: v.mode === "live" ? "review" : "live", loupe: null, held: v.mode === "live" });
          break;
        case "f":
        case "F":
          if (operator) send({ t: "autofocus" });
          break;
        case "z":
        case "Z":
          openLoupe();
          break;
        case "p":
        case "P":
          setView({ peaking: !v.peaking });
          break;
        case "c":
        case "C":
          setView({ clipping: !v.clipping });
          break;
        case "b":
        case "B":
          setView({ compare: !v.compare, held: true });
          break;
        case "g":
        case "G": {
          const order = ["none", "thirds", "golden", "centre", "diagonal"] as const;
          setView({ grid: order[(order.indexOf(v.grid) + 1) % order.length] });
          break;
        }
        case "ArrowLeft":
        case "ArrowRight": {
          const n = shots[cur + (e.key === "ArrowLeft" ? -1 : 1)];
          if (n) setView({ mode: "review", shotId: n.id, held: true, loupe: null });
          e.preventDefault();
          break;
        }
        case "0":
        case "1":
        case "2":
        case "3":
        case "4":
        case "5":
          rate({ rating: Number(e.key) });
          break;
        case "x":
        case "X":
          rate({ pick: shot?.pick === -1 ? 0 : -1 });
          break;
        case "u":
        case "U":
          rate({ pick: shot?.pick === 1 ? 0 : 1 });
          break;
        case "Escape":
          if (v.loupe) setView({ loupe: null });
          else if (operator && v.mode === "review") setView({ mode: "live", held: false });
          break;
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [openSettings]);
}
