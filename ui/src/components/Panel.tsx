import { useEffect, useState } from "react";
import { media, send, toast, useApp } from "../api";
import type { Shot } from "../types";
import { CROPS, GRIDS, setView, useView, type Crop, type Grid } from "../view";
import { Histogram } from "./Histogram";
import { Verdict } from "./Readout";
import { openLoupe, useCurrentShot } from "./Stage";

export function Panel() {
  const role = useApp((s) => s.role);
  const mode = useView((v) => v.mode);
  const shot = useCurrentShot();
  const showShot = mode === "review" || role === "client";
  return (
    <aside className="panel" aria-label={showShot ? "This shot" : "Camera"}>
      <div className="panel-scroll">
        {showShot ? shot ? <ShotSection shot={shot} /> : <p className="panel-note">Shots you take appear here with their focus and exposure checks.</p> : <CameraSection />}
        <ViewSection />
      </div>
      {role === "operator" && <Shutter />}
    </aside>
  );
}

function Shutter() {
  const status = useApp((s) => s.status);
  const ready = status.phase === "connected";
  return (
    <div className="shutter-wrap">
      <button className={`shutter ${status.busy ? "is-busy" : ""}`} disabled={!ready} onClick={() => send({ t: "capture" })} aria-label="Take picture">
        <span />
      </button>
      <p>{!ready ? "No camera" : status.busy ? "Taking…" : "Space to shoot"}</p>
    </div>
  );
}

function CameraSection() {
  const status = useApp((s) => s.status);
  const props = useApp((s) => s.props);
  const settings = useApp((s) => s.settings);
  const connected = status.phase === "connected";
  const mf = props.find((p) => p.key === "focus")?.value === 1;
  const rest = props.filter((p) => !["battery", "mode"].includes(p.key));
  return (
    <>
      <section className="psec">
        <h2>Focus</h2>
        <div className="focus-row">
          <button className="btn" disabled={!connected || mf} onClick={() => send({ t: "autofocus" })} title="F">
            Autofocus
          </button>
          <button className="btn btn-quiet" disabled={!connected || mf} onClick={() => send({ t: "afPoint", x: 0.5, y: 0.5 })}>
            Centre point
          </button>
        </div>
        <div className="nudge" role="group" aria-label="Move focus">
          {[
            [-400, "≪", "Much closer"],
            [-60, "‹", "Closer"],
            [60, "›", "Further"],
            [400, "≫", "Much further"],
          ].map(([steps, glyph, label]) => (
            <button key={label} className="btn" disabled={!connected} onClick={() => send({ t: "focus", steps })} aria-label={label as string} title={label as string}>
              {glyph}
            </button>
          ))}
        </div>
        <p className="panel-note">{mf ? "The lens is in manual focus: the arrows still move it on most Z lenses." : "Tap the picture to move the focus point. Double-tap to focus there."}</p>
        <label className="check">
          <input type="checkbox" checked={settings.autofocusOnCapture} onChange={(e) => send({ t: "settings", settings: { autofocusOnCapture: e.target.checked } })} />
          Focus before each shot
        </label>
      </section>
      <section className="psec">
        <h2>Camera</h2>
        {!rest.length && <p className="panel-note">Connect a camera to change its settings from here.</p>}
        <dl className="props">
          {rest.map((p) => (
            <div key={p.key}>
              <dt>
                <label htmlFor={`p-${p.key}`}>{p.label}</label>
              </dt>
              <dd>
                {p.writable && p.options.length > 1 ? (
                  <select id={`p-${p.key}`} value={String(p.value)} onChange={(e) => {
                    const o = p.options.find((x) => String(x.value) === e.target.value);
                    if (o) send({ t: "set", key: p.key, value: o.value });
                  }}>
                    {p.options.map((o) => (
                      <option key={String(o.value)} value={String(o.value)}>
                        {o.text}
                      </option>
                    ))}
                  </select>
                ) : (
                  <span id={`p-${p.key}`}>{p.text}</span>
                )}
              </dd>
            </div>
          ))}
        </dl>
        {connected && (
          <div className="row">
            <button className="btn btn-quiet" onClick={() => send({ t: "liveView", on: !status.liveView })}>
              {status.liveView ? "Turn off live view" : "Turn on live view"}
            </button>
            <button className="btn btn-quiet" onClick={() => send({ t: "disconnect" })}>
              Disconnect
            </button>
          </div>
        )}
      </section>
    </>
  );
}

