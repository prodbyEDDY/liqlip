//! Size and quality of the film, and the way of a picture into it without a video card.

/// Fit into this without a hardware encoder: more than the processor can do 60 times a second.
const SOFT: (u32, u32) = (1920, 1200);
/// H.264 on video cards ends at 4096 px a side.
const HARD: (u32, u32) = (4096, 2304);
/// Encoders refuse smaller pictures: the rest is black.
const LEAST: (u32, u32) = (160, 96);

/// Where the picture stands in the film.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fit {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

/// Size of the film for a picture of `w` × `h`; both even (NV12 has one colour for four points).
pub fn film(w: u32, h: u32, hardware: bool) -> (u32, u32) {
    let (long, short) = if hardware { HARD } else { SOFT };
    let limit = if w >= h { (long, short) } else { (short, long) };
    let k = (f64::from(limit.0) / f64::from(w)).min(f64::from(limit.1) / f64::from(h)).min(1.0);
    let even = |v: u32, least: u32| ((f64::from(v) * k).round() as u32 & !1).max(least);
    (even(w, LEAST.0), even(h, LEAST.1))
}

/// The largest place with the proportions of the picture, in the middle; never enlarged.
pub fn fit(w: u32, h: u32, film: (u32, u32)) -> Fit {
    // A point more or less than the film is not a reason to resample everything.
    if w & !1 == film.0 && h & !1 == film.1 {
        return Fit { x: 0, y: 0, w: film.0, h: film.1 };
    }
    let k = (f64::from(film.0) / f64::from(w.max(1))).min(f64::from(film.1) / f64::from(h.max(1))).min(1.0);
    let size = |v: u32, max: u32| ((f64::from(v) * k).round() as u32 & !1).clamp(2, max);
    let (w, h) = (size(w, film.0), size(h, film.1));
    Fit { x: ((film.0 - w) / 2) & !1, y: ((film.1 - h) / 2) & !1, w, h }
}

/// Bits a second: 0.13 for a point of every picture. Text stays sharp, a minute of a still
/// 1080p screen is still a few megabytes (the rate is a ceiling on average, not a promise).
pub fn bitrate(w: u32, h: u32) -> u32 {
    (f64::from(w) * f64::from(h) * 60.0 * 0.13).clamp(4e6, 60e6) as u32
}

/// BGRA → NV12 (BT.709, 16–235) with the picture put into `place`; `out` is the whole film.
pub fn to_nv12(src: &[u8], stride: usize, w: u32, h: u32, place: Fit, film: (u32, u32), out: &mut Vec<u8>) {
    let (fw, fh) = (film.0 as usize, film.1 as usize);
    out.clear();
    out.resize(fw * fh, 16);
    out.resize(fw * fh * 3 / 2, 128);
    let (luma, chroma) = out.split_at_mut(fw * fh);
    let (pw, ph) = (place.w as usize, place.h as usize);
    let same = place.w <= w && place.h <= h && place.w + 1 >= w && place.h + 1 >= h;
    let xs: Vec<(usize, usize, u32)> = if same { Vec::new() } else { (0..pw).map(|x| between(x, pw, w as usize)).collect() };
    let mut rows = [vec![0u8; pw * 4], vec![0u8; pw * 4]];
    for pair in 0..ph / 2 {
        for (k, row) in rows.iter_mut().enumerate() {
            let y = pair * 2 + k;
            if same {
                row.copy_from_slice(&src[y * stride..][..pw * 4]);
            } else {
                let (a, b, f) = between(y, ph, h as usize);
                scale_row(&src[a * stride..], &src[b * stride..], f, &xs, row);
            }
            let line = &mut luma[(place.y as usize + y) * fw + place.x as usize..][..pw];
            for (o, p) in line.iter_mut().zip(row.chunks_exact(4)) {
                let (b, g, r) = (i32::from(p[0]), i32::from(p[1]), i32::from(p[2]));
                *o = ((11966 * r + 40254 * g + 4064 * b + (16 << 16) + 32768) >> 16) as u8;
            }
        }
        let line = &mut chroma[(place.y as usize / 2 + pair) * fw + place.x as usize..][..pw];
        for (i, o) in line.chunks_exact_mut(2).enumerate() {
            let sum = |c: usize| -> i32 { rows.iter().map(|r| i32::from(r[i * 8 + c]) + i32::from(r[i * 8 + 4 + c])).sum() };
            let (b, g, r) = (sum(0), sum(1), sum(2));
            o[0] = ((-6596 * r - 22189 * g + 28784 * b + (512 << 16) + 131072) >> 18) as u8;
            o[1] = ((28784 * r - 26145 * g - 2639 * b + (512 << 16) + 131072) >> 18) as u8;
        }
    }
}

