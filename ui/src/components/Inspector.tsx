import { media, openIn, send, useApp } from "../api";
import type { Shot } from "../types";
import { useView } from "../view";
import { Histogram } from "./Histogram";
import { IconCheck, IconWarn } from "./Icons";
import { Item, Popup } from "./Menu";
import { FavReject, Stars } from "./Readout";
import { useCurrentShot, verdictOf } from "./Viewer";
import { where } from "./Sidebar";

/** The side panel, as mLibrary's: the camera's other settings while live, the shot's details in review. */
export function Inspector() {
  const role = useApp((s) => s.role);
  const mode = useView((v) => v.mode);
  const shot = useCurrentShot();
  const review = role === "client" || mode === "review";
  return <aside className="panel-side" aria-label={review ? "Shot details" : "Camera settings"}>{review ? shot ? <ShotInfo shot={shot} /> : <p className="panel-note">Nothing to show yet.</p> : <CameraInfo />}</aside>;
}

const CAMERA = ["wb", "focus", "quality", "size", "drive", "metering", "media"];

function CameraInfo() {
  const props = useApp((s) => s.props);
  const status = useApp((s) => s.status);
  if (status.phase !== "connected") return <p className="panel-note">The camera's settings appear here once it is connected.</p>;
  const rows = CAMERA.map((k) => props.find((p) => p.key === k)).filter((p) => !!p);
  return (
    <>
      <div className="panel-name">
        {status.model}
        <span>{where(status.host)}</span>
      </div>
      <div className="panel-label">Settings</div>
      <dl className="props">
        {rows.map((p) => (
          <div key={p.key} style={{ display: "contents" }}>
            <dt>
              <label htmlFor={`p-${p.key}`}>{p.label}</label>
            </dt>
            <dd>
              {p.writable && p.options.length > 1 ? (
                <select
                  id={`p-${p.key}`}
                  className="pick"
                  value={String(p.value)}
                  onChange={(e) => {
                    const o = p.options.find((x) => String(x.value) === e.target.value);
                    if (o) send({ t: "set", key: p.key, value: o.value });
                  }}
                >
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
      <div className="panel-label">Camera</div>
      <label className="switch-row">
        Live view
        <input type="checkbox" role="switch" checked={status.liveView} onChange={(e) => send({ t: "liveView", on: e.target.checked })} />
        <span className="switch" aria-hidden />
      </label>
      <div className="panel-actions">
        <button className="btn outline" onClick={() => send({ t: "disconnect" })}>
          Disconnect
        </button>
      </div>
    </>
  );
}

function ShotInfo({ shot }: { shot: Shot }) {
  const role = useApp((s) => s.role);
  const platform = useApp((s) => s.platform);
  const x = shot.exif;
  const a = shot.analysis;
  const v = a ? verdictOf(shot) : null;
  const info: [string, string][] = (
    [
      ["Camera", x.camera],
      ["Lens", x.lens],
      ["Aperture", x.aperture],
      ["Shutter", x.shutter],
      ["ISO", x.iso],
      ["Focal length", x.focal],
      ["Compensation", x.ev && x.ev !== "0.0" ? `${x.ev} EV` : ""],
    ] as [string, string][]
  ).filter(([, v]) => v);
  return (
    <>
      <div className="panel-name">
        {shot.name}
        <span>{shot.files.map((f) => f.name.split(".").pop()).join(" + ")}</span>
      </div>
      {v && (
        <div className={`panel-verdict ${v.tone}`}>
          {v.tone === "ok" ? <IconCheck /> : <IconWarn />}
          <span>
            <b>{v.text}</b>
            <span className="dim">{v.detail}</span>
          </span>
        </div>
      )}
      {a && (
        <div className="panel-hist">
          <Histogram r={a.histR} g={a.histG} b={a.histB} l={a.histL} scaled />
        </div>
      )}
      <div className="panel-label">Rating</div>
      <Stars shot={shot} large />
      <div className="panel-actions">
        <FavReject shot={shot} labels />
      </div>

      {info.length > 0 && (
        <>
          <div className="panel-label">Photo info</div>
          <dl className="props">
            {info.map(([k, val]) => (
              <div key={k} style={{ display: "contents" }}>
                <dt>{k}</dt>
                <dd className={["Camera", "Lens"].includes(k) ? "" : "num"}>{val}</dd>
              </div>
            ))}
          </dl>
        </>
      )}
      <div className="panel-label">Properties</div>
      <dl className="props">
        {x.width > 0 && (
          <>
            <dt>Dimensions</dt>
            <dd className="num">
              {x.width} × {x.height}
            </dd>
          </>
        )}
        {shot.files.map((f) => (
          <div key={f.name} style={{ display: "contents" }}>
            <dt>{f.kind === "raw" ? "RAW" : f.kind === "jpeg" ? "JPEG" : "File"}</dt>
            <dd className="num">{(f.size / 1e6).toFixed(1)} MB</dd>
          </div>
        ))}
      </dl>
      {role === "operator" && shot.files.length > 0 && (
        <div className="panel-actions">
          {platform === "macos" ? (
            <>
              <button className="btn outline" onClick={() => openIn("finder", shot.id)}>
                Show in Finder
              </button>
              <Popup label="Open in" className="btn outline" place="below" align="end" button="Open in…">
                <Item onSelect={() => openIn("photoshop", shot.id)}>Photoshop</Item>
                <Item onSelect={() => openIn("lightroom", shot.id)}>Lightroom</Item>
                <Item onSelect={() => openIn("affinity", shot.id)}>Affinity</Item>
              </Popup>
            </>
          ) : platform === "ios" ? (
            // The app's own window cannot save a download; the shot is already in Files.
            <p className="panel-note">Saved in the Files app: On My iPad › mCapture.</p>
          ) : (
            <a className="btn outline" href={media(shot, "original")} download>
              Save {shot.files[0].name.split(".").pop()}
            </a>
          )}
        </div>
      )}
    </>
  );
}
