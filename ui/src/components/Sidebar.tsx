import { useEffect, useRef, useState } from "react";
import qrcode from "qrcode-generator";
import { discover, send, useApp } from "../api";
import { goLive, setView } from "../view";
import { IconCamera, IconGear, IconShare } from "./Icons";

const TILE = "M40 0 L78 0 A22 22 0 0 1 100 22 L100 78 A22 22 0 0 1 78 100 L22 100 A22 22 0 0 1 0 78 L0 40 A40 40 0 0 1 40 0 Z";
import { GLYPH } from "../glyph";

/** mCapture's mark, drawn as mLibrary draws its own: the suite tile and the letters. */
export function Mark({ className = "brand-icon" }: { className?: string }) {
  return (
    <svg className={className} viewBox="0 0 100 100" aria-hidden focusable="false">
      <path d={TILE} fill="#103E5E" />
      <path d={GLYPH} fill="#F7F5F0" />
    </svg>
  );
}

export function Brand() {
  return (
    <div className="brand">
      <Mark />
      <span>
        <span className="m">m</span>Capture
      </span>
    </div>
  );
}

export function Sidebar({ onSettings, onShare }: { onSettings: () => void; onShare: () => void }) {
  return (
    <aside className="side" aria-label="Camera and projects" data-tauri-drag-region>
      <Brand />
      <div className="side-scroll">
        <CameraSection />
        <ProjectSection />
      </div>
      <div className="side-foot">
        <ShareButton onClick={onShare} />
        <button className="settings-btn" onClick={onSettings}>
          <IconGear />
          <span>Settings</span>
        </button>
        <button className="suite-btn" type="button" data-suite data-app="capture" data-up data-by />
      </div>
    </aside>
  );
}

function CameraSection() {
  const status = useApp((s) => s.status);
  const wifi = useApp((s) => s.found);
  const usb = useApp((s) => s.usb);
  const found = [...usb, ...wifi];
  const searching = useApp((s) => s.searching);
  const battery = useApp((s) => s.props.find((p) => p.key === "battery"));
  const connected = status.phase === "connected";
  const busy = ["connecting", "pairing", "confirming", "reconnecting"].includes(status.phase);

  // Keep looking for cameras while none is connected.
  useEffect(() => {
    if (connected || busy) return;
    discover();
    const t = setInterval(discover, 6000);
    return () => clearInterval(t);
  }, [connected, busy]);

  const others = found.filter((f) => !(connected && f.host === status.host));
  return (
    <>
      <div className="side-label">
        <span>Camera</span>
        {!connected && !busy && searching && <span>Looking…</span>}
      </div>
      {(connected || busy) && (
        <button className="side-row two" aria-current={connected} onClick={goLive}>
          <span className={`dot ${connected ? "on" : "wait"}`} />
          <span className="grow">
            <span className="t">{status.model || where(status.host)}</span>
            <span className="sub">{connected ? where(status.host) : status.phase === "pairing" || status.phase === "confirming" ? "Pairing" : status.phase === "reconnecting" ? "Reconnecting" : "Connecting"}</span>
          </span>
          {connected && battery && <span className="num">{battery.text}</span>}
        </button>
      )}
      {!connected &&
        !busy &&
        others.map((c) => (
          <button key={c.host} className="side-row two" onClick={() => send({ t: "connect", host: c.host, port: c.port })} title={`Connect to ${c.host}`}>
            <IconCamera />
            <span className="grow">
              <span className="t">{c.name}</span>
              <span className="sub">{where(c.host)}</span>
            </span>
          </button>
        ))}
      {!connected && !busy && !others.length && <p className="netlink" style={{ cursor: "default", textDecoration: "none" }}>No camera found yet</p>}
    </>
  );
}

function ProjectSection() {
  const projects = useApp((s) => s.projects);
  const current = useApp((s) => s.settings.project);
  const [naming, setNaming] = useState(false);
  const [name, setName] = useState("");
  const list = projects.some((p) => p.name === current) ? projects : [{ name: current, count: 0 }, ...projects];
  const open = (n: string) => {
    send({ t: "project", name: n });
    setView({ shotId: null });
  };
  return (
    <>
      <div className="side-label">Projects</div>
      {list.map((p) => (
        <button key={p.name} className="side-row" aria-current={p.name === current} onClick={() => p.name !== current && open(p.name)}>
          <span className="grow t">{p.name}</span>
          <span className="num">{p.count}</span>
        </button>
      ))}
      {naming ? (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            if (name.trim()) open(name.trim());
            setNaming(false);
            setName("");
          }}
        >
          <input className="side-input" autoFocus placeholder="Client, product or date" value={name} onChange={(e) => setName(e.target.value)} onBlur={() => !name && setNaming(false)} onKeyDown={(e) => e.key === "Escape" && setNaming(false)} aria-label="New project name" />
        </form>
      ) : (
        <button className="side-row add" onClick={() => setNaming(true)}>
          <span style={{ width: 16, textAlign: "center" }}>+</span>
          New project
        </button>
      )}
    </>
  );
}

function ShareButton({ onClick }: { onClick: () => void }) {
  const on = useApp((s) => s.share.on);
  return (
    <button className="btn outline wide" onClick={onClick}>
      {on ? <span className="dot on" /> : <IconShare />}
      {on ? "Client is watching" : "Share with client"}
    </button>
  );
}

/** One click turns sharing on and shows where to point the client. */
export function ShareSheet({ open, onClose }: { open: boolean; onClose: () => void }) {
  const share = useApp((s) => s.share);
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    if (open) {
      if (!share.on) send({ t: "share", on: true });
      ref.current?.showModal();
    } else ref.current?.close();
  }, [open]); // eslint-disable-line
  const qr = share.url ? qrSvg(share.url) : "";
  return (
    <dialog ref={ref} className="sheet" onClose={onClose} onClick={(e) => e.target === ref.current && onClose()} aria-labelledby="share-title">
      <h1 id="share-title">Share with client</h1>
      <div style={{ display: "grid", gap: 12 }}>
        <p className="dim" style={{ fontSize: 13 }}>
          On the same Wi-Fi, the client scans this with their iPad or phone. They see each shot as it lands and can mark favourites. They cannot change the camera.
        </p>
        {share.on && qr ? (
          <>
            <div className="qr" dangerouslySetInnerHTML={{ __html: qr }} role="img" aria-label="QR code for the client" />
            <div className="sharelink">{share.url}</div>
          </>
        ) : share.error ? (
          <p className="error">{share.error}</p>
        ) : (
          <div className="searching">
            <span className="spinner" /> Getting the link ready…
          </div>
        )}
      </div>
      <div className="row">
        {share.on && (
          <button
            className="btn outline"
            onClick={() => {
              send({ t: "share", on: false });
              onClose();
            }}
          >
            Stop sharing
          </button>
        )}
        {share.on && (
          <button className="btn outline" onClick={() => navigator.clipboard?.writeText(share.url)}>
            Copy link
          </button>
        )}
        <button className="btn" onClick={onClose} autoFocus>
          Done
        </button>
      </div>
    </dialog>
  );
}

function qrSvg(text: string) {
  const q = qrcode(0, "M");
  q.addData(text);
  q.make();
  return q.createSvgTag({ cellSize: 4, margin: 0, scalable: true });
}

/** Where a camera is, in words: its address, or the cable. */
export function where(host: string) {
  if (host.startsWith("usb:")) return "USB cable";
  if (host === "127.0.0.1") return "Built into mCapture";
  return host;
}
