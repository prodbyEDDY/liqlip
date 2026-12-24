//! Log-mel features for the models that run through `ort`: the NeMo preprocessor (Parakeet,
//! FastConformer) and the GigaAM one, as in onnx-asr (`preprocessors/{nemo,gigaam,fbanks}.py`).
//!
//! sherpa-onnx feeds every GigaAM version 25 ms windows; v3 and v4 were trained on 20 ms
//! windows without centring, so they are computed here instead.

use std::f64::consts::PI;

const RATE: usize = 16_000;
pub const HOP: usize = 160;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Pre-emphasis, 25 ms window, Slaney mels, optional per-feature normalisation.
    Nemo { mels: usize, normalize: bool },
    /// 25 ms window, centred.
    GigaamV2,
    /// 20 ms window, not centred.
    GigaamV3,
}

pub struct Features {
    kind: Kind,
    n_fft: usize,
    mels: usize,
    window: Vec<f32>,
    /// Per mel: the first FFT bin and the weights from there on.
    filters: Vec<(usize, Vec<f32>)>,
    twiddles: Vec<(f32, f32)>,
}

pub struct Matrix {
    /// `[mels][frames]`, row-major.
    pub data: Vec<f32>,
    pub frames: usize,
}

impl Features {
    pub fn new(kind: Kind) -> Features {
        let (n_fft, mels) = match kind {
            Kind::Nemo { mels, .. } => (512, mels),
            Kind::GigaamV2 => (400, 64),
            Kind::GigaamV3 => (320, 64),
        };
        let nemo = matches!(kind, Kind::Nemo { .. });
        let window = if nemo {
            // Symmetric Hann of 400 samples in the middle of the 512-point frame.
            let mut w = vec![0f32; n_fft];
            for i in 0..400 {
                w[56 + i] = (0.5 - 0.5 * (2.0 * PI * i as f64 / 399.0).cos()) as f32;
            }
            w
        } else {
            (0..n_fft).map(|i| (0.5 - 0.5 * (2.0 * PI * i as f64 / n_fft as f64).cos()) as f32).collect()
        };
        let twiddles = (0..n_fft)
            .map(|i| {
                let a = -2.0 * PI * i as f64 / n_fft as f64;
                (a.cos() as f32, a.sin() as f32)
            })
            .collect();
        Features { kind, n_fft, mels, window, filters: filterbank(n_fft, mels, nemo), twiddles }
    }

    pub fn mels(&self) -> usize {
        self.mels
    }

    /// The value of a frame of digital silence, for padding.
    pub fn silence(&self) -> f32 {
        match self.kind {
            Kind::Nemo { normalize: true, .. } => 0.0,
            Kind::Nemo { .. } => 2f32.powi(-24).ln(),
            _ => 1e-9f32.ln(),
        }
    }

    pub fn compute(&self, wave: &[f32]) -> Matrix {
        let (n_fft, n) = (self.n_fft, wave.len());
        let centred = self.kind != Kind::GigaamV3;
        let frames = match self.kind {
            Kind::Nemo { .. } => n / HOP,
            Kind::GigaamV2 => n / HOP + 1,
            Kind::GigaamV3 if n < n_fft => 0,
            Kind::GigaamV3 => (n - n_fft) / HOP + 1,
        };
        let nemo = matches!(self.kind, Kind::Nemo { .. });
        let at = |i: isize| -> f32 {
            // GigaAM v2 mirrors the edges, NeMo pads with zeros.
            let i = if i < 0 && !nemo { -i } else { i };
            let i = if i >= n as isize && !nemo { 2 * (n as isize - 1) - i } else { i };
            if i < 0 || i >= n as isize {
                0.0
            } else if nemo && i > 0 {
                wave[i as usize] - 0.97 * wave[i as usize - 1]
            } else {
                wave[i as usize]
            }
        };
        let mut data = vec![0f32; self.mels * frames];
        let mut input = vec![(0f32, 0f32); n_fft];
        let mut spectrum = input.clone();
        let mut power = vec![0f32; n_fft / 2 + 1];
        for t in 0..frames {
            let start = (t * HOP) as isize - if centred { n_fft as isize / 2 } else { 0 };
            for (i, x) in input.iter_mut().enumerate() {
                *x = (at(start + i as isize) * self.window[i], 0.0);
            }
            fft(&input, 1, &mut spectrum, &self.twiddles, 1);
            for (p, (re, im)) in power.iter_mut().zip(&spectrum) {
                *p = re * re + im * im;
            }
            for (m, (first, weights)) in self.filters.iter().enumerate() {
                let e: f32 = power[*first..].iter().zip(weights).map(|(p, w)| p * w).sum();
                data[m * frames + t] = if nemo { (e + 2f32.powi(-24)).ln() } else { e.clamp(1e-9, 1e9).ln() };
            }
        }
        if let Kind::Nemo { normalize: true, .. } = self.kind {
            for row in data.chunks_exact_mut(frames.max(1)) {
                let mean = row.iter().sum::<f32>() / frames as f32;
                let var = row.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / (frames as f32 - 1.0).max(1.0);
                let k = 1.0 / (var.sqrt() + 1e-5);
                row.iter_mut().for_each(|x| *x = (*x - mean) * k);
            }
        }
        Matrix { data, frames }
    }
}

