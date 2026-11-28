import { useEffect, useRef } from "react";
import { openIn, send, toast, useApp } from "../api";

const NAMES = [
  { value: "{project}_{seq}", text: "Project and number", example: (p: string) => `${p}_0042.NEF` },
  { value: "{project}_{date}_{seq}", text: "Project, date and number", example: (p: string) => `${p}_${today()}_0042.NEF` },
  { value: "{camera}", text: "As the camera names them", example: () => "DSC_1234.NEF" },
];

function today() {
  return new Date().toISOString().slice(0, 10).replace(/-/g, "");
}

export function getTheme() {
  try {
    return localStorage.getItem("mcapture.theme") || "dark";
  } catch {
    return "dark";
  }
}

export function applyTheme(t = getTheme()) {
  document.documentElement.dataset.theme = t;
}

export function SettingsSheet({ open, onClose }: { open: boolean; onClose: () => void }) {
  const settings = useApp((s) => s.settings);
  const folder = useApp((s) => s.folder);
  const platform = useApp((s) => s.platform);
  const appVersion = useApp((s) => s.appVersion);
  const update = useApp((s) => s.update);
  const store = useApp((s) => s.store);
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    if (open) ref.current?.showModal();
    else ref.current?.close();
  }, [open]);
  const project = settings.project.replace(/ /g, "-");
  const dark = getTheme() === "dark";
  return (
    <dialog ref={ref} className="sheet" onClose={onClose} onClick={(e) => e.target === ref.current && onClose()} aria-labelledby="settings-title">
      <h1 id="settings-title">Settings</h1>
      <div className="panel-label">Name new files</div>
      {NAMES.map((n) => (
        <label key={n.value} className="choice">
          <input type="radio" name="naming" checked={settings.naming === n.value} onChange={() => send({ t: "settings", settings: { naming: n.value } })} />
          <span>
            {n.text}
            <small>{n.example(project)}</small>
          </span>
        </label>
      ))}
      <div className="panel-label">Appearance</div>
      <label className="switch-row">
        Dark mode
        <input
          type="checkbox"
          role="switch"
          defaultChecked={dark}
          onChange={(e) => {
            const t = e.target.checked ? "dark" : "light";
            try {
              localStorage.setItem("mcapture.theme", t);
            } catch {
              /* private mode */
            }
            applyTheme(t);
          }}
        />
        <span className="switch" aria-hidden />
      </label>
      <div className="panel-label">Where shots are saved</div>
      <p className="sharelink">{folder}</p>
      <p className="panel-note">Stars and rejects reach Lightroom from the .xmp file beside each raw, and favourites as the keyword Favourite.</p>
      <div className="panel-label">Updates</div>
      <p className="panel-note" style={{ marginTop: 0 }}>
        Version {appVersion || "unknown"}.{" "}
        {store ? "The App Store keeps mCapture up to date." : `mCapture updates itself: new versions install in the background${update ? `, and ${update} is ready for a restart.` : "."}`}
      </p>
      <div className="panel-label">Help</div>
      <button
        className="link"
        onClick={async () => {
          const r = await fetch("/api/diagnostics").catch(() => null);
          const text = r?.ok ? JSON.stringify(await r.json(), null, 2) : "";
          try {
            await navigator.clipboard.writeText(text);
            toast("ok", "Support details copied. Paste them into your message.");
          } catch {
            toast("warn", "Could not copy the support details.");
          }
        }}
      >
        Copy support details
      </button>
      <p className="panel-note">What the camera reported and the last error, to paste when something does not work.</p>
      <div className="row">
        {platform === "macos" && (
          <button className="btn outline" onClick={() => openIn("folder")}>
            Show in Finder
          </button>
        )}
        <button className="btn" onClick={onClose} autoFocus>
          Done
        </button>
      </div>
    </dialog>
  );
}
