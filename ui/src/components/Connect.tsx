import { useState } from "react";
import { send, useApp } from "../api";
import { IconCamera } from "./Icons";

/** The viewer until a camera is connected: pick it, or pair it. */
export function Connect() {
  const status = useApp((s) => s.status);
  const found = useApp((s) => s.found);
  const [addr, setAddr] = useState("");
  const [typing, setTyping] = useState(false);
  const go = (host: string, port?: number) => send({ t: "connect", host: host.trim(), ...(port ? { port } : {}) });

  if (status.phase === "pairing") {
    return (
      <div className="empty center" aria-live="polite">
        <h1>Is this the code on the camera?</h1>
        <div className="code" aria-label={`Code ${status.pairCode.split("").join(" ")}`}>
          {status.pairCode.split("").map((d, i) => (
            <span key={i}>{d}</span>
          ))}
        </div>
        <div className="row" style={{ justifyContent: "center" }}>
          <button className="btn outline" onClick={() => send({ t: "cancel" })}>
            Cancel
          </button>
          <button className="btn" onClick={() => send({ t: "pairConfirm" })} autoFocus>
            Yes, pair
          </button>
        </div>
        <p className="lead" style={{ fontSize: 13 }}>
          You only do this once for each camera.
        </p>
      </div>
    );
  }

  if (status.phase === "confirming" || status.phase === "connecting" || status.phase === "reconnecting") {
    const text = status.phase === "confirming" ? "Press OK on the camera" : status.phase === "connecting" ? `Connecting to ${status.model || status.host}` : `Reconnecting to ${status.model || "the camera"}`;
    return (
      <div className="empty center" aria-live="polite">
        <span className="spinner" style={{ width: 22, height: 22 }} />
        <h1>{text}</h1>
        {status.phase === "confirming" && <p className="lead">It then restarts its Wi-Fi, and mCapture reconnects by itself.</p>}
        <button className="btn outline" onClick={() => send({ t: "cancel" })}>
          Cancel
        </button>
      </div>
    );
  }

  return (
    <div className="empty">
      <h1>Connect your camera</h1>
      <p className="lead">Turn on the camera's Wi-Fi connection to this computer, and it appears here.</p>
      {status.phase === "error" && <p className="error" role="alert">{status.error}</p>}
      <div className="cams">
        {found.map((c) => (
          <button key={c.host} className="cam" onClick={() => go(c.host, c.port)}>
            <IconCamera />
            <span className="grow">
              <b style={{ fontWeight: 500 }}>{c.name}</b>
              <span className="sub">{c.host}</span>
            </span>
            <span className="btn small">Connect</span>
          </button>
        ))}
        {!found.length && (
          <div className="searching">
            <span className="spinner" /> Looking for cameras on this network…
          </div>
        )}
      </div>
      {typing ? (
        <form
          className="addr"
          onSubmit={(e) => {
            e.preventDefault();
            if (addr.trim()) go(addr);
          }}
        >
          <input className="field" autoFocus value={addr} onChange={(e) => setAddr(e.target.value)} placeholder="192.168.1.1" inputMode="decimal" spellCheck={false} aria-label="Camera address" />
          <button className="btn" type="submit" disabled={!addr.trim()}>
            Connect
          </button>
        </form>
      ) : (
        <button className="link" onClick={() => setTyping(true)}>
          Connect by address
        </button>
      )}
      <details className="how">
        <summary>Set up the camera</summary>
        <ol>
          <li>
            Open <b>Network menu › Connect to computer</b> and set <b>Connection type</b> to <b>Camera control</b>.
          </li>
          <li>
            In <b>Network settings</b>, create a profile that joins the same Wi-Fi as this device. In the field, choose <b>Direct connection to computer</b> and join the camera's own network instead.
          </li>
          <li>When the profile shows in green, the camera appears above.</li>
        </ol>
      </details>
    </div>
  );
}
