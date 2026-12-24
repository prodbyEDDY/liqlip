// "Hide" effects (SPEC §9.3 tool B) as pure functions over RGBA arrays (ARCHITECTURE §18.6).
// They read the SOURCE pixels of the area grown by a margin (2 × blur radius, one pixelate
// cell), so the result at the edges is computed from the real neighbours and every output
// pixel is opaque — nothing of the original shows through a translucent fringe (Liquid Tools
// defect П-3: CSS `filter: blur()` on a cropped tile). Strength: pixel cell
// max(6, 4·TABLE[size]·unit), blur radius (3·TABLE[size] + 4)·unit (LT had 2/4/7 px and S = M).
// A plain blur is a linear filter — sharpening can bring letters back. So the area is first
// averaged into cells (detail is thrown away for good) and only then blurred.
// The renderer and the export call the same functions, so the export matches the preview
// pixel for pixel. Node-tested (tests/editorEffects.test.mjs).
import { TABLE, type Rect, type Size } from "./doc";

/** An RGBA buffer (`ImageData` satisfies it). */
export interface Pixels {
  width: number;
  height: number;
  data: Uint8ClampedArray | Uint8Array;
}

export type EffectMode = "pixelate" | "blur";

export function pixelCell(size: Size, unit: number): number {
  return Math.max(6, Math.round(4 * TABLE[size - 1] * unit));
}

export function blurRadius(size: Size, unit: number): number {
  return Math.max(1, Math.round((3 * TABLE[size - 1] + 4) * unit));
}

/** Cell the area is averaged into before a blur of `radius` (small enough to stay invisible). */
export function blurCell(radius: number): number {
  return Math.max(2, Math.round(radius * 0.6));
}

/** Margin of source pixels the effect needs around its rectangle. */
export function effectMargin(mode: EffectMode, size: Size, unit: number): number {
  return mode === "blur" ? 2 * blurRadius(size, unit) : pixelCell(size, unit);
}

/** Integer rectangle covering `r` (source px). */
export function pixelRect(r: Rect): Rect {
  const x = Math.floor(r.x),
    y = Math.floor(r.y);
  return { x, y, w: Math.max(1, Math.ceil(r.x + r.w) - x), h: Math.max(1, Math.ceil(r.y + r.h) - y) };
}

/**
 * Pixelate: `src` holds the area plus margin; `r` is the target rectangle inside `src`
 * (integer px). Cells are anchored at `r`'s corner; a cell that sticks out of `r` averages its
 * whole square from `src` (margin included), so edge cells are as coarse as inner ones.
 * Returns `r.w × r.h` RGBA, alpha 255.
 */
export function pixelate(src: Pixels, r: Rect, cell: number): Uint8ClampedArray {
  const out = new Uint8ClampedArray(r.w * r.h * 4);
  const W = src.width,
    H = src.height,
    d = src.data;
  for (let cy = 0; cy < r.h; cy += cell) {
    for (let cx = 0; cx < r.w; cx += cell) {
      const sx0 = Math.max(0, r.x + cx),
        sy0 = Math.max(0, r.y + cy);
      const sx1 = Math.min(W, r.x + cx + cell),
        sy1 = Math.min(H, r.y + cy + cell);
      let R = 0,
        G = 0,
        B = 0,
        n = 0;
      for (let y = sy0; y < sy1; y++) {
        let i = (y * W + sx0) * 4;
        for (let x = sx0; x < sx1; x++, i += 4) {
          R += d[i];
          G += d[i + 1];
          B += d[i + 2];
          n++;
        }
      }
      if (!n) n = 1;
      const rr = R / n,
        gg = G / n,
        bb = B / n;
      const ex = Math.min(r.w, cx + cell),
        ey = Math.min(r.h, cy + cell);
      for (let y = cy; y < ey; y++) {
        let o = (y * r.w + cx) * 4;
        for (let x = cx; x < ex; x++, o += 4) {
          out[o] = rr;
          out[o + 1] = gg;
          out[o + 2] = bb;
          out[o + 3] = 255;
        }
      }
    }
  }
  return out;
}

