import { useEffect, useMemo, useRef, useState } from "react";
import { getState, media, onFrame, send, useApp } from "../api";
import type { Shot } from "../types";
import { setView, useView } from "../view";
import { histogram, overlay, sample, type Hist } from "../lib/pixels";
import { Fit, fraction } from "./Fit";
import { AfMark, Guides } from "./Guides";
import { Histogram } from "./Histogram";
import { ConnectPanel } from "./ConnectPanel";

export function Stage() {
  const role = useApp((s) => s.role);
  const phase = useApp((s) => s.status.phase);
  const mode = useView((v) => v.mode);
  const stageTone = useView((v) => v.stage);
  const shot = useCurrentShot();
  const showConnect = role === "operator" && mode === "live" && phase !== "connected";
  return (
    <main className={`stage stage-${stageTone}`} aria-label={mode === "live" ? "Live view" : "Review"}>
      {showConnect ? <ConnectPanel /> : mode === "live" && role === "operator" ? <LiveStage /> : shot ? <ReviewStage shot={shot} /> : <Empty />}
    </main>
  );
}

function Empty() {
  const role = useApp((s) => s.role);
  return (
    <div className="stage-empty">
      <p className="stage-empty-title">No shots yet</p>
      <p>{role === "client" ? "Pictures appear here as the photographer takes them." : "Press the shutter (or Space) and each picture appears here for review."}</p>
    </div>
  );
}

export function useCurrentShot(): Shot | undefined {
  const shots = useApp((s) => s.shots);
  const id = useView((v) => v.shotId);
  return useMemo(() => shots.find((s) => s.id === id) ?? shots[shots.length - 1], [shots, id]);
}

// ------------------------------------------------------------------- live

function LiveStage() {
  const canvas = useRef<HTMLCanvasElement>(null);
  const over = useRef<HTMLCanvasElement>(null);
  const [aspect, setAspect] = useState(1.5);
  const [hist, setHist] = useState<Hist | null>(null);
  const [frames, setFrames] = useState(0);
  const status = useApp((s) => s.status);
  const focusMode = useApp((s) => s.props.find((p) => p.key === "focus")?.value);
  const { grid, crop, peaking, clipping, ghostId, ghostOpacity } = useView((v) => v);
  const ghost = useApp((s) => s.shots.find((x) => x.id === ghostId));
  const opts = useRef({ peaking, clipping });
  opts.current = { peaking, clipping };

  useEffect(() => {
    let decoding = false;
    let n = 0;
    let lastHist = 0;
    return onFrame(async (blob) => {
      if (decoding) return; // drop frames rather than queue them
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
          n++;
          const now = performance.now();
          const o = over.current;
          if (o && (opts.current.peaking || opts.current.clipping)) {
            const img = sample(bmp, bmp.width, bmp.height, 640);
            if (o.width !== img.width || o.height !== img.height) {
              o.width = img.width;
              o.height = img.height;
            }
            const octx = o.getContext("2d")!;
            const out = octx.createImageData(img.width, img.height);
            overlay(img, out, opts.current);
            octx.putImageData(out, 0, 0);
            if (now - lastHist > 200) {
              lastHist = now;
              setHist(histogram(img));
            }
          } else {
            if (o) o.getContext("2d")!.clearRect(0, 0, o.width, o.height);
            if (now - lastHist > 200) {
              lastHist = now;
              setHist(histogram(sample(bmp, bmp.width, bmp.height, 320)));
            }
          }
          if (n === 1 || n % 10 === 0) setFrames(n);
        }
        bmp.close();
      } catch {
        /* a torn frame */
      } finally {
        decoding = false;
      }
    });
  }, []);

  const onPoint = (e: React.PointerEvent<HTMLDivElement>) => {
    if (focusMode === 1) return;
    const [x, y] = fraction(e);
    send({ t: "afPoint", x, y });
  };

  if (!status.liveView) {
    return (
      <div className="stage-empty">
        <p className="stage-empty-title">Live view is off</p>
        <p>Turn it on to frame and focus from here. It is off to save the camera's battery.</p>
        <button className="btn btn-primary" onClick={() => send({ t: "liveView", on: true })}>
          Turn on live view
        </button>
      </div>
    );
  }

  return (
    <>
      <Fit aspect={aspect}>
        <canvas ref={canvas} className="layer live-canvas" />
        {ghost?.hasPreview && <img className="layer ghost" src={media(ghost, "preview.jpg")} style={{ opacity: ghostOpacity }} alt="" />}
        <canvas ref={over} className="layer overlay-canvas" />
        <Guides grid={grid} crop={crop} aspect={aspect} />
        <div className="layer hit" onPointerUp={onPoint} onDoubleClick={() => send({ t: "autofocus" })} title="Tap to move the focus point. Double-tap to focus." />
        {focusMode !== 1 && <AfMark at={status.af} />}
        {frames === 0 && <div className="stage-wait">Waiting for live view…</div>}
      </Fit>
      {hist && (
        <div className="stage-hist">
          <Histogram r={hist.r} g={hist.g} b={hist.b} l={hist.l} />
        </div>
      )}
    </>
  );
}

// ----------------------------------------------------------------- review

