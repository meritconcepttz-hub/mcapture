import { useEffect, useState } from "react";
import { discover, send, useApp } from "../api";

/** Shown on the stage until a camera is connected: find it, pair it. */
export function ConnectPanel() {
  const status = useApp((s) => s.status);
  const found = useApp((s) => s.found);
  const searching = useApp((s) => s.searching);
  const lastHost = useApp((s) => s.settings.lastHost);
  const [host, setHost] = useState(lastHost);
  useEffect(() => setHost((h) => h || lastHost), [lastHost]);
  useEffect(() => {
    if (status.phase === "idle" && found === null && !searching) discover();
  }, [status.phase]); // eslint-disable-line

  const go = (h: string, port?: number) => send({ t: "connect", host: h.trim(), ...(port ? { port } : {}) });

  if (status.phase === "pairing") {
    return (
      <section className="connect connect-pair" aria-live="polite">
        <h1>Pair with the {status.model || "camera"}</h1>
        <p>Check that the camera shows the same code.</p>
        <div className="pair-code" aria-label={`Code ${status.pairCode.split("").join(" ")}`}>
          {status.pairCode.split("").map((d, i) => (
            <span key={i}>{d}</span>
          ))}
        </div>
        <div className="row">
          <button className="btn btn-primary" onClick={() => send({ t: "pairConfirm" })} autoFocus>
            The codes match
          </button>
          <button className="btn" onClick={() => send({ t: "cancel" })}>
            Cancel
          </button>
        </div>
        <p className="fine">You pair once. After that this device connects without a code, as long as the camera uses the same network profile.</p>
      </section>
    );
  }

  if (status.phase === "confirming") {
    return (
      <section className="connect connect-pair" aria-live="polite">
        <h1>Press OK on the camera</h1>
        <p>The camera asks you to confirm this device. Once you do, it restarts its Wi-Fi and mCapture reconnects by itself.</p>
        <div className="spinner" aria-hidden />
        <button className="btn" onClick={() => send({ t: "cancel" })}>
          Cancel
        </button>
      </section>
    );
  }

  if (status.phase === "connecting" || status.phase === "reconnecting") {
    return (
      <section className="connect" aria-live="polite">
        <h1>{status.phase === "connecting" ? `Connecting to ${status.host}` : `Reconnecting to the ${status.model || "camera"}`}</h1>
        {status.phase === "reconnecting" && <p>{status.error ? `The connection dropped (${status.error}). Trying again.` : "The camera is restarting its Wi-Fi."}</p>}
        <div className="spinner" aria-hidden />
        <button className="btn" onClick={() => send({ t: "cancel" })}>
          Stop
        </button>
      </section>
    );
  }

  return (
    <section className="connect">
      <h1>Connect a camera</h1>
      {status.phase === "error" && (
        <p className="connect-error" role="alert">
          {status.error}
        </p>
      )}

      <div className="connect-cols">
        <div className="connect-find">
          <div className="connect-find-head">
            <h2>On this network</h2>
            <button className="btn btn-quiet" onClick={discover} disabled={searching}>
              {searching ? "Searching…" : "Search again"}
            </button>
          </div>
          <ul className="found" aria-busy={searching}>
            {found?.map((c) => (
              <li key={c.host}>
                <button className="found-item" onClick={() => go(c.host, c.port)}>
                  <strong>{c.name}</strong>
                  <span>
                    {c.host}
                    {c.paired === false ? ", ready to pair" : c.paired ? ", paired" : ""}
                  </span>
                </button>
              </li>
            ))}
            {found && found.length === 0 && !searching && <li className="found-none">No camera found. Check the steps on the right, or type its address below.</li>}
            {searching && !found?.length && <li className="found-none">Looking for cameras…</li>}
          </ul>
          <form
            className="connect-manual"
            onSubmit={(e) => {
              e.preventDefault();
              if (host.trim()) go(host);
            }}
          >
            <label htmlFor="host">Camera address</label>
            <div className="row">
              <input id="host" value={host} onChange={(e) => setHost(e.target.value)} placeholder="192.168.1.1" inputMode="decimal" autoComplete="off" spellCheck={false} />
              <button className="btn btn-primary" type="submit" disabled={!host.trim()}>
                Connect
              </button>
            </div>
            <button type="button" className="btn btn-quiet" onClick={() => go("192.168.1.1")}>
              Joined the camera's own Wi-Fi? Connect to 192.168.1.1
            </button>
          </form>
        </div>

        <ol className="connect-steps">
          <li>
            On the camera, open <b>Network menu</b> › <b>Connect to computer</b>, and set <b>Connection type</b> to <b>Camera control</b>.
          </li>
          <li>
            In <b>Network settings</b>, create a profile: <b>Search for Wi-Fi network</b> to join the studio Wi-Fi this device is on, or <b>Direct connection to computer</b> to have the camera make its own network.
          </li>
          <li>Wait until the profile shows in green, then pick the camera here.</li>
          <li>A ZR, Z8, Z9 or Zf shows a code the first time. Check it matches and press OK on the camera.</li>
        </ol>
      </div>
    </section>
  );
}
