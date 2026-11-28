import { useEffect, useMemo, useRef, useState } from "react";
import { media, openIn, rate, useApp } from "../api";
import type { Shot } from "../types";
import { setView, showShot, useView } from "../view";
import { IconHeart, IconReject } from "./Icons";
import { ContextMenu, Item, Separator } from "./Menu";

export function visible(shots: Shot[], favorites: boolean) {
  return favorites ? shots.filter((s) => s.pick === 1) : shots;
}

export function Filmstrip() {
  const shots = useApp((s) => s.shots);
  const role = useApp((s) => s.role);
  const platform = useApp((s) => s.platform);
  const transfers = useApp((s) => s.transfers);
  const { shotId, mode, favorites, ghostId } = useView((v) => v);
  const list = useMemo(() => visible(shots, favorites), [shots, favorites]);
  const current = mode === "review" || role === "client" ? (shotId ?? shots[shots.length - 1]?.id) : null;
  const strip = useRef<HTMLOListElement>(null);
  const [menu, setMenu] = useState<{ at: [number, number]; shot: Shot } | null>(null);
  useEffect(() => {
    strip.current?.querySelector(".current")?.scrollIntoView({ inline: "nearest", block: "nearest" });
    if (!current) strip.current?.scrollTo({ left: strip.current.scrollWidth });
  }, [current, list.length]);
  const favs = shots.filter((s) => s.pick === 1).length;

  return (
    <nav className="strip" aria-label="Shots">
      <div className="strip-head">
        <span>
          {shots.length} {shots.length === 1 ? "shot" : "shots"}
          {favs > 0 && `, ${favs} favourite${favs === 1 ? "" : "s"}`}
        </span>
        <div className="seg" role="group" aria-label="Show">
          <button aria-pressed={!favorites} onClick={() => setView({ favorites: false })}>
            All
          </button>
          <button aria-pressed={favorites} onClick={() => setView({ favorites: true })}>
            Favourites
          </button>
        </div>
      </div>
      <ol ref={strip}>
        {list.map((s) => {
          const t = transfers[s.id];
          const v = s.analysis?.verdict;
          return (
            <li key={s.id}>
              <button
                className={`thumb ${s.id === current ? "current" : ""} ${s.pick === -1 ? "rejected" : ""}`}
                onClick={() => showShot(s.id)}
                onContextMenu={(e) => {
                  e.preventDefault();
                  setMenu({ at: [e.clientX, e.clientY], shot: s });
                }}
                aria-label={`${s.name}${s.pick === 1 ? ", favourite" : s.pick === -1 ? ", rejected" : ""}`}
                title={s.name}
              >
                {s.hasPreview ? <img src={media(s, "thumb.jpg")} alt="" loading="lazy" draggable={false} /> : <span className="wait" />}
                {v && v !== "sharp" && <span className={`flag ${v}`} title={s.analysis?.note} />}
                {s.pick === 1 && (
                  <span className="mark fav">
                    <IconHeart filled />
                  </span>
                )}
                {s.pick === -1 && (
                  <span className="mark rej">
                    <IconReject />
                  </span>
                )}
                {t && s.status === "incoming" && (
                  <span className="bar2">
                    <i style={{ width: `${(t.done / Math.max(1, t.total)) * 100}%` }} />
                  </span>
                )}
              </button>
            </li>
          );
        })}
        {!list.length && <li className="strip-empty">{favorites ? "Shots you mark with the heart appear here." : "Shots appear here as you take them."}</li>}
      </ol>
      {menu && (
        <ContextMenu at={menu.at} onClose={() => setMenu(null)}>
          <Item checked={menu.shot.pick === 1} onSelect={() => rate(menu.shot.id, menu.shot.pick === 1 ? 0 : 1)} hint="F">
            Favourite
          </Item>
          <Item checked={menu.shot.pick === -1} onSelect={() => rate(menu.shot.id, menu.shot.pick === -1 ? 0 : -1)} hint="⌫">
            Reject
          </Item>
          {role === "operator" && (
            <>
              <Separator />
              <Item checked={ghostId === menu.shot.id} onSelect={() => setView({ ghostId: ghostId === menu.shot.id ? null : menu.shot.id, mode: "live" })}>
                Overlay on live view
              </Item>
              {platform === "macos" && (
                <>
                  <Separator />
                  <Item onSelect={() => openIn("photoshop", menu.shot.id)}>Open in Photoshop</Item>
                  <Item onSelect={() => openIn("lightroom", menu.shot.id)}>Open in Lightroom</Item>
                  <Item onSelect={() => openIn("affinity", menu.shot.id)}>Open in Affinity</Item>
                  <Item onSelect={() => openIn("finder", menu.shot.id)}>Show in Finder</Item>
                </>
              )}
            </>
          )}
        </ContextMenu>
      )}
    </nav>
  );
}