function ReviewStage({ shot }: { shot: Shot }) {
  const { compare } = useView((v) => v);
  const shots = useApp((s) => s.shots);
  const prev = useMemo(() => {
    const i = shots.findIndex((s) => s.id === shot.id);
    return i > 0 ? shots[i - 1] : undefined;
  }, [shots, shot.id]);
  if (compare && prev) {
    return (
      <div className="compare">
        <ShotView shot={prev} caption={`Before: ${prev.name}`} />
        <ShotView shot={shot} caption={`Now: ${shot.name}`} main />
      </div>
    );
  }
  return <ShotView shot={shot} main />;
}

function ShotView({ shot, main, caption }: { shot: Shot; main?: boolean; caption?: string }) {
  const img = useRef<HTMLImageElement>(null);
  const over = useRef<HTMLCanvasElement>(null);
  const { grid, crop, peaking, clipping, sharpMap, loupe } = useView((v) => v);
  const transfer = useApp((s) => s.transfers[shot.id]);
  const [loaded, setLoaded] = useState(false);
  const aspect = shot.previewW && shot.previewH ? shot.previewW / shot.previewH : shot.exif.width ? shot.exif.width / shot.exif.height : 1.5;
  const src = shot.hasPreview ? media(shot, "preview.jpg") : null;

  useEffect(() => setLoaded(false), [src]);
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

  const a = shot.analysis;
  const tone = a?.verdict === "sharp" ? "ok" : a?.verdict === "check" ? "warn" : a ? "bad" : "af";
  return (
    <figure className={`shotview ${main ? "shotview-main" : ""}`}>
      <Fit aspect={aspect}>
        {src ? (
          <img ref={img} className="layer shot-img" src={src} alt={shot.name} onLoad={() => setLoaded(true)} draggable={false} />
        ) : (
          <div className="layer incoming">
            <p>Receiving {shot.cameraName || "picture"}</p>
            {transfer && <Progress done={transfer.done} total={transfer.total} />}
          </div>
        )}
        <canvas ref={over} className="layer overlay-canvas" />
        {sharpMap && a && <SharpMap grid={a.grid} cols={a.cols} rows={a.rows} />}
        <Guides grid={grid} crop={crop} aspect={aspect} />
        {main && (
          <div
            className="layer hit"
            onDoubleClick={(e) => setView({ loupe: fraction(e), held: true })}
            onPointerUp={(e) => {
              if (loupe) setView({ loupe: fraction(e), held: true });
            }}
            title="Double-click to check focus at 100%"
          />
        )}
        <AfMark at={shot.af} tone={tone} />
        {shot.tag === "quick" && transfer && (
          <div className="stage-badge">
            Quick preview while the full file arrives <Progress done={transfer.done} total={transfer.total} inline />
          </div>
        )}
        {main && loupe && shot.hasPreview && <LoupeMark at={loupe} />}
      </Fit>
      {caption && <figcaption>{caption}</figcaption>}
      {main && loupe && shot.status === "ready" && <Loupe shot={shot} at={loupe} />}
    </figure>
  );
}

function Progress({ done, total, inline }: { done: number; total: number; inline?: boolean }) {
  const pct = total ? Math.round((done / total) * 100) : 0;
  return (
    <span className={`progress ${inline ? "progress-inline" : ""}`} role="progressbar" aria-valuenow={pct} aria-valuemin={0} aria-valuemax={100}>
      <span style={{ width: `${pct}%` }} />
      {!inline && <em>{pct}%</em>}
    </span>
  );
}

function SharpMap({ grid, cols, rows }: { grid: number[]; cols: number; rows: number }) {
  return (
    <div className="layer sharpmap" style={{ gridTemplateColumns: `repeat(${cols}, 1fr)`, gridTemplateRows: `repeat(${rows}, 1fr)` }} aria-hidden>
      {grid.map((v, i) => (
        <span key={i} style={{ opacity: Math.max(0, (v - 30) / 70) * 0.55 }} />
      ))}
    </div>
  );
}

function LoupeMark({ at }: { at: [number, number] }) {
  return <div className="loupemark" style={{ left: `${at[0] * 100}%`, top: `${at[1] * 100}%` }} aria-hidden />;
}

/** The picture at 100%, from the full-resolution file, around a point. */
function Loupe({ shot, at }: { shot: Shot; at: [number, number] }) {
  const [x, y] = at;
  const src = media(shot, "loupe", `&x=${x.toFixed(4)}&y=${y.toFixed(4)}&s=900`);
  const [ready, setReady] = useState(false);
  useEffect(() => setReady(false), [src]);
  return (
    <div className="loupe" role="dialog" aria-label="Focus check at 100%">
      <div className="loupe-head">
        <span>100% at the {near(at, shot.af) ? "focus point" : "chosen spot"}</span>
        <button className="btn btn-quiet" onClick={() => setView({ loupe: null })} aria-label="Close focus check">
          Close
        </button>
      </div>
      <div className="loupe-body">
        <img src={src} alt="Detail at 100%" onLoad={() => setReady(true)} className={ready ? "" : "loading"} />
      </div>
    </div>
  );
}

function near(a: [number, number], b: [number, number]) {
  return Math.hypot(a[0] - b[0], a[1] - b[1]) < 0.03;
}

/** Open the focus check on the current shot at its focus point. */
export function openLoupe() {
  const s = getState().shots;
  if (!s.length) return;
  setView((v) => {
    const shot = s.find((x) => x.id === v.shotId) ?? s[s.length - 1];
    return { mode: "review", shotId: shot.id, loupe: v.loupe ? null : shot.af, held: true };
  });
}
