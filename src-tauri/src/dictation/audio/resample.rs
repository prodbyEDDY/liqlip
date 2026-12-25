//! Any sample rate → 16 kHz mono, band-limited: a Kaiser-windowed sinc evaluated at the exact
//! output instants (kept as an integer fraction, so an hour of recording does not drift). The
//! cut-off is just under the lower of the two Nyquist frequencies: nothing above 8 kHz folds back
//! into speech when a 48 or 192 kHz microphone is reduced. (Theory: J. O. Smith, "Digital Audio
//! Resampling", https://ccrma.stanford.edu/~jos/resample/.)

/// What every recogniser takes.
pub const OUT_RATE: u32 = 16_000;
/// Zero crossings of the sinc on each side: the transition band is about 1.2 kHz wide.
const ZEROS: usize = 32;
/// Table points per zero crossing (linear interpolation between them, error below −90 dB).
const STEPS: usize = 512;
/// Middle of the transition band relative to Nyquist.
const CUTOFF: f64 = 0.92;
/// Kaiser β for about 80 dB of stop-band attenuation.
const BETA: f64 = 8.0;

pub struct Resampler {
    rate: u64,
    /// Right half of the kernel, in units of `1 / (STEPS · scale)` input samples.
    table: Vec<f32>,
    /// `min(1, 16000 / rate)`.
    scale: f64,
    /// Input samples on each side of an output instant.
    half: usize,
    buf: Vec<f32>,
    /// Output instant inside `buf`: whole input samples + `frac / 16000`.
    base: usize,
    frac: u64,
    /// The kernel at every position an output instant takes between two input samples, made when
    /// first met: 160 of them for 44.1 kHz, one for 48. Empty for odd rates with too many.
    phases: Vec<Vec<f32>>,
    /// `frac` of neighbouring phases differs by this much.
    phase_step: u64,
}

/// More phases than this are computed on the fly: the cache would be larger than it is worth.
const MAX_PHASES: u64 = 1024;

fn gcd(a: u64, b: u64) -> u64 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// Modified Bessel function of the first kind, order 0 (power series).
fn bessel0(x: f64) -> f64 {
    let (mut sum, mut term, mut k) = (1.0, 1.0, 1.0);
    while term > sum * 1e-12 {
        term *= (x / (2.0 * k)).powi(2);
        sum += term;
        k += 1.0;
    }
    sum
}

impl Resampler {
    pub fn new(rate: u32) -> Resampler {
        let rate = u64::from(rate.max(1));
        let scale = (f64::from(OUT_RATE) / rate as f64).min(1.0);
        let half = (ZEROS as f64 / scale).ceil() as usize;
        let table = (0..=ZEROS * STEPS + 1)
            .map(|i| {
                let x = i as f64 / STEPS as f64;
                let t = x / ZEROS as f64;
                if t >= 1.0 {
                    return 0.0;
                }
                let px = std::f64::consts::PI * CUTOFF * x;
                let sinc = if i == 0 { 1.0 } else { px.sin() / px };
                (scale * CUTOFF * sinc * bessel0(BETA * (1.0 - t * t).sqrt()) / bessel0(BETA)) as f32
            })
            .collect();
        // `half` zeros before the first sample: output 0 lies exactly on input 0.
        let phase_step = gcd(u64::from(OUT_RATE), rate);
        let count = u64::from(OUT_RATE) / phase_step;
        let phases = if count <= MAX_PHASES { vec![Vec::new(); count as usize] } else { Vec::new() };
        Resampler { rate, table, scale, half, buf: vec![0.0; half], base: half, frac: 0, phases, phase_step }
    }

    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        if self.rate == u64::from(OUT_RATE) {
            out.extend_from_slice(input);
            return;
        }
        self.buf.extend_from_slice(input);
        while self.base + self.half < self.buf.len() {
            out.push(self.at_instant());
            self.frac += self.rate;
            self.base += (self.frac / u64::from(OUT_RATE)) as usize;
            self.frac %= u64::from(OUT_RATE);
        }
        let used = self.base - self.half;
        let used = used.min(self.buf.len());
        if used >= 4096 {
            self.buf.drain(..used);
            self.base -= used;
        }
    }

    /// The last `half` samples still wait for their right-hand side: give it as silence. The whole
    /// output is then `ceil(n · 16000 / rate)` samples long.
    pub fn flush(&mut self, out: &mut Vec<f32>) {
        let tail = vec![0.0; self.half];
        if self.rate != u64::from(OUT_RATE) {
            self.process(&tail, out);
        }
    }

    fn at_instant(&mut self) -> f32 {
        let first = self.base + 1 - self.half;
        let phase = (self.frac / self.phase_step) as usize;
        if self.phases.is_empty() {
            return dot(&self.buf[first..=self.base + self.half], &self.kernel());
        }
        if self.phases[phase].is_empty() {
            self.phases[phase] = self.kernel();
        }
        dot(&self.buf[first..=self.base + self.half], &self.phases[phase])
    }

    /// The weights of the `2 · half` samples around the current instant.
    fn kernel(&self) -> Vec<f32> {
        let frac = self.frac as f64 / f64::from(OUT_RATE);
        let to_table = self.scale * STEPS as f64;
        (0..2 * self.half)
            .map(|i| {
                let distance = (i as f64 + 1.0 - self.half as f64 - frac).abs() * to_table;
                let k = distance as usize;
                if k + 1 >= self.table.len() {
                    return 0.0;
                }
                let mix = (distance - k as f64) as f32;
                self.table[k] + (self.table[k + 1] - self.table[k]) * mix
            })
            .collect()
    }
}

