import type { Crop, Grid } from "../view";

const PHI = 0.381966;

/** Composition grid and crop mask, drawn over a picture of aspect `aspect`. */
export function Guides({ grid, crop, aspect }: { grid: Grid; crop: Crop; aspect: number }) {
  // Work in a 1000-wide box of the picture's shape.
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
  const lines: [number, number, number, number][] = [];
  const v = (f: number) => lines.push([cx + cw * f, cy, cx + cw * f, cy + ch]);
  const h = (f: number) => lines.push([cx, cy + ch * f, cx + cw, cy + ch * f]);
  if (grid === "thirds") [1 / 3, 2 / 3].forEach((f) => (v(f), h(f)));
  if (grid === "golden") [PHI, 1 - PHI].forEach((f) => (v(f), h(f)));
  if (grid === "centre") {
    v(0.5);
    h(0.5);
  }
  if (grid === "diagonal") {
    lines.push([cx, cy, cx + cw, cy + ch], [cx + cw, cy, cx, cy + ch]);
  }
  return (
    <svg className="guides" viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" aria-hidden>
      {crop !== "none" && (
        <>
          <path d={`M0 0H${W}V${H}H0Z M${cx} ${cy}V${cy + ch}H${cx + cw}V${cy}Z`} fill="rgba(20,20,20,0.62)" fillRule="evenodd" />
          <rect x={cx} y={cy} width={cw} height={ch} fill="none" stroke="rgba(243,243,242,0.85)" strokeWidth={1.5} vectorEffect="non-scaling-stroke" />
        </>
      )}
      {lines.map(([x1, y1, x2, y2], i) => (
        <line key={i} x1={x1} y1={y1} x2={x2} y2={y2} stroke="rgba(243,243,242,0.55)" strokeWidth={1} vectorEffect="non-scaling-stroke" />
      ))}
    </svg>
  );
}

/** The focus point marker: corner brackets, like the camera draws them. */
export function AfMark({ at, tone = "af" }: { at: [number, number]; tone?: "af" | "ok" | "warn" | "bad" }) {
  return <div className={`afmark afmark-${tone}`} style={{ left: `${at[0] * 100}%`, top: `${at[1] * 100}%` }} aria-hidden />;
}
