import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { focusAt, getState, media, onFrame, send, useApp } from "../api";
import type { Shot } from "../types";
import { setView, useView } from "../view";
import { histogram, overlay, sample, type Hist } from "../lib/pixels";
import { Fit, fraction } from "./Fit";
import { FocusMark, Guides } from "./Guides";
import { Histogram } from "./Histogram";
import { Connect } from "./Connect";
import { IconCheck, IconClose, IconWarn } from "./Icons";

export function useCurrentShot(): Shot | undefined {
  const shots = useApp((s) => s.shots);
  const id = useView((v) => v.shotId);
  return useMemo(() => shots.find((s) => s.id === id) ?? shots[shots.length - 1], [shots, id]);
}

export function Viewer() {
  const role = useApp((s) => s.role);
  const phase = useApp((s) => s.status.phase);
  const mode = useView((v) => v.mode);
  const shot = useCurrentShot();
  const live = role === "operator" && mode === "live";
  return (
    <section className={`viewer ${live ? "live" : "review"}`} aria-label={live ? "Live view" : "Shot"}>
      {live ? phase === "connected" ? <Live /> : <Connect /> : shot ? <Review shot={shot} /> : <Nothing />}
    </section>
  );
}

function Nothing() {
  const role = useApp((s) => s.role);
  return (
    <div className="empty center">
      <h1>No shots yet</h1>
      <p className="lead">{role === "client" ? "Pictures appear here as they are taken." : "Press the shutter or Space. Each picture appears here as it lands."}</p>
    </div>
  );
}

// ------------------------------------------------------------------- live

function Live() {
  const canvas = useRef<HTMLCanvasElement>(null);
  const over = useRef<HTMLCanvasElement>(null);
  const [aspect, setAspect] = useState(1.5);
  const [hist, setHist] = useState<Hist | null>(null);
  const [first, setFirst] = useState(false);
  const [pulse, setPulse] = useState(0);
  const status = useApp((s) => s.status);
  const manual = useApp((s) => s.props.find((p) => p.key === "focus")?.value === 1);
  const { grid, crop, peaking, clipping, histogram: showHist, ghostId } = useView((v) => v);
  const ghost = useApp((s) => s.shots.find((x) => x.id === ghostId));
  const opts = useRef({ peaking, clipping, showHist });
  opts.current = { peaking, clipping, showHist };

  useEffect(() => {
    let decoding = false;
    let lastHist = 0;
    return onFrame(async (blob) => {
      if (decoding) return; // drop a frame rather than fall behind
      decoding = true;
      try {
        const bmp = await createImageBitmap(blob);
        const c = canvas.current;
        if (c) {
          if (c.width !== bmp.width || c.height !== bmp.height) {
            c.width = bmp.width;
            c.height = bmp.height;
            setAspect(bmp.width / bmp.height);
          }
          c.getContext("2d")!.drawImage(bmp, 0, 0);
          setFirst(true);
          const o = over.current;
          const { peaking, clipping, showHist } = opts.current;
          const now = performance.now();
          if (o && (peaking || clipping)) {
            const img = sample(bmp, bmp.width, bmp.height, 640);
            if (o.width !== img.width || o.height !== img.height) {
              o.width = img.width;
              o.height = img.height;
            }
            const octx = o.getContext("2d")!;
            const out = octx.createImageData(img.width, img.height);
            overlay(img, out, { peaking, clipping });
            octx.putImageData(out, 0, 0);
            if (showHist && now - lastHist > 250) (lastHist = now), setHist(histogram(img));
          } else {
            if (o) o.getContext("2d")!.clearRect(0, 0, o.width, o.height);
            if (showHist && now - lastHist > 250) (lastHist = now), setHist(histogram(sample(bmp, bmp.width, bmp.height, 320)));
          }
        }
        bmp.close();
      } catch {
        /* a torn frame */
      } finally {
        decoding = false;
      }
    });
  }, []);

  if (!status.liveView) {
    return (
      <div className="empty center">
        <h1>Live view is off</h1>
        <p className="lead">It is off to save the camera's battery.</p>
        <button className="btn" onClick={() => send({ t: "liveView", on: true })}>
          Turn on live view
        </button>
      </div>
    );
  }

  return (
    <>
      <Fit aspect={aspect}>
        <canvas ref={canvas} className="layer live-canvas" />
        {ghost?.hasPreview && <img className="layer ghost" src={media(ghost, "preview.jpg")} alt="" />}
        <canvas ref={over} className="layer overlay-canvas" />
        <Guides grid={grid} crop={crop} aspect={aspect} />
        <div
          className="layer hit"
          onPointerUp={(e) => {
            const [x, y] = fraction(e);
            focusAt(x, y);
            setPulse((p) => p + 1);
          }}
          title={manual ? "The lens is on manual focus" : "Click to focus there"}
        />
        {!manual && <FocusMark at={status.af} pulse={pulse} />}
        {!first && <div className="hud hud-center">Waiting for the camera…</div>}
        {ghost && (
          <div className="hud hud-top pointer">
            Overlay: {ghost.name}
            <button className="x" onClick={() => setView({ ghostId: null })} aria-label="Remove the overlay">
              <IconClose />
            </button>
          </div>
        )}
        {showHist && hist && (
          <div className="livehist">
            <Histogram r={hist.r} g={hist.g} b={hist.b} l={hist.l} />
          </div>
        )}
      </Fit>
    </>
  );
}

