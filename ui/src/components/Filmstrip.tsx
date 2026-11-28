import { useEffect, useMemo, useRef } from "react";
import { media, useApp } from "../api";
import type { Shot } from "../types";
import { setView, useView, type Filter } from "../view";

export function visible(shots: Shot[], f: Filter) {
  return shots.filter((s) => (f === "picks" ? s.pick === 1 : f === "rated" ? s.rating >= 3 : f === "unrejected" ? s.pick !== -1 : true));
}

const FILTERS: { value: Filter; text: string }[] = [
  { value: "all", text: "All" },
  { value: "unrejected", text: "Not rejected" },
  { value: "picks", text: "Picks" },
  { value: "rated", text: "3 stars and up" },
];

export function Filmstrip() {
  const shots = useApp((s) => s.shots);
  const transfers = useApp((s) => s.transfers);
  const { shotId, mode, filter } = useView((v) => v);
  const list = useMemo(() => visible(shots, filter), [shots, filter]);
  const current = shotId ?? shots[shots.length - 1]?.id;
  const strip = useRef<HTMLOListElement>(null);
  useEffect(() => {
    strip.current?.querySelector(".is-current")?.scrollIntoView({ inline: "nearest", block: "nearest" });
  }, [current, list.length]);
  const picks = shots.filter((s) => s.pick === 1).length;
  return (
    <nav className="filmstrip" aria-label="Shots">
      <div className="filmstrip-bar">
        <span className="filmstrip-count">
          {shots.length} {shots.length === 1 ? "shot" : "shots"}
          {picks > 0 && `, ${picks} picked`}
        </span>
        <select aria-label="Show" value={filter} onChange={(e) => setView({ filter: e.target.value as Filter })}>
          {FILTERS.map((f) => (
            <option key={f.value} value={f.value}>
              {f.text}
            </option>
          ))}
        </select>
      </div>
      <ol ref={strip}>
        {list.map((s) => {
          const t = transfers[s.id];
          const v = s.analysis?.verdict;
          return (
            <li key={s.id}>
              <button
                className={`thumb ${s.id === current && mode === "review" ? "is-current" : ""} ${s.pick === -1 ? "is-rejected" : ""}`}
                onClick={() => setView({ mode: "review", shotId: s.id, held: true, loupe: null })}
                aria-label={`${s.name}${s.rating ? `, ${s.rating} stars` : ""}${s.pick === 1 ? ", picked" : s.pick === -1 ? ", rejected" : ""}`}
              >
                {s.hasPreview ? <img src={media(s, "thumb.jpg")} alt="" loading="lazy" /> : <span className="thumb-wait" />}
                <span className="thumb-seq">{s.seq}</span>
                {v && <span className={`thumb-dot thumb-${v}`} title={s.analysis?.note} />}
                {s.label && <span className={`thumb-label label-${s.label.toLowerCase()}`} />}
                {(s.rating > 0 || s.pick === 1) && (
                  <span className="thumb-meta">
                    {s.pick === 1 && "Pick "}
                    {s.rating > 0 && "★".repeat(s.rating)}
                  </span>
                )}
                {t && s.status === "incoming" && (
                  <span className="thumb-progress">
                    <span style={{ width: `${(t.done / Math.max(1, t.total)) * 100}%` }} />
                  </span>
                )}
                {s.status === "error" && <span className="thumb-error">Failed</span>}
              </button>
            </li>
          );
        })}
      </ol>
    </nav>
  );
}
