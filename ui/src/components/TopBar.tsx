import { useEffect, useRef, useState } from "react";
import qrcode from "qrcode-generator";
import { send, useApp } from "../api";
import { setView, useView } from "../view";

export function TopBar({ onSettings }: { onSettings: () => void }) {
  const role = useApp((s) => s.role);
  const online = useApp((s) => s.online);
  const status = useApp((s) => s.status);
  const project = useApp((s) => s.settings.project);
  const battery = useApp((s) => s.props.find((p) => p.key === "battery"));
  const mode = useView((v) => v.mode);

  const pill =
    status.phase === "connected"
      ? { tone: "ok", text: `${status.model}${battery ? `, ${battery.text}` : ""}` }
      : status.phase === "reconnecting"
        ? { tone: "warn", text: "Reconnecting" }
        : status.phase === "pairing" || status.phase === "confirming"
          ? { tone: "warn", text: "Pairing" }
          : status.phase === "connecting"
            ? { tone: "warn", text: "Connecting" }
            : { tone: "off", text: "No camera" };

  return (
    <header className="topbar">
      <div className="brand">
        <img src="/icon.svg" alt="" width={22} height={22} />
        <span>mCapture</span>
      </div>
      {role === "operator" ? <ProjectPicker /> : <span className="project-name">{project}</span>}
      <div className="topbar-mid">
        {role === "operator" && (
          <div className="seg seg-mode" role="radiogroup" aria-label="Show">
            <button role="radio" aria-checked={mode === "live"} className={mode === "live" ? "on" : ""} onClick={() => setView({ mode: "live", loupe: null, held: false })} title="L">
              Live
            </button>
            <button role="radio" aria-checked={mode === "review"} className={mode === "review" ? "on" : ""} onClick={() => setView({ mode: "review", held: true })} title="L">
              Review
            </button>
          </div>
        )}
      </div>
      {!online && <span className="pill pill-bad">Engine offline</span>}
      {role === "operator" && (
        <span className={`pill pill-${pill.tone}`} aria-live="polite">
          {pill.text}
        </span>
      )}
      {role === "operator" && <ShareButton />}
      {role === "operator" && (
        <button className="btn btn-quiet" onClick={onSettings}>
          Settings
        </button>
      )}
    </header>
  );
}

function ProjectPicker() {
  const projects = useApp((s) => s.projects);
  const project = useApp((s) => s.settings.project);
  const [naming, setNaming] = useState(false);
  const [name, setName] = useState("");
  if (naming) {
    return (
      <form
        className="project-new"
        onSubmit={(e) => {
          e.preventDefault();
          if (name.trim()) send({ t: "project", name: name.trim() });
          setNaming(false);
          setName("");
        }}
      >
        <input autoFocus aria-label="New project name" placeholder="Client, product, date" value={name} onChange={(e) => setName(e.target.value)} onKeyDown={(e) => e.key === "Escape" && setNaming(false)} />
        <button className="btn btn-primary" type="submit">
          Start project
        </button>
      </form>
    );
  }
  const all = projects.includes(project) ? projects : [project, ...projects];
  return (
    <select
      className="project"
      aria-label="Project"
      value={project}
      onChange={(e) => (e.target.value === "\u0000new" ? setNaming(true) : send({ t: "project", name: e.target.value }))}
    >
      {all.map((p) => (
        <option key={p} value={p}>
          {p}
        </option>
      ))}
      <option value={"\u0000new"}>New project…</option>
    </select>
  );
}

function ShareButton() {
  const share = useApp((s) => s.share);
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const close = (e: PointerEvent) => !ref.current?.contains(e.target as Node) && setOpen(false);
    window.addEventListener("pointerdown", close);
    return () => window.removeEventListener("pointerdown", close);
  }, [open]);
  const qr = share.url ? qrSvg(share.url) : "";
  return (
    <div className="share" ref={ref}>
      <button className={`btn btn-quiet ${share.on ? "is-on" : ""}`} aria-expanded={open} onClick={() => setOpen(!open)}>
        {share.on ? "Client view on" : "Client view"}
      </button>
      {open && (
        <div className="popover share-pop" role="dialog" aria-label="Client view">
          <p>Let a client or art director follow the shoot on their own iPad, phone or laptop, on this Wi-Fi. They see each shot as it arrives and can pick, rate and leave notes. They cannot change the camera.</p>
          {share.on ? (
            <>
              <div className="qr" dangerouslySetInnerHTML={{ __html: qr }} aria-label="QR code for the client view" />
              <input readOnly value={share.url} onFocus={(e) => e.target.select()} aria-label="Client view address" />
              <div className="row">
                <button className="btn" onClick={() => navigator.clipboard?.writeText(share.url)}>
                  Copy link
                </button>
                <button className="btn btn-quiet" onClick={() => send({ t: "share", on: false })}>
                  Turn off
                </button>
              </div>
            </>
          ) : (
            <>
              {share.error && <p className="connect-error">{share.error}</p>}
              <button className="btn btn-primary" onClick={() => send({ t: "share", on: true })}>
                Turn on client view
              </button>
            </>
          )}
        </div>
      )}
    </div>
  );
}

function qrSvg(text: string) {
  const q = qrcode(0, "M");
  q.addData(text);
  q.make();
  return q.createSvgTag({ cellSize: 4, margin: 2, scalable: true });
}
