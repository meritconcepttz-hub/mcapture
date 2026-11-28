import { useEffect, useRef, useState } from "react";
import { send, useApp } from "../api";

export function SettingsDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const settings = useApp((s) => s.settings);
  const folder = useApp((s) => s.folder);
  const [draft, setDraft] = useState(settings);
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    if (open) {
      setDraft(settings);
      ref.current?.showModal();
    } else ref.current?.close();
  }, [open]); // eslint-disable-line

  const example = draft.naming
    .replace("{project}", settings.project.replace(/ /g, "-"))
    .replace("{seq}", "0042")
    .replace("{camera}", "DSC_1234")
    .replace("{date}", new Date().toISOString().slice(0, 10).replace(/-/g, ""));

  return (
    <dialog ref={ref} className="dialog" onClose={onClose} aria-labelledby="settings-title">
      <form
        method="dialog"
        onSubmit={() => {
          send({ t: "settings", settings: draft });
          onClose();
        }}
      >
        <h1 id="settings-title">Settings</h1>

        <label className="field">
          <span>File names</span>
          <input value={draft.naming} onChange={(e) => setDraft({ ...draft, naming: e.target.value })} spellCheck={false} />
          <small>
            Use {"{project}"}, {"{seq}"}, {"{camera}"} and {"{date}"}. The next file would be called <b>{example}.NEF</b>.
          </small>
        </label>

        <label className="field">
          <span>Show each new shot for</span>
          <select value={draft.reviewSeconds} onChange={(e) => setDraft({ ...draft, reviewSeconds: Number(e.target.value) })}>
            {[2, 3, 5, 8].map((n) => (
              <option key={n} value={n}>
                {n} seconds, then back to live view
              </option>
            ))}
            <option value={0}>Until I go back to live view</option>
          </select>
        </label>

        <label className="field">
          <span>Lightroom watched folder</span>
          <input value={draft.lightroomFolder} placeholder="/Users/you/Pictures/Lightroom Auto Import" onChange={(e) => setDraft({ ...draft, lightroomFolder: e.target.value })} spellCheck={false} />
          <small>
            A copy of every original goes here too. In Lightroom Classic, choose File › Auto Import › Auto Import Settings and watch this folder. Leave empty to skip.
          </small>
        </label>

        <label className="check">
          <input type="checkbox" checked={draft.writeXmp} onChange={(e) => setDraft({ ...draft, writeXmp: e.target.checked })} />
          Save ratings and labels in .xmp files beside raw files, so Lightroom reads them
        </label>

        <p className="field-note">
          Shots are saved in <b>{folder || "the mCapture folder"}</b>.
        </p>

        <div className="row row-end">
          <button className="btn" type="button" onClick={onClose}>
            Cancel
          </button>
          <button className="btn btn-primary" type="submit">
            Save settings
          </button>
        </div>
      </form>
    </dialog>
  );
}
