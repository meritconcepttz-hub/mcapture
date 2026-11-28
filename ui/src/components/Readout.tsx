import { rate, send, stars, useApp } from "../api";
import type { Prop, Shot } from "../types";
import { useView } from "../view";
import { IconCheck, IconHeart, IconReject, IconWarn } from "./Icons";
import { Item, Popup } from "./Menu";
import { useCurrentShot, verdictOf } from "./Viewer";

/** The line under the picture. Live: the exposure, each value a menu, and the shutter.
 * A shot: how it was taken, whether it is sharp, and Favourite / Reject. */
export function Readout() {
  const mode = useView((v) => v.mode);
  const role = useApp((s) => s.role);
  const shot = useCurrentShot();
  if (role === "client" || mode === "review") return <ShotLine shot={shot} />;
  return <LiveLine />;
}

const LIVE = ["shutter", "aperture", "iso", "ev"];

function LiveLine() {
  const props = useApp((s) => s.props);
  const status = useApp((s) => s.status);
  const mode = props.find((p) => p.key === "mode");
  const shown = LIVE.map((k) => props.find((p) => p.key === k)).filter((p): p is Prop => !!p);
  const ready = status.phase === "connected";
  return (
    <div className="readout" role="toolbar" aria-label="Exposure">
      {mode && (
        <span className="mode" title="Exposure mode, set on the camera's dial">
          {mode.text}
        </span>
      )}
      {shown.map((p) => (
        <Value key={p.key} prop={p} />
      ))}
      {!shown.length && <span className="dim" style={{ fontSize: 13, paddingLeft: 6 }}>{ready ? "" : "The camera's exposure shows here."}</span>}
      <span className="grow" />
      <button className={`shutter ${status.busy ? "busy" : ""}`} disabled={!ready} onClick={() => send({ t: "capture" })} aria-label="Take a picture" title="Take a picture (Space)">
        <span />
      </button>
    </div>
  );
}

function Value({ prop }: { prop: Prop }) {
  const i = prop.options.findIndex((o) => o.value === prop.value);
  const can = prop.writable && prop.options.length > 1;
  const label = prop.key === "iso" ? "ISO" : prop.key === "ev" ? "EV" : null;
  const content = (
    <>
      {label && <small>{label}</small>}
      {prop.text}
    </>
  );
  if (!can) return <span className="rv" title={prop.label}>{content}</span>;
  return (
    <div
      onWheel={(e) => {
        // Scroll steps through the values, like turning the camera's dial.
        const o = prop.options[i + (e.deltaY > 0 ? 1 : -1)];
        if (o && Math.abs(e.deltaY) > 2) send({ t: "set", key: prop.key, value: o.value });
      }}
    >
      <Popup label={prop.label} title={`${prop.label}: click to choose, or scroll`} className="rv" place="above" align="center" button={content}>
        {prop.options.map((o) => (
          <Item key={String(o.value)} checked={o.value === prop.value} onSelect={() => send({ t: "set", key: prop.key, value: o.value })}>
            {o.text}
          </Item>
        ))}
      </Popup>
    </div>
  );
}

function ShotLine({ shot }: { shot?: Shot }) {
  if (!shot) return <div className="readout" />;
  const x = shot.exif;
  const v = shot.analysis ? verdictOf(shot) : null;
  return (
    <div className="readout" aria-label="This shot">
      <span className="shotname">{shot.name}</span>
      {x.shutter && <span className="rv">{x.shutter}</span>}
      {x.aperture && <span className="rv">{x.aperture}</span>}
      {x.iso && (
        <span className="rv">
          <small>ISO</small>
          {x.iso}
        </span>
      )}
      <span className="grow" />
      {v && (
        <span className={`verdict ${v.tone}`} title={v.detail}>
          {v.tone === "ok" ? <IconCheck /> : <IconWarn />}
          {v.text}
        </span>
      )}
      <Stars shot={shot} />
      <FavReject shot={shot} />
    </div>
  );
}

/** One to five stars; clicking the current number of stars clears them. */
export function Stars({ shot, large }: { shot: Shot; large?: boolean }) {
  return (
    <div className={`stars ${large ? "large" : ""}`} role="radiogroup" aria-label="Rating">
      {[1, 2, 3, 4, 5].map((n) => (
        <button key={n} role="radio" aria-checked={shot.rating === n} className={n <= shot.rating ? "on" : ""} onClick={() => stars(shot.id, shot.rating === n ? 0 : n)} aria-label={`${n} star${n > 1 ? "s" : ""}`} title={`${n} (key ${n})`}>
          ★
        </button>
      ))}
    </div>
  );
}

export function FavReject({ shot, labels }: { shot: Shot; labels?: boolean }) {
  if (labels)
    return (
      <>
        <button className={`btn outline ${shot.pick === 1 ? "on-fav" : ""}`} aria-pressed={shot.pick === 1} onClick={() => rate(shot.id, shot.pick === 1 ? 0 : 1)} title="F">
          <IconHeart filled={shot.pick === 1} />
          Favourite
        </button>
        <button className={`btn outline ${shot.pick === -1 ? "on-rej" : ""}`} aria-pressed={shot.pick === -1} onClick={() => rate(shot.id, shot.pick === -1 ? 0 : -1)} title="Delete">
          <IconReject />
          {shot.pick === -1 ? "Rejected" : "Reject"}
        </button>
      </>
    );
  return (
    <>
      <button className={`icon-btn fav ${shot.pick === 1 ? "on" : ""}`} aria-pressed={shot.pick === 1} onClick={() => rate(shot.id, shot.pick === 1 ? 0 : 1)} title="Favourite (F)" aria-label="Favourite">
        <IconHeart filled={shot.pick === 1} />
      </button>
      <button className={`icon-btn fav rej ${shot.pick === -1 ? "on" : ""}`} aria-pressed={shot.pick === -1} onClick={() => rate(shot.id, shot.pick === -1 ? 0 : -1)} title="Reject (Delete)" aria-label="Reject">
        <IconReject />
      </button>
    </>
  );
}