/// Eight sums side by side: the compiler turns them into vector instructions.
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let (x, y) = (a.chunks_exact(8), b.chunks_exact(8));
    let rest: f32 = x.remainder().iter().zip(y.remainder()).map(|(a, b)| a * b).sum();
    let mut sums = [0f32; 8];
    for (x, y) in x.zip(y) {
        for i in 0..8 {
            sums[i] += x[i] * y[i];
        }
    }
    sums.iter().sum::<f32>() + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATES: [u32; 11] = [8_000, 11_025, 16_000, 22_050, 24_000, 32_000, 44_100, 48_000, 88_200, 96_000, 192_000];

    fn sine(freq: f64, rate: u32, n: usize) -> Vec<f32> {
        (0..n).map(|i| (0.5 * (std::f64::consts::TAU * freq * i as f64 / f64::from(rate)).sin()) as f32).collect()
    }

    /// Feed in uneven blocks, as WASAPI does.
    fn run(rate: u32, input: &[f32]) -> Vec<f32> {
        let mut r = Resampler::new(rate);
        let mut out = Vec::new();
        let mut rest = input;
        for size in [480usize, 1, 37, 441, 1024].into_iter().cycle() {
            if rest.is_empty() {
                break;
            }
            let (head, tail) = rest.split_at(size.min(rest.len()));
            r.process(head, &mut out);
            rest = tail;
        }
        r.flush(&mut out);
        out
    }

    fn rms(s: &[f32]) -> f32 {
        (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).sqrt()
    }

    #[test]
    fn length_is_the_exact_ratio_for_every_rate() {
        for rate in RATES {
            for n in [0usize, 1, rate as usize / 100, rate as usize / 3 + 7] {
                let out = run(rate, &vec![0.1; n]);
                assert_eq!(out.len(), (n * 16_000).div_ceil(rate as usize), "{rate} Hz, {n} samples");
            }
        }
    }

    #[test]
    fn a_sine_in_the_speech_band_comes_out_the_same() {
        for rate in RATES {
            for freq in [200.0, 1_000.0, 3_000.0] {
                let out = run(rate, &sine(freq, rate, rate as usize / 2));
                let want = sine(freq, OUT_RATE, out.len());
                let edge = 200; // the start and the end meet silence
                let error: Vec<f32> = out.iter().zip(&want).map(|(a, b)| a - b).collect();
                let e = rms(&error[edge..error.len() - edge]);
                assert!(e < 0.001, "{rate} Hz, {freq} Hz: error {e}");
            }
        }
    }

    #[test]
    fn nothing_above_eight_khz_folds_back() {
        for rate in [44_100u32, 48_000, 96_000, 192_000] {
            for freq in [8_800.0, 10_000.0, 15_000.0, 20_000.0] {
                let out = run(rate, &sine(freq, rate, rate as usize / 4));
                let alias = rms(&out[200..out.len() - 200]);
                assert!(alias < 0.35 * 0.001, "{rate} Hz, {freq} Hz: {alias}");
            }
        }
    }

    #[test]
    fn level_is_kept() {
        for rate in RATES {
            let out = run(rate, &vec![0.5; rate as usize / 4]);
            assert!(out[300..out.len() - 300].iter().all(|v| (v - 0.5).abs() < 0.002), "{rate}");
        }
    }
}