/// Point `i` of `n` in a line of `len`: the two neighbours and the share of the second (0–256).
fn between(i: usize, n: usize, len: usize) -> (usize, usize, u32) {
    let x = ((i as f64 + 0.5) * len as f64 / n as f64 - 0.5).max(0.0);
    let a = (x as usize).min(len - 1);
    (a, (a + 1).min(len - 1), ((x - a as f64) * 256.0) as u32)
}

fn scale_row(a: &[u8], b: &[u8], f: u32, xs: &[(usize, usize, u32)], out: &mut [u8]) {
    for (o, &(l, r, k)) in out.chunks_exact_mut(4).zip(xs) {
        for c in 0..3 {
            let mix = |row: &[u8]| u32::from(row[l * 4 + c]) * (256 - k) + u32::from(row[r * 4 + c]) * k;
            o[c] = ((mix(a) * (256 - f) + mix(b) * f) >> 16) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_film_has_the_size_of_the_picture_when_it_can() {
        assert_eq!(film(1920, 1080, true), (1920, 1080));
        assert_eq!(film(1921, 1081, true), (1920, 1080));
        assert_eq!(film(3840, 2160, true), (3840, 2160));
        assert_eq!(film(5120, 1440, true), (4096, 1152));
        assert_eq!(film(3840, 2160, false), (1920, 1080));
        assert_eq!(film(1080, 1920, false), (1080, 1920));
        assert_eq!(film(40, 30, true), (160, 96));
        assert_eq!(fit(1921, 1081, (1920, 1080)), Fit { x: 0, y: 0, w: 1920, h: 1080 });
        assert_eq!(fit(40, 30, (160, 96)), Fit { x: 60, y: 32, w: 40, h: 30 });
        // The window was made larger, then narrow.
        assert_eq!(fit(1600, 1200, (800, 600)), Fit { x: 0, y: 0, w: 800, h: 600 });
        assert_eq!(fit(400, 600, (800, 600)), Fit { x: 200, y: 0, w: 400, h: 600 });
    }

    #[test]
    fn quality_follows_the_size() {
        assert_eq!(bitrate(160, 96), 4_000_000);
        assert!((16_000_000..17_000_000).contains(&bitrate(1920, 1080)));
        assert_eq!(bitrate(3840, 2160), 60_000_000);
    }

    fn plain(w: usize, h: usize, bgr: [u8; 3]) -> Vec<u8> {
        [bgr[0], bgr[1], bgr[2], 255].repeat(w * h)
    }

    #[test]
    fn colours_are_those_of_bt709() {
        // Values of the standard: white, black, red, blue.
        for (bgr, yuv) in [([255, 255, 255], [235, 128, 128]), ([0, 0, 0], [16, 128, 128]), ([0, 0, 255], [63, 102, 240]), ([255, 0, 0], [32, 240, 118])] {
            let (mut out, film) = (Vec::new(), (160, 96));
            to_nv12(&plain(160, 96, bgr), 640, 160, 96, fit(160, 96, film), film, &mut out);
            assert_eq!(out.len(), 160 * 96 * 3 / 2);
            let got = [out[0], out[160 * 96], out[160 * 96 + 1]];
            assert!(got.iter().zip(yuv).all(|(a, b): (&u8, u8)| a.abs_diff(b) <= 1), "{bgr:?}: {got:?}");
        }
    }

    #[test]
    fn a_picture_is_scaled_and_framed_in_black() {
        let (mut out, film) = (Vec::new(), (200, 100));
        // Padding at the end of every row, as in a mapped texture.
        let src: Vec<u8> = (0..400).flat_map(|_| [plain(400, 1, [255; 3]), vec![7; 64]].concat()).collect();
        let place = fit(400, 400, film);
        assert_eq!(place, Fit { x: 50, y: 0, w: 100, h: 100 });
        to_nv12(&src, 1664, 400, 400, place, film, &mut out);
        assert_eq!((out[50 * 200 + 49], out[50 * 200 + 50], out[50 * 200 + 149], out[50 * 200 + 150]), (16, 235, 235, 16));
    }
}
