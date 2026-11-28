// Image checks done in the browser on live view frames: histogram, focus
// peaking and clipping overlays. Work is done on a small copy.

export interface Hist {
  r: Uint32Array;
  g: Uint32Array;
  b: Uint32Array;
  l: Uint32Array;
}

const work = document.createElement("canvas");
const wctx = work.getContext("2d", { willReadFrequently: true })!;

export function sample(src: CanvasImageSource, w: number, h: number, maxW = 640): ImageData {
  const sw = Math.min(maxW, w);
  const sh = Math.max(1, Math.round((h * sw) / w));
  if (work.width !== sw || work.height !== sh) {
    work.width = sw;
    work.height = sh;
  }
  wctx.drawImage(src, 0, 0, sw, sh);
  return wctx.getImageData(0, 0, sw, sh);
}

export function histogram(img: ImageData): Hist {
  const r = new Uint32Array(64);
  const g = new Uint32Array(64);
  const b = new Uint32Array(64);
  const l = new Uint32Array(64);
  const d = img.data;
  for (let i = 0; i < d.length; i += 4) {
    r[d[i] >> 2]++;
    g[d[i + 1] >> 2]++;
    b[d[i + 2] >> 2]++;
    l[((d[i] * 54 + d[i + 1] * 183 + d[i + 2] * 19) >> 8) >> 2]++;
  }
  return { r, g, b, l };
}

/** Paint edges in focus (strong local contrast) and/or clipped pixels. */
export function overlay(img: ImageData, out: ImageData, opts: { peaking: boolean; clipping: boolean }) {
  const { width: w, height: h, data: d } = img;
  const o = out.data;
  o.fill(0);
  const lum = new Float32Array(w * h);
  for (let i = 0, p = 0; p < w * h; i += 4, p++) lum[p] = d[i] * 0.2126 + d[i + 1] * 0.7152 + d[i + 2] * 0.0722;
  // Peaking threshold adapts to the frame: the top few percent of edges.
  let threshold = 0;
  if (opts.peaking) {
    const mags = new Float32Array(Math.floor((w - 2) * (h - 2) / 4) + 1);
    let n = 0;
    for (let y = 1; y < h - 1; y += 2)
      for (let x = 1; x < w - 1; x += 2) {
        const p = y * w + x;
        mags[n++] = Math.abs(4 * lum[p] - lum[p - 1] - lum[p + 1] - lum[p - w] - lum[p + w]);
      }
    const sorted = mags.subarray(0, n).sort();
    threshold = Math.max(18, sorted[Math.floor(n * 0.965)] || 0);
  }
  for (let y = 1; y < h - 1; y++)
    for (let x = 1; x < w - 1; x++) {
      const p = y * w + x;
      const i = p * 4;
      if (opts.clipping) {
        if (d[i] >= 252 || d[i + 1] >= 252 || d[i + 2] >= 252) {
          // Blown: moderate red.
          o[i] = 193; o[i + 1] = 90; o[i + 2] = 99; o[i + 3] = 230;
          continue;
        }
        if (lum[p] <= 4) {
          // Blocked: purplish blue.
          o[i] = 80; o[i + 1] = 91; o[i + 2] = 166; o[i + 3] = 230;
          continue;
        }
      }
      if (opts.peaking) {
        const m = Math.abs(4 * lum[p] - lum[p - 1] - lum[p + 1] - lum[p - w] - lum[p + w]);
        if (m > threshold) {
          // Yellow green, the AF colour.
          o[i] = 190; o[i + 1] = 232; o[i + 2] = 80; o[i + 3] = 255;
        }
      }
    }
}