/** Horizontal box-blur pass (running sum, O(W·H)), packed RGB (3 floats/px). */
function boxPassH(src: Float32Array, dst: Float32Array, W: number, H: number, rad: number): void {
  const invWin = 1 / (rad * 2 + 1);
  const last = W - 1;
  const lastOff = last * 3;
  const fastInterior = W > rad * 2 + 1;
  const rowStride = W * 3;
  const c0 = rad + 1;

  for (let y = 0; y < H; y++) {
    const base = y * rowStride;
    let sr = src[base] * c0;
    let sg = src[base + 1] * c0;
    let sb = src[base + 2] * c0;
    if (fastInterior) {
      for (let k = 1, p = base + 3; k <= rad; k++, p += 3) {
        sr += src[p];
        sg += src[p + 1];
        sb += src[p + 2];
      }
      const p0 = base;
      const pLast = base + lastOff;
      let dstIdx = base;
      let addIdx = base + (rad + 1) * 3;
      for (let x = 0; x < rad; x++, dstIdx += 3, addIdx += 3) {
        dst[dstIdx] = sr * invWin;
        dst[dstIdx + 1] = sg * invWin;
        dst[dstIdx + 2] = sb * invWin;
        sr += src[addIdx] - src[p0];
        sg += src[addIdx + 1] - src[p0 + 1];
        sb += src[addIdx + 2] - src[p0 + 2];
      }
      let remIdx = base;
      const midEnd = last - rad;
      for (let x = rad; x < midEnd; x++, dstIdx += 3, addIdx += 3, remIdx += 3) {
        dst[dstIdx] = sr * invWin;
        dst[dstIdx + 1] = sg * invWin;
        dst[dstIdx + 2] = sb * invWin;
        sr += src[addIdx] - src[remIdx];
        sg += src[addIdx + 1] - src[remIdx + 1];
        sb += src[addIdx + 2] - src[remIdx + 2];
      }
      for (let x = midEnd; x < W; x++, dstIdx += 3, remIdx += 3) {
        dst[dstIdx] = sr * invWin;
        dst[dstIdx + 1] = sg * invWin;
        dst[dstIdx + 2] = sb * invWin;
        sr += src[pLast] - src[remIdx];
        sg += src[pLast + 1] - src[remIdx + 1];
        sb += src[pLast + 2] - src[remIdx + 2];
      }
    } else {
      for (let k = 1; k <= rad; k++) {
        const p = base + (k < last ? k : last) * 3;
        sr += src[p];
        sg += src[p + 1];
        sb += src[p + 2];
      }
      for (let x = 0, dstIdx = base; x < W; x++, dstIdx += 3) {
        dst[dstIdx] = sr * invWin;
        dst[dstIdx + 1] = sg * invWin;
        dst[dstIdx + 2] = sb * invWin;
        const ax = x + rad + 1;
        const rx = x - rad;
        const addIdx = base + (ax < last ? ax : last) * 3;
        const remIdx = base + (rx > 0 ? rx : 0) * 3;
        sr += src[addIdx] - src[remIdx];
        sg += src[addIdx + 1] - src[remIdx + 1];
        sb += src[addIdx + 2] - src[remIdx + 2];
      }
    }
  }
}

/** Vertical box-blur pass swept ROW-MAJOR across a reusable `W * 3` running-sum buffer so every
 *  source read and destination write is strictly sequential (eliminates L1/L2 cache thrashing on 4K). */
function boxPassV(src: Float32Array, dst: Float32Array, sums: Float32Array, W: number, H: number, rad: number): void {
  const invWin = 1 / (rad * 2 + 1);
  const rowLen = W * 3;
  const last = H - 1;
  const c0 = rad + 1;

  // Seed running sums for row 0: (rad + 1) copies of row 0 + rows 1..=rad (clamped).
  for (let i = 0; i < rowLen; i++) sums[i] = src[i] * c0;
  for (let k = 1; k <= rad; k++) {
    const rOff = (k < last ? k : last) * rowLen;
    for (let i = 0; i < rowLen; i++) sums[i] += src[rOff + i];
  }

  for (let y = 0; y < H; y++) {
    const dstOff = y * rowLen;
    const ay = y + rad + 1;
    const ry = y - rad;
    const addOff = (ay < last ? ay : last) * rowLen;
    const remOff = (ry > 0 ? ry : 0) * rowLen;
    for (let i = 0; i < rowLen; i++) {
      const s = sums[i];
      dst[dstOff + i] = s * invWin;
      sums[i] = s + src[addOff + i] - src[remOff + i];
    }
  }
}

