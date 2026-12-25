// SPDX-License-Identifier: GPL-3.0-or-later
//! The bench's sung test signal (README §9), so the checks do not depend on a recording: a glottal
//! pulse train (Rosenberg pulse, differentiated: the lip radiation) through three formant resonators
//! (/a/, /i/, /u/ in turn), f0 with a 5 Hz vibrato of ±0.3 semitone, phrases of 2 – 4 s with 40 ms
//! raised-cosine edges, each phrase at the same RMS, pauses of 1 – 3 s, a breath in each pause (noise band-passed 500 Hz – 4 kHz,
//! 300 ms, −12 dB re the voice). A take's phrases have syllables (180 – 320 ms, each at a level drawn
//! in −6 … +3 dB, 15 ms transitions: a 400 ms loudness spread of about 2.5 dB; a real voice has 6), so
//! the louder syllables reach above the mean as a real voice's do (README §2.4, lock-out); a held
//! vowel has none. Deterministic (fixed seed).
//!
//! Also the bleeds of the hold rows: a drum loop (kick, snare, hats) and a bass line (E1 – G2 with its
//! harmonics), both synthetic.

use gfx_dsp::lfo::Rng;
use gfx_dsp::loudness::{lufs, KWeighting};
use std::f64::consts::PI;

/// A sung take: the samples, and per sample whether the voice is singing (inside a phrase).
pub struct Take {
    pub x: Vec<f32>,
    pub singing: Vec<bool>,
}

/// Formants (Hz) and bandwidths (Hz) of /a/, /i/, /u/ (Peterson & Barney, male averages).
const VOWELS: [[(f64, f64); 3]; 3] = [
    [(730.0, 80.0), (1090.0, 90.0), (2440.0, 120.0)],
    [(270.0, 60.0), (2290.0, 100.0), (3010.0, 120.0)],
    [(300.0, 60.0), (870.0, 80.0), (2240.0, 120.0)],
];

/// A two-pole resonator with unity gain at DC.
#[derive(Clone, Copy, Default)]
struct Reson {
    a1: f64,
    a2: f64,
    g: f64,
    y1: f64,
    y2: f64,
}