const LABELS = ["Red", "Yellow", "Green", "Blue", "Purple"];

function ShotSection({ shot }: { shot: Shot }) {
  const role = useApp((s) => s.role);
  const platform = useApp((s) => s.platform);
  const ghostId = useView((v) => v.ghostId);
  const sharpMap = useView((v) => v.sharpMap);
  const a = shot.analysis;
  const x = shot.exif;
  const rate = (p: Record<string, unknown>) => send({ t: "rate", id: shot.id, ...p });
  const [note, setNote] = useState(shot.note);
  useEffect(() => setNote(shot.note), [shot.id, shot.note]);

  const openIn = async (app: string, name: string) => {
    const r = await fetch("/api/open", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ id: shot.id, app }) });
    if (!r.ok) {
      const j = await r.json().catch(() => ({}));
      toast("warn", j.error || `Could not open in ${name}.`);
    }
  };

  return (
    <>
      <section className="psec">
        <h2 className="shot-title">
          {shot.name}
          <span>{shot.files.map((f) => f.name.split(".").pop()).join(" + ") || (shot.status === "incoming" ? "arriving" : "")}</span>
        </h2>
        {a ? (
          <>
            <Verdict shot={shot} />
            <p className="panel-note">{a.note}</p>
            <Histogram r={a.histR} g={a.histG} b={a.histB} l={a.histL} scaled className="histogram-panel" />
            <div className="row">
              <button className="btn" onClick={openLoupe} title="Z">
                Check focus at 100%
              </button>
              <button className="btn btn-quiet" onClick={() => setView((v) => ({ sharpMap: !v.sharpMap, held: true }))} aria-pressed={sharpMap}>
                Sharpness map
              </button>
            </div>
          </>
        ) : (
          <p className="panel-note">{shot.status === "error" ? "This file did not arrive. It is still on the camera's card if it saves there." : "Checking focus and exposure as soon as the file arrives."}</p>
        )}
      </section>

      <section className="psec">
        <h2>Rating</h2>
        <div className="stars" role="radiogroup" aria-label="Rating">
          {[1, 2, 3, 4, 5].map((n) => (
            <button key={n} role="radio" aria-checked={shot.rating === n} className={n <= shot.rating ? "on" : ""} onClick={() => rate({ rating: shot.rating === n ? 0 : n })} aria-label={`${n} star${n > 1 ? "s" : ""}`}>
              ★
            </button>
          ))}
        </div>
        <div className="row">
          <button className={`btn ${shot.pick === 1 ? "btn-ok" : ""}`} aria-pressed={shot.pick === 1} onClick={() => rate({ pick: shot.pick === 1 ? 0 : 1 })}>
            Pick
          </button>
          <button className={`btn ${shot.pick === -1 ? "btn-bad" : ""}`} aria-pressed={shot.pick === -1} onClick={() => rate({ pick: shot.pick === -1 ? 0 : -1 })}>
            Reject
          </button>
        </div>
        <div className="labels" role="radiogroup" aria-label="Colour label">
          {LABELS.map((l) => (
            <button key={l} role="radio" aria-checked={shot.label === l} className={`label-${l.toLowerCase()} ${shot.label === l ? "on" : ""}`} onClick={() => rate({ label: shot.label === l ? "" : l })} aria-label={l} title={l} />
          ))}
        </div>
        <label className="note">
          <span>Note</span>
          <textarea rows={2} value={note} placeholder={role === "client" ? "A note for the photographer" : "Retouch notes, client comments"} onChange={(e) => setNote(e.target.value)} onBlur={() => note !== shot.note && rate({ note })} />
        </label>
      </section>

      <section className="psec">
        <h2>Taken with</h2>
        <dl className="props props-plain">
          {[
            ["Camera", x.camera],
            ["Lens", x.lens],
            ["Exposure", [x.shutter, x.aperture, x.iso && `ISO ${x.iso}`].filter(Boolean).join(", ")],
            ["Compensation", x.ev],
            ["Focal length", x.focal],
            ["Size", x.width ? `${x.width} × ${x.height} (${((x.width * x.height) / 1e6).toFixed(1)} MP)` : ""],
            ["Files", shot.files.map((f) => `${f.name} (${(f.size / 1e6).toFixed(1)} MB)`).join("\n")],
          ]
            .filter(([, v]) => v)
            .map(([k, v]) => (
              <div key={k}>
                <dt>{k}</dt>
                <dd>{v}</dd>
              </div>
            ))}
        </dl>
        {role === "operator" && (
          <div className="openin">
            <button className="btn btn-quiet" onClick={() => setView({ ghostId: ghostId === shot.id ? null : shot.id })} aria-pressed={ghostId === shot.id}>
              {ghostId === shot.id ? "Stop using as overlay" : "Overlay on live view"}
            </button>
            {platform === "macos" ? (
              <>
                <button className="btn btn-quiet" onClick={() => openIn("photoshop", "Photoshop")}>Open in Photoshop</button>
                <button className="btn btn-quiet" onClick={() => openIn("lightroom", "Lightroom")}>Open in Lightroom</button>
                <button className="btn btn-quiet" onClick={() => openIn("affinity", "Affinity")}>Open in Affinity</button>
                <button className="btn btn-quiet" onClick={() => openIn("finder", "Finder")}>Show in Finder</button>
              </>
            ) : (
              shot.files[0] && (
                <a className="btn btn-quiet" href={media(shot, "original")} download>
                  Save {shot.files[0].name}
                </a>
              )
            )}
          </div>
        )}
      </section>
    </>
  );
}

