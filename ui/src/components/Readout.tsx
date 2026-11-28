import { useEffect, useRef, useState } from "react";
import { send, useApp } from "../api";
import type { Prop, Shot } from "../types";
import { useView } from "../view";
import { useCurrentShot } from "./Stage";

const LIVE_KEYS = ["shutter", "aperture", "iso", "ev", "wb", "quality"];

/** The viewfinder data line under the picture. Live: every value is a
 * control. Review: what the shown picture was taken at. */
export function Readout() {
  const mode = useView((v) => v.mode);
  const role = useApp((s) => s.role);
  const shot = useCurrentShot();
  if (mode === "review" || role === "client") return shot ? <ShotReadout shot={shot} /> : <div className="readout" />;
  return <LiveReadout />;
}

function LiveReadout() {
  const props = useApp((s) => s.props);
  const battery = props.find((p) => p.key === "battery");
  const mode = props.find((p) => p.key === "mode");
  const shown = LIVE_KEYS.map((k) => props.find((p) => p.key === k)).filter((p): p is Prop => !!p);
  if (!shown.length) return <div className="readout readout-empty">Camera settings appear here once a camera is connected.</div>;
  return (
    <div className="readout" role="toolbar" aria-label="Exposure">
      {mode && <span className="readout-mode" title="Exposure mode, set on the camera's dial">{mode.text}</span>}
      {shown.map((p) => (
        <Value key={p.key} prop={p} />
      ))}
      {battery && <span className={`readout-battery ${Number(battery.value) < 20 ? "low" : ""}`}>{battery.text}</span>}
    </div>
  );
}

const big = new Set(["shutter", "aperture", "iso", "ev"]);

function Value({ prop }: { prop: Prop }) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  const can = prop.writable && prop.options.length > 1;
  const i = prop.options.findIndex((o) => o.value === prop.value);
  const step = (d: number) => {
    const o = prop.options[i + d];
    if (o) send({ t: "set", key: prop.key, value: o.value });
  };
  useEffect(() => {
    if (!open) return;
    const close = (e: PointerEvent) => !ref.current?.contains(e.target as Node) && setOpen(false);
    window.addEventListener("pointerdown", close);
    return () => window.removeEventListener("pointerdown", close);
  }, [open]);
  useEffect(() => {
    // Scroll the list so the current value is in view.
    if (open) ref.current?.querySelector(".is-current")?.scrollIntoView({ block: "center" });
  }, [open]);
  // The wheel steps through values without opening the list.
  const wheel = useRef(0);
  return (
    <div className={`readout-item ${big.has(prop.key) ? "readout-big" : ""}`} ref={ref}>
      <button
        className="readout-value"
        disabled={!can}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-label={`${prop.label}: ${prop.text}`}
        title={can ? `${prop.label}. Click for the list, scroll or use the arrow keys to step.` : prop.label}
        onClick={() => setOpen((o) => !o)}
        onKeyDown={(e) => {
          if (e.key === "ArrowUp" || e.key === "ArrowRight") (step(1), e.preventDefault());
          if (e.key === "ArrowDown" || e.key === "ArrowLeft") (step(-1), e.preventDefault());
          if (e.key === "Escape") setOpen(false);
        }}
        onWheel={(e) => {
          if (!can) return;
          wheel.current += e.deltaY;
          if (Math.abs(wheel.current) > 40) {
            step(wheel.current > 0 ? 1 : -1);
            wheel.current = 0;
          }
        }}
      >
        {prop.key === "iso" && <small>ISO</small>}
        {prop.key === "ev" && <small>±</small>}
        {prop.text}
      </button>
      {open && (
        <ul className="readout-list" role="listbox" aria-label={prop.label}>
          {prop.options.map((o) => (
            <li key={String(o.value)}>
              <button
                role="option"
                aria-selected={o.value === prop.value}
                className={o.value === prop.value ? "is-current" : ""}
                onClick={() => {
                  send({ t: "set", key: prop.key, value: o.value });
                  setOpen(false);
                }}
              >
                {o.text}
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

function ShotReadout({ shot }: { shot: Shot }) {
  const x = shot.exif;
  const a = shot.analysis;
  return (
    <div className="readout readout-shot" aria-label="How this picture was taken">
      <span className="readout-name">{shot.name}</span>
      {x.shutter && <span className="readout-item readout-big"><span className="readout-value">{x.shutter}</span></span>}
      {x.aperture && <span className="readout-item readout-big"><span className="readout-value">{x.aperture}</span></span>}
      {x.iso && (
        <span className="readout-item readout-big">
          <span className="readout-value"><small>ISO</small>{x.iso}</span>
        </span>
      )}
      {x.focal && <span className="readout-item"><span className="readout-value">{x.focal}</span></span>}
      {a && <Verdict shot={shot} />}
    </div>
  );
}

export function Verdict({ shot }: { shot: Shot }) {
  const a = shot.analysis;
  if (!a) return null;
  const focus = { sharp: ["ok", "Sharp"], check: ["warn", "Check focus"], soft: ["bad", "Soft"] }[a.verdict];
  const exp = a.exposure === "ok" ? null : a.exposure === "over" ? (a.highlights > 0.5 ? `Highlights clipped ${a.highlights.toFixed(1)}%` : "Very bright") : a.shadows > 3 ? `Shadows blocked ${a.shadows.toFixed(1)}%` : "Very dark";
  return (
    <span className="verdicts">
      <span className={`chip chip-${focus[0]}`} title={a.note}>
        {focus[1]} <b>{a.focusScore}</b>
      </span>
      {exp && <span className="chip chip-warn">{exp}</span>}
    </span>
  );
}