impl Reson {
    fn set(&mut self, f: f64, bw: f64, sr: f64) {
        let r = (-PI * bw / sr).exp();
        self.a1 = -2.0 * r * (2.0 * PI * f / sr).cos();
        self.a2 = r * r;
        self.g = 1.0 + self.a1 + self.a2;
    }
    fn process(&mut self, x: f64) -> f64 {
        let y = self.g * x - self.a1 * self.y1 - self.a2 * self.y2;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

/// The K-weighted loudness of `x` over the samples where `mask` is true (LUFS).
pub fn masked_lufs(x: &[f32], mask: &[bool], sr: f32) -> f64 {
    let mut k = KWeighting::new(sr);
    let (mut s, mut n) = (0.0, 0usize);
    for (i, &v) in x.iter().enumerate() {
        let y = k.process(v as f64);
        if mask[i] {
            s += y * y;
            n += 1;
        }
    }
    lufs(s / n.max(1) as f64)
}

/// The K-weighted loudness of the whole of `x` (LUFS).
pub fn whole_lufs(x: &[f32], sr: f32) -> f64 {
    masked_lufs(x, &vec![true; x.len()], sr)
}

/// A held vowel (no pauses) of `secs` at f0 `f0` Hz, normalised to `level` LUFS.
pub fn held(secs: f64, f0: f64, level: f64, sr: f32) -> Vec<f32> {
    let t = phrases(&[(0.0, secs)], secs, f0, sr, 0, false, false);
    scale_to(t.x, &t.singing, level, sr)
}

/// A take of `secs`: phrases 2 – 4 s, pauses 1 – 3 s (breaths in them when `breaths`), starting with
/// a pause of `lead` s; normalised so that the singing reads `level` LUFS.
pub fn take(secs: f64, f0: f64, level: f64, sr: f32, seed: u64, lead: f64, breaths: bool) -> Take {
    let mut r = Rng::new(seed);
    let mut spans = Vec::new();
    let mut t = lead;
    while t < secs {
        let len = 2.0 + 2.0 * r.next_f64();
        spans.push((t, (t + len).min(secs)));
        t += len + 1.0 + 2.0 * r.next_f64();
    }
    let tk = phrases(&spans, secs, f0, sr, seed, breaths, true);
    let x = scale_to(tk.x, &tk.singing, level, sr);
    Take { x, singing: tk.singing }
}

fn scale_to(mut x: Vec<f32>, mask: &[bool], level: f64, sr: f32) -> Vec<f32> {
    let l = masked_lufs(&x, mask, sr);
    let g = 10f64.powf((level - l) / 20.0) as f32;
    x.iter_mut().for_each(|v| *v *= g);
    x
}

/// Phrases over [start, end) spans; breaths (−12 dB re the voice, 300 ms) centred in each gap.
fn phrases(spans: &[(f64, f64)], secs: f64, f0: f64, sr: f32, seed: u64, breaths: bool, syllables: bool) -> Take {
    let srd = sr as f64;
    let n = (secs * srd) as usize;
    let mut x = vec![0.0f32; n];
    let mut singing = vec![false; n];
    let mut rs = [Reson::default(); 3];
    let mut phase = 0.0f64;
    let mut vib = 0.0f64;
    let mut prev = 0.0f64;
    let mut rng = Rng::new(seed ^ 0x5eed);
    let edge = 0.040 * srd;
    let mut syl_left = 0usize;
    let mut syl_g = 1.0f64;
    let mut syl_s = 1.0f64;
    let syl_k = 1.0 - (-1.0 / (0.015 * srd)).exp();
    // the voice's peak: about 0.3 before scaling; breaths are scaled from the voice's own RMS below
    for (pi, &(a, b)) in spans.iter().enumerate() {
        for (k, r) in rs.iter_mut().enumerate() {
            let (f, bw) = VOWELS[pi % 3][k];
            r.set(f, bw, srd);
        }
        let (i0, i1) = ((a * srd) as usize, ((b * srd) as usize).min(n));
        for i in i0..i1 {
            let t = (i - i0) as f64;
            let env = if t < edge {
                0.5 * (1.0 - (PI * t / edge).cos())
            } else if t > (i1 - i0) as f64 - edge {
                0.5 * (1.0 - (PI * ((i1 - i0) as f64 - t) / edge).cos())
            } else {
                1.0
            };
            vib += 2.0 * PI * 5.0 / srd;
            let f = f0 * (0.3 / 12.0 * vib.sin()).exp2();
            phase += f / srd;
            if phase >= 1.0 {
                phase -= 1.0;
            }
            // Rosenberg pulse: opening 40 % of the period, closing 16 %, closed after
            let g = if phase < 0.4 {
                0.5 * (1.0 - (PI * phase / 0.4).cos())
            } else if phase < 0.56 {
                (0.5 * PI * (phase - 0.4) / 0.16).cos()
            } else {
                0.0
            };
            let d = g - prev;
            prev = g;
            let mut y = d * srd / f0 * 0.05;
            for r in rs.iter_mut() {
                y = r.process(y);
            }
            if syllables {
                if syl_left == 0 {
                    syl_left = ((0.18 + 0.14 * rng.next_f64()) * srd) as usize;
                    syl_g = 10f64.powf((-6.0 + 9.0 * rng.next_f64()) / 20.0);
                }
                syl_left -= 1;
                syl_s += syl_k * (syl_g - syl_s);
            }
            x[i] = (env * syl_s * y) as f32;
            singing[i] = true;
        }
        // each phrase at the same RMS: at a high f0 a vowel whose formants miss the harmonics would
        // otherwise fall 20 dB or more (a singer tunes them; the generator does not)
        let rms = (x[i0..i1].iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / (i1 - i0).max(1) as f64).sqrt().max(1e-12);
        x[i0..i1].iter_mut().for_each(|v| *v = (*v as f64 * 0.1 / rms) as f32);
    }
    if breaths {
        // the voice's mean square while singing, to place the breaths at −12 dB
        let (mut s, mut c) = (0.0f64, 0usize);
        for i in 0..n {
            if singing[i] {
                s += (x[i] as f64).powi(2);
                c += 1;
            }
        }
        let rms = (s / c.max(1) as f64).sqrt() * 10f64.powf(-12.0 / 20.0);
        let mut bp = [Reson::default(); 2];
        bp[0].set(1000.0, 1200.0, srd);
        bp[1].set(2500.0, 2500.0, srd);
        for w in spans.windows(2) {
            let mid = 0.5 * (w[0].1 + w[1].0);
            let (i0, i1) = (((mid - 0.15) * srd) as usize, (((mid + 0.15) * srd) as usize).min(n));
            let mut buf = vec![0.0f64; i1.saturating_sub(i0)];
            for (j, v) in buf.iter_mut().enumerate() {
                let w = rng.bipolar() as f64;
                let hp = w; // white, then two broad resonators: 500 Hz – 4 kHz
                let y = bp[0].process(hp) + bp[1].process(hp);
                let t = j as f64 / (i1 - i0) as f64;
                *v = y * (PI * t).sin();
            }
            let e = (buf.iter().map(|v| v * v).sum::<f64>() / buf.len().max(1) as f64).sqrt().max(1e-12);
            for (j, v) in buf.iter().enumerate() {
                x[i0 + j] += (v / e * rms) as f32;
            }
        }
    }
    Take { x, singing }
}

/// A drum loop at 120 BPM: kick on 1 and 3, snare on 2 and 4, closed hats on eighths. Peak ~1.
pub fn drums(secs: f64, sr: f32, seed: u64) -> Vec<f32> {
    let srd = sr as f64;
    let n = (secs * srd) as usize;
    let mut x = vec![0.0f64; n];
    let mut r = Rng::new(seed);
    let beat = 0.5 * srd;
    let mut b = 0usize;
    while (b as f64 * beat * 0.5) < n as f64 {
        let i0 = (b as f64 * beat * 0.5) as usize;
        let eighth = b % 8;
        // hats
        for j in 0..(0.05 * srd) as usize {
            if i0 + j >= n {
                break;
            }
            let e = (-(j as f64) / (0.012 * srd)).exp();
            x[i0 + j] += 0.15 * e * r.bipolar() as f64;
        }
        if eighth == 0 || eighth == 4 {
            let mut ph = 0.0;
            for j in 0..(0.3 * srd) as usize {
                if i0 + j >= n {
                    break;
                }
                let t = j as f64 / srd;
                let f = 50.0 + 100.0 * (-t / 0.03).exp();
                ph += 2.0 * PI * f / srd;
                x[i0 + j] += 0.9 * (-t / 0.12).exp() * ph.sin();
            }
        }
        if eighth == 2 || eighth == 6 {
            let mut ph = 0.0;
            for j in 0..(0.25 * srd) as usize {
                if i0 + j >= n {
                    break;
                }
                let t = j as f64 / srd;
                ph += 2.0 * PI * 190.0 / srd;
                x[i0 + j] += (-t / 0.08).exp() * (0.4 * ph.sin() + 0.5 * r.bipolar() as f64);
            }
        }
        b += 1;
    }
    x.into_iter().map(|v| v as f32).collect()
}

/// A bass line: quarter notes at 120 BPM over E1 – G2, a plucked saw-like tone (harmonics 1 – 8,
/// 1 / k), decaying with 0.6 s. Peak ~1.
pub fn bass(secs: f64, sr: f32) -> Vec<f32> {
    let srd = sr as f64;
    let n = (secs * srd) as usize;
    let notes = [41.20, 41.20, 55.0, 61.74, 49.0, 41.20, 73.42, 98.0];
    let len = (0.5 * srd) as usize;
    let mut x = vec![0.0f32; n];
    for (q, chunk) in x.chunks_mut(len).enumerate() {
        let f = notes[q % notes.len()];
        for (j, v) in chunk.iter_mut().enumerate() {
            let t = j as f64 / srd;
            let mut s = 0.0;
            for k in 1..=8 {
                s += (2.0 * PI * f * k as f64 * t).sin() / k as f64;
            }
            let att = (t / 0.005).min(1.0);
            *v = (0.5 * att * (-t / 0.6).exp() * s) as f32;
        }
    }
    x
}

/// `x` scaled so that its whole loudness is `level` LUFS.
pub fn at_lufs(mut x: Vec<f32>, level: f64, sr: f32) -> Vec<f32> {
    let l = whole_lufs(&x, sr);
    let g = 10f64.powf((level - l) / 20.0) as f32;
    x.iter_mut().for_each(|v| *v *= g);
    x
}
