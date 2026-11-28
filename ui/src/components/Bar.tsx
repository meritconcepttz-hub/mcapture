import { useApp } from "../api";
import { CROPS, goLive, setView, useView } from "../view";
import { IconSidebar, IconView } from "./Icons";
import { Heading, Item, Popup, Separator } from "./Menu";
import { Brand } from "./Sidebar";

export function Bar({ onMenu }: { onMenu: () => void }) {
  const role = useApp((s) => s.role);
  const project = useApp((s) => s.settings.project);
  const count = useApp((s) => s.shots.length);
  const { mode, inspector } = useView((v) => v);
  const shots = useApp((s) => s.shots);
  return (
    <header className="bar" data-tauri-drag-region>
      {role === "operator" ? (
        <button className="icon-btn only-narrow" onClick={onMenu} aria-label="Camera and projects">
          <IconSidebar style={{ transform: "scaleX(-1)" }} />
        </button>
      ) : (
        <Brand />
      )}
      {role === "operator" && (
        <div className="seg" role="group" aria-label="Show">
          <button aria-pressed={mode === "live"} onClick={goLive} title="Live view (L)">
            Live
          </button>
          <button aria-pressed={mode === "review"} onClick={() => setView({ mode: "review", held: true, shotId: shots[shots.length - 1]?.id ?? null })} title="Review (L)">
            Review
          </button>
        </div>
      )}
      <div className="bar-title">
        <span className="t">{project}</span>
        <span className="dim">
          {count} {count === 1 ? "shot" : "shots"}
        </span>
      </div>
      <div className="bar-tools">
        <ViewMenu />
        <button className="icon-btn" aria-pressed={inspector} onClick={() => setView({ inspector: !inspector })} aria-label="Side panel" title="Side panel (I)">
          <IconSidebar />
        </button>
      </div>
    </header>
  );
}

function ViewMenu() {
  const v = useView((v) => v);
  return (
    <Popup label="View" className="icon-btn" align="end" button={<IconView />}>
      <Item checked={v.grid} keep onSelect={() => setView({ grid: !v.grid })} hint="G">
        Grid
      </Item>
      <Item checked={v.peaking} keep onSelect={() => setView({ peaking: !v.peaking })} hint="P">
        Focus peaking
      </Item>
      <Item checked={v.clipping} keep onSelect={() => setView({ clipping: !v.clipping })} hint="C">
        Clipping
      </Item>
      <Item checked={v.histogram} keep onSelect={() => setView({ histogram: !v.histogram })} hint="H">
        Histogram
      </Item>
      <Separator />
      <Heading>Crop guide</Heading>
      {CROPS.map((c) => (
        <Item key={c.value} checked={v.crop === c.value} onSelect={() => setView({ crop: c.value })}>
          {c.text}
        </Item>
      ))}
    </Popup>
  );
}
