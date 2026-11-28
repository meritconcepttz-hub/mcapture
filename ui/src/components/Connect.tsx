import { useState } from "react";
import { send, useApp } from "../api";
import { IconCamera } from "./Icons";
import { where } from "./Sidebar";

/** The viewer until a camera is connected: pick it, or pair it. */
export function Connect() {
  const status = useApp((s) => s.status);
  const wifi = useApp((s) => s.found);
  const usb = useApp((s) => s.usb);
  const found = [...usb, ...wifi];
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
    const text = status.phase === "confirming" ? "Press OK on the camera" : status.phase === "connecting" ? `Connecting to ${status.model || where(status.host)}` : `Reconnecting to ${status.model || "the camera"}`;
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
      <p className="lead">Plug the camera in with a USB-C cable, or turn on its Wi-Fi connection to this computer. It appears here.</p>
      {status.phase === "error" && <p className="error" role="alert">{status.error}</p>}
      <div className="cams">
        {found.map((c) => (
          <button key={c.host} className="cam" onClick={() => go(c.host, c.port)}>
            <IconCamera />
            <span className="grow">
              <b style={{ fontWeight: 500 }}>{c.name}</b>
              <span className="sub">{where(c.host)}</span>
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
      <button className="link" onClick={() => send({ t: "demo" })}>
        No camera with you? Try the demo camera
      </button>
      <details className="how" open={!found.length}>
        <summary>Set up the camera (once)</summary>
        <ol>
          <li>
            On the camera, turn <b>Airplane mode</b> off and end any <b>Connect to smart device</b> (SnapBridge) connection.
          </li>
          <li>
            Open <b>Network menu › Connect to computer</b>. If there is a <b>Connection type</b>, choose <b>Camera control</b>.
          </li>
          <li>
            Choose <b>Network settings › Create profile</b>, keep the name, then <b>Search for Wi-Fi network</b> and pick the Wi-Fi this device is on. Enter its password and choose <b>Obtain automatically</b>.
            Away from Wi-Fi, choose <b>Direct connection to computer</b> instead and join the network the camera shows.
          </li>
          <li>
            When the camera says <b>Start pairing</b> and asks for the Wireless Transmitter Utility, leave it on that screen: mCapture does the pairing. The camera appears above in a few seconds. Click it, check the code matches, click <b>Yes, pair</b> and press OK on the camera.
          </li>
          <li>From then on, switch the camera's profile on (it shows in green) and mCapture connects by itself.</li>
        </ol>
      </details>
    </div>
  );
}
