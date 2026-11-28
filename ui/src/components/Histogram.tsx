import { useEffect, useRef } from "react";

interface Props {
  r: ArrayLike<number>;
  g: ArrayLike<number>;
  b: ArrayLike<number>;
  l: ArrayLike<number>;
  /** Values already scaled 0..1000 (shots) or raw counts (live). */
  scaled?: boolean;
  className?: string;
}

/** RGB histogram drawn additively, with luminance as an outline. */
export function Histogram({ r, g, b, l, scaled, className = "" }: Props) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const c = ref.current;
    if (!c) return;
    const dpr = window.devicePixelRatio || 1;
    const W = c.clientWidth * dpr;
    const H = c.clientHeight * dpr;
    c.width = W;
    c.height = H;
    const ctx = c.getContext("2d")!;
    ctx.clearRect(0, 0, W, H);
    let top = 1;
    if (!scaled) for (const arr of [r, g, b, l]) for (let i = 0; i < arr.length; i++) top = Math.max(top, arr[i]);
    const y = (v: number) => (scaled ? H - (v / 1000) * H : H - Math.sqrt(v / top) * H);
    const n = l.length;
    const bw = W / n;
    ctx.globalCompositeOperation = "lighter";
    const chans: [ArrayLike<number>, string][] = [
      [r, "rgba(214,80,80,0.75)"],
      [g, "rgba(90,190,110,0.75)"],
      [b, "rgba(80,120,220,0.8)"],
    ];
    for (const [arr, col] of chans) {
      ctx.fillStyle = col;
      ctx.beginPath();
      ctx.moveTo(0, H);
      for (let i = 0; i < n; i++) {
        ctx.lineTo(i * bw, y(arr[i]));
        ctx.lineTo((i + 1) * bw, y(arr[i]));
      }
      ctx.lineTo(W, H);
      ctx.fill();
    }
    ctx.globalCompositeOperation = "source-over";
    ctx.strokeStyle = "rgba(243,243,242,0.9)";
    ctx.lineWidth = dpr;
    ctx.beginPath();
    for (let i = 0; i < n; i++) {
      const yy = y(l[i]);
      if (i === 0) ctx.moveTo(0, yy);
      ctx.lineTo((i + 0.5) * bw, yy);
    }
    ctx.stroke();
    // Clipped ends: mark the first and last bins when they hold anything.
    ctx.fillStyle = "#C15A63";
    if (l[n - 1] > (scaled ? 40 : top * 0.002)) ctx.fillRect(W - 3 * dpr, 0, 3 * dpr, H);
    ctx.fillStyle = "#505BA6";
    if (l[0] > (scaled ? 40 : top * 0.002)) ctx.fillRect(0, 0, 3 * dpr, H);
  }, [r, g, b, l, scaled]);
  return <canvas ref={ref} className={`histogram ${className}`} role="img" aria-label="Histogram" />;
}