function ViewSection() {
  const v = useView((v) => v);
  const role = useApp((s) => s.role);
  return (
    <section className="psec">
      <h2>Overlays</h2>
      <dl className="props">
        <div>
          <dt><label htmlFor="v-grid">Grid</label></dt>
          <dd>
            <select id="v-grid" value={v.grid} onChange={(e) => setView({ grid: e.target.value as Grid })}>
              {GRIDS.map((g) => <option key={g.value} value={g.value}>{g.text}</option>)}
            </select>
          </dd>
        </div>
        <div>
          <dt><label htmlFor="v-crop">Crop guide</label></dt>
          <dd>
            <select id="v-crop" value={v.crop} onChange={(e) => setView({ crop: e.target.value as Crop })}>
              {CROPS.map((g) => <option key={g.value} value={g.value}>{g.text}</option>)}
            </select>
          </dd>
        </div>
      </dl>
      <div className="toggles">
        <Toggle on={v.peaking} set={(peaking) => setView({ peaking })} label="Focus peaking" hint="P" />
        <Toggle on={v.clipping} set={(clipping) => setView({ clipping })} label="Clipping" hint="C" />
        {v.mode === "review" && <Toggle on={v.compare} set={(compare) => setView({ compare, held: true })} label="Compare with previous" hint="B" />}
      </div>
      {role === "operator" && v.ghostId && (
        <label className="slider">
          <span>Overlay strength</span>
          <input type="range" min={0.1} max={0.9} step={0.05} value={v.ghostOpacity} onChange={(e) => setView({ ghostOpacity: Number(e.target.value) })} />
        </label>
      )}
      <div className="row">
        <span className="panel-note">Surround</span>
        <div className="seg" role="radiogroup" aria-label="Surround">
          {(["grey", "dark"] as const).map((s) => (
            <button key={s} role="radio" aria-checked={v.stage === s} className={v.stage === s ? "on" : ""} onClick={() => setView({ stage: s })}>
              {s === "grey" ? "Neutral grey" : "Dark"}
            </button>
          ))}
        </div>
      </div>
    </section>
  );
}

function Toggle({ on, set, label, hint }: { on: boolean; set: (v: boolean) => void; label: string; hint?: string }) {
  return (
    <button className={`toggle ${on ? "on" : ""}`} aria-pressed={on} onClick={() => set(!on)} title={hint ? `${label} (${hint})` : label}>
      <span className="toggle-knob" aria-hidden />
      {label}
    </button>
  );
}