// ----------------------------------------------------------------- review

function Review({ shot }: { shot: Shot }) {
  const img = useRef<HTMLImageElement>(null);
  const over = useRef<HTMLCanvasElement>(null);
  const box = useRef<HTMLDivElement>(null);
  const { grid, crop, peaking, clipping, zoom } = useView((v) => v);
  const transfer = useApp((s) => s.transfers[shot.id]);
  const [loaded, setLoaded] = useState(false);
  const [size, setSize] = useState({ w: 0, h: 0 });
  const aspect = shot.previewW && shot.previewH ? shot.previewW / shot.previewH : shot.exif.width ? shot.exif.width / shot.exif.height : 1.5;
  const src = shot.hasPreview ? media(shot, "preview.jpg") : null;

  useEffect(() => setLoaded(false), [src]);
  useLayoutEffect(() => {
    const el = box.current;
    if (!el) return;
    const m = () => setSize({ w: el.clientWidth, h: el.clientHeight });
    m();
    const ro = new ResizeObserver(m);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  useEffect(() => {
    const o = over.current;
    const im = img.current;
    if (!o) return;
    const ctx = o.getContext("2d")!;
    if (!loaded || !im || !(peaking || clipping)) {
      ctx.clearRect(0, 0, o.width, o.height);
      return;
    }
    const data = sample(im, im.naturalWidth, im.naturalHeight, 1400);
    o.width = data.width;
    o.height = data.height;
    const out = ctx.createImageData(data.width, data.height);
    overlay(data, out, { peaking, clipping });
    ctx.putImageData(out, 0, 0);
  }, [loaded, peaking, clipping, src]);

  // 100%: one pixel of the full-resolution picture per pixel of the screen.
  const dpr = window.devicePixelRatio || 1;
  const fullW = shot.exif.width || shot.previewW;
  const fullH = shot.exif.height || shot.previewH;
  const zw = Math.min(3200, Math.round(size.w * dpr));
  const zh = Math.min(3200, Math.round(size.h * dpr));
  const zoomSrc = zoom && shot.status === "ready" ? media(shot, "loupe", `&x=${zoom[0].toFixed(4)}&y=${zoom[1].toFixed(4)}&w=${zw}&h=${zh}`) : null;

  const a = shot.analysis;
  const tone = a?.verdict === "sharp" ? "ok" : a?.verdict === "check" ? "warn" : a ? "bad" : "af";

  return (
    <div ref={box} style={{ position: "absolute", inset: 0 }} className={zoomSrc ? "zoomed" : ""}>
      {zoomSrc ? (
        <div className="layer" style={{ background: "hsl(var(--stage))" }}>
          <img className="layer zoom-img" src={zoomSrc} alt={`${shot.name} at 100%`} draggable={false} />
          <div
            className="layer hit"
            onDoubleClick={() => setView({ zoom: null })}
            onPointerUp={(e) => {
              // A click moves the 100% view to centre on that spot.
              if (!zoom || !fullW || !fullH) return;
              const r = e.currentTarget.getBoundingClientRect();
              const dx = ((e.clientX - r.left - r.width / 2) * dpr) / fullW;
              const dy = ((e.clientY - r.top - r.height / 2) * dpr) / fullH;
              if (Math.abs(dx) + Math.abs(dy) > 0.002) setView({ zoom: [clamp(zoom[0] + dx), clamp(zoom[1] + dy)], held: true });
            }}
            title="Click to move. Double-click to see the whole picture."
          />
          <div className="hud hud-top">100%</div>
        </div>
      ) : (
        <Fit aspect={aspect}>
          {src ? (
            <img ref={img} className="layer shot-img" src={src} alt={shot.name} onLoad={() => setLoaded(true)} draggable={false} />
          ) : (
            <div className="layer" />
          )}
          <canvas ref={over} className="layer overlay-canvas" />
          <Guides grid={grid} crop={crop} aspect={aspect} />
          <div className="layer hit" onDoubleClick={(e) => setView({ zoom: fraction(e), held: true })} onPointerDown={() => setView({ held: true })} title="Double-click to see it at 100%" />
          <FocusMark at={shot.af} tone={tone} />
          {!src && (
            <div className="hud hud-center" style={{ flexDirection: "column", gap: 8 }}>
              Receiving {shot.cameraName || "the picture"}
              {transfer && (
                <span className="progress">
                  <i style={{ width: `${(transfer.done / Math.max(1, transfer.total)) * 100}%` }} />
                </span>
              )}
            </div>
          )}
          {src && shot.status === "incoming" && <div className="hud hud-bottom">Full file arriving</div>}
          {a && <VerdictHud shot={shot} />}
        </Fit>
      )}
    </div>
  );
}

function clamp(v: number) {
  return Math.min(1, Math.max(0, v));
}

function VerdictHud({ shot }: { shot: Shot }) {
  const a = shot.analysis!;
  const v = verdictOf(shot);
  return (
    <div className={`hud hud-top ${v.tone}`} title={a.note}>
      {v.tone === "ok" ? <IconCheck /> : <IconWarn />}
      {v.text}
    </div>
  );
}

/** What to say about a shot, in a few words. */
export function verdictOf(shot: Shot): { tone: "ok" | "warn" | "bad"; text: string; detail: string } {
  const a = shot.analysis;
  if (!a) return { tone: "warn", text: "Checking", detail: "" };
  const clip = a.exposure === "over" ? (a.highlights > 0.5 ? "highlights clipped" : "very bright") : a.exposure === "under" ? (a.shadows > 3 ? "shadows blocked" : "very dark") : "";
  if (a.verdict === "sharp") return { tone: clip ? "warn" : "ok", text: clip ? `In focus, ${clip}` : "In focus", detail: clip ? `${a.highlights.toFixed(1)}% of the picture is pure white.` : "Sharp where the camera focused." };
  if (a.verdict === "check") return { tone: "warn", text: a.bestScore >= 60 ? "Focus missed the subject" : "Slightly soft", detail: a.note };
  return { tone: "bad", text: "Out of focus", detail: a.note };
}

/** Back to live view after a new shot, unless the person is looking closely. */
export function holdShot() {
  if (getState().role === "operator") setView({ held: true });
}