/// Mixed-radix FFT (the sizes used are 2^a·5^b): `out` = DFT of every `stride`-th input.
fn fft(x: &[(f32, f32)], stride: usize, out: &mut [(f32, f32)], tw: &[(f32, f32)], step: usize) {
    let n = out.len();
    if n == 1 {
        out[0] = x[0];
        return;
    }
    let p = [2, 5].into_iter().find(|p| n % p == 0).unwrap_or(n);
    let m = n / p;
    for r in 0..p {
        fft(&x[r * stride..], stride * p, &mut out[r * m..(r + 1) * m], tw, step * p);
    }
    let mul = |a: (f32, f32), b: (f32, f32)| (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0);
    let mut t = [(0f32, 0f32); 5];
    for k in 0..m {
        for r in 0..p {
            t[r] = mul(out[r * m + k], tw[r * k * step]);
        }
        for q in 0..p {
            let mut s = t[0];
            for (r, v) in t.iter().enumerate().take(p).skip(1) {
                let v = mul(*v, tw[(r * q * m * step) % tw.len()]);
                s = (s.0 + v.0, s.1 + v.1);
            }
            out[q * m + k] = s;
        }
    }
}

/// Triangular mel filters over 0–8 kHz: Slaney scale and norm for NeMo, HTK for GigaAM.
fn filterbank(n_fft: usize, mels: usize, slaney: bool) -> Vec<(usize, Vec<f32>)> {
    let top = RATE as f64 / 2.0;
    let to_mel = |f: f64| match slaney {
        true if f < 1000.0 => 3.0 * f / 200.0,
        true => 15.0 + 27.0 * (f / 1000.0).ln() / 6.4f64.ln(),
        false => 2595.0 * (1.0 + f / 700.0).log10(),
    };
    let to_hz = |m: f64| match slaney {
        true if m < 15.0 => 200.0 * m / 3.0,
        true => 1000.0 * 6.4f64.powf((m - 15.0) / 27.0),
        false => 700.0 * (10f64.powf(m / 2595.0) - 1.0),
    };
    let points: Vec<f64> = (0..mels + 2).map(|i| to_hz(to_mel(top) * i as f64 / (mels + 1) as f64)).collect();
    let bins = n_fft / 2 + 1;
    points
        .windows(3)
        .map(|p| {
            let norm = if slaney { 2.0 / (p[2] - p[0]) } else { 1.0 };
            let w: Vec<f32> = (0..bins)
                .map(|b| {
                    let f = top * b as f64 / (bins - 1) as f64;
                    (((f - p[0]) / (p[1] - p[0])).min((p[2] - f) / (p[2] - p[1])).max(0.0) * norm) as f32
                })
                .collect();
            let first = w.iter().position(|x| *x > 0.0).unwrap_or(0);
            let last = w.iter().rposition(|x| *x > 0.0).unwrap_or(0);
            (first, w[first..=last].to_vec())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fft_matches_the_definition() {
        for n in [320usize, 400, 512] {
            let f = |i: usize| ((i * 7 + 3) % 11) as f32 / 11.0 - 0.4;
            let tw: Vec<_> = (0..n)
                .map(|i| {
                    let a = -2.0 * PI * i as f64 / n as f64;
                    (a.cos() as f32, a.sin() as f32)
                })
                .collect();
            let x: Vec<_> = (0..n).map(|i| (f(i), 0.0)).collect();
            let mut out = x.clone();
            fft(&x, 1, &mut out, &tw, 1);
            for k in [0, 1, 17, n / 2] {
                let (mut re, mut im) = (0f64, 0f64);
                for i in 0..n {
                    let a = -2.0 * PI * (i * k) as f64 / n as f64;
                    re += f(i) as f64 * a.cos();
                    im += f(i) as f64 * a.sin();
                }
                assert!((out[k].0 as f64 - re).abs() < 1e-2 && (out[k].1 as f64 - im).abs() < 1e-2, "n={n} k={k}");
            }
        }
    }

    #[test]
    fn frame_counts_and_normalisation() {
        let wave: Vec<f32> = (0..16_000).map(|i| (i as f32 * 0.2).sin() * 0.3).collect();
        let nemo = Features::new(Kind::Nemo { mels: 80, normalize: true }).compute(&wave);
        assert_eq!((nemo.frames, nemo.data.len()), (100, 8000));
        let mean = nemo.data[..100].iter().sum::<f32>() / 100.0;
        assert!(mean.abs() < 1e-3);
        assert_eq!(Features::new(Kind::GigaamV2).compute(&wave).frames, 101);
        assert_eq!(Features::new(Kind::GigaamV3).compute(&wave).frames, 99);
        assert_eq!(Features::new(Kind::GigaamV3).compute(&wave[..100]).frames, 0);
    }
}