/** Run 3× H+V box passes over packed-RGB buffer `a` (mutated) and cut out `r` as opaque RGBA. */
function blurRgbBuffer(a: Float32Array, W: number, H: number, r: Rect, radius: number): Uint8ClampedArray {
  let b: Float32Array = new Float32Array(a.length);
  const sums = new Float32Array(W * 3);
  const rad = Math.max(1, Math.round(radius / 2));
  for (let pass = 0; pass < 3; pass++) {
    boxPassH(a, b, W, H, rad);
    [a, b] = [b, a];
    boxPassV(a, b, sums, W, H, rad);
    [a, b] = [b, a];
  }
  const out = new Uint8ClampedArray(r.w * r.h * 4);
  for (let y = 0; y < r.h; y++) {
    const sy = Math.min(H - 1, Math.max(0, r.y + y));
    const rowBase = sy * W;
    let o = y * r.w * 4;
    for (let x = 0; x < r.w; x++, o += 4) {
      const sx = Math.min(W - 1, Math.max(0, r.x + x));
      const i = (rowBase + sx) * 3;
      out[o] = a[i];
      out[o + 1] = a[i + 1];
      out[o + 2] = a[i + 2];
      out[o + 3] = 255;
    }
  }
  return out;
}

/**
 * Blur: three box passes each way (≈ Gaussian) over the WHOLE `src` (area + margin), then the
 * target rectangle `r` is cut out. Returns `r.w × r.h` RGBA, alpha 255.
 */
export function blur(src: Pixels, r: Rect, radius: number): Uint8ClampedArray {
  const W = src.width,
    H = src.height,
    d = src.data;
  const n = W * H;
  const a = new Float32Array(n * 3);
  for (let i = 0, j = 0; i < n * 4; i += 4, j += 3) {
    a[j] = d[i];
    a[j + 1] = d[i + 1];
    a[j + 2] = d[i + 2];
  }
  return blurRgbBuffer(a, W, H, r, radius);
}

/** Average `src` into coarse `cell × cell` blocks directly into a packed-RGB Float32Array
 *  (skips allocating a temporary RGBA `Uint8ClampedArray` before `blur`). */
function pixelateToRgbFloat(src: Pixels, cell: number): Float32Array {
  const W = src.width,
    H = src.height,
    d = src.data;
  const out = new Float32Array(W * H * 3);
  for (let cy = 0; cy < H; cy += cell) {
    const ey = cy + cell < H ? cy + cell : H;
    for (let cx = 0; cx < W; cx += cell) {
      const ex = cx + cell < W ? cx + cell : W;
      let R = 0,
        G = 0,
        B = 0;
      const n = (ey - cy) * (ex - cx) || 1;
      for (let y = cy; y < ey; y++) {
        let i = (y * W + cx) * 4;
        for (let x = cx; x < ex; x++, i += 4) {
          R += d[i];
          G += d[i + 1];
          B += d[i + 2];
        }
      }
      const inv = 1 / n;
      const rr = Math.round(R * inv),
        gg = Math.round(G * inv),
        bb = Math.round(B * inv);
      for (let y = cy; y < ey; y++) {
        let o = (y * W + cx) * 3;
        for (let x = cx; x < ex; x++, o += 3) {
          out[o] = rr;
          out[o + 1] = gg;
          out[o + 2] = bb;
        }
      }
    }
  }
  return out;
}

/** Run an effect: `src` = the area grown by `effectMargin` (clamped to the picture), `r` = the
 *  target inside it. */
export function applyEffect(mode: EffectMode, src: Pixels, r: Rect, size: Size, unit: number): Uint8ClampedArray {
  if (mode === "blur") {
    const radius = blurRadius(size, unit);
    const coarse = pixelateToRgbFloat(src, blurCell(radius));
    return blurRgbBuffer(coarse, src.width, src.height, r, radius);
  }
  return pixelate(src, r, pixelCell(size, unit));
}
