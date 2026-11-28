import type { Crop } from "../view";

/** Rule-of-thirds grid and crop mask, over a picture of aspect `aspect`. */
export function Guides({ grid, crop, aspect }: { grid: boolean; crop: Crop; aspect: number }) {
  const W = 1000;
  const H = W / (aspect || 1.5);
  let cx = 0,
    cy = 0,
    cw = W,
    ch = H;
  if (crop !== "none") {
    const [a, b] = crop.split(":").map(Number);
    const r = a / b;
    if (r > W / H) {
      ch = W / r;
      cy = (H - ch) / 2;
    } else {
      cw = H * r;
      cx = (W - cw) / 2;
    }
  }
  if (!grid && crop === "none") return null;
  const lines = grid
    ? [1 / 3, 2 / 3].flatMap((f) => [
        [cx + cw * f, cy, cx + cw * f, cy + ch],
        [cx, cy + ch * f, cx + cw, cy + ch * f],
      ])
    : [];
  return (
    <svg className="guides" viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" aria-hidden>
      {crop !== "none" && <path d={`M0 0H${W}V${H}H0Z M${cx} ${cy}V${cy + ch}H${cx + cw}V${cy}Z`} fill="rgba(0,0,0,0.55)" fillRule="evenodd" />}
      {lines.map(([x1, y1, x2, y2], i) => (
        <line key={i} x1={x1} y1={y1} x2={x2} y2={y2} stroke="rgba(255,255,255,0.4)" strokeWidth={1} vectorEffect="non-scaling-stroke" />
      ))}
    </svg>
  );
}

/** The focus point: a square like the iPhone camera's. */
export function FocusMark({ at, tone = "af", pulse }: { at: [number, number]; tone?: "af" | "ok" | "warn" | "bad"; pulse?: number }) {
  return <div key={pulse} className={`focusmark focusmark-${tone} ${pulse ? "is-pulse" : ""}`} style={{ left: `${at[0] * 100}%`, top: `${at[1] * 100}%` }} aria-hidden />;
}
