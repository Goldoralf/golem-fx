// SPDX-License-Identifier: GPL-3.0-or-later
//! The feedback-loop harness (gfx-suppressor README §8.1) and gfx-suppressor's gate (§3.8, the review's
//! rows 0 – 5).
//!
//!   gfx-bench loop <effect> --room <spec> [--source noise|voice|<wav>] [--gain dB|a:b] [--secs s]
//!                  [--sr r] [--set id=v]… [--comp] [--out <wav>]      the generic loop: the mic signal
//!   gfx-bench suppressor gate [--rows 0,1,1b,2,3,3b,4,5] [--minutes m] [--sr r] [--step-s s]
//!                  [--voice <wav>]… [--tones <wav>]… [--keys <wav>]   the gate, as a markdown table
//!   gfx-bench suppressor open <wav>… [--set id=v]… [--minutes m]     row 0 / 1 on files (Raph's takes)
//!
//! - **Room** (seeded): exponentially decaying Gaussian noise (T60), a direct delay plus the hardware
//!   latency, band-limited 100 Hz – 8 kHz (2nd-order Butterworth), colourings (*flat*, *vocal wedge*,
//!   *acoustic body* 110 or 220 Hz), or *modal* (30 decaying sinusoids, levels spread 10 dB, over a
//!   diffuse tail 12 dB under them). Normalised so that max |H| = 1: MSG 0 dB at gain 0.
//! - **Loop**: the effect in blocks of 32, an optional compressor (gfx-comp 4 : 1, −20 dBFS, 10 / 100
//!   ms), the forward gain, a PA soft clip (2 · tanh(x / 2): +6 dBFS), the room (uniformly partitioned
//!   overlap-save, blocks of 128, exact because the loop delay is longer), back to the input.
//! - **Added stable gain**: at each 0.5 dB step, after `step_s` (20 s), the MSG on the loop response with
//!   the pedal's notches as they are (−max over frequency of |H · N|). ASG = the highest step at which
//!   that MSG is still at least the step. **Oracle**: ideal notches placed greedily on the same
//!   response (the highest peak gets a notch or 3 dB more), same count, width and depth law.
//! - **Reaction**: the howl's line = the mic through Q 30 band-passes at the room's three highest loop
//!   peaks, 20 ms RMS (sine-equivalent dBFS), against the broadband noise-driven mic level.
//! - **Open loop** (rows 0, 1, 1b): the pedal on a source with no loop; every trial is a false alarm.
//!   Material looped with level offsets −6 / 0 / +6 dB over a −60 dBFS noise floor.

use crate::wav;
use gfx_dsp::lfo::Rng;
use gfx_dsp::Effect;
use gfx_suppressor::policy::{Ev, Event, Stats};
use gfx_suppressor::{bell_db, Suppressor};
use realfft::num_complex::Complex;
use realfft::RealFftPlanner;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const PI: f64 = std::f64::consts::PI;

// ---------------------------------------------------------------------------------------------
// rooms

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Colour {
    Flat,
    Wedge,
    /// a single body mode (Hz)
    Body(f64),
    Modal,
}

#[derive(Clone, Copy, Debug)]
pub struct RoomSpec {
    pub colour: Colour,
    pub t60: f64,
    pub direct_ms: f64,
    pub hw_ms: f64,
    pub seed: u64,
}

impl RoomSpec {
    pub fn name(&self) -> String {
        let c = match self.colour {
            Colour::Flat => "flat".to_string(),
            Colour::Wedge => "wedge".to_string(),
            Colour::Body(f) => format!("body {f:.0} Hz"),
            Colour::Modal => "modal".to_string(),
        };
        format!("{c} T60 {:.1} s, {:.0} + {:.0} ms", self.t60, self.direct_ms, self.hw_ms)
    }
    /// `flat`, `wedge`, `body110`, `body220`, `modal`, optionally `:t60`.
    pub fn parse(s: &str) -> Option<Self> {
        let (c, t) = s.split_once(':').map_or((s, None), |(a, b)| (a, b.parse::<f64>().ok()));
        let colour = match c {
            "flat" => Colour::Flat,
            "wedge" => Colour::Wedge,
            "modal" => Colour::Modal,
            "body110" => Colour::Body(110.0),
            "body220" => Colour::Body(220.0),
            _ => return None,
        };
        let t60 = t.unwrap_or(0.6);
        let (d, h) = if t60 <= 0.4 {
            (3.0, 3.0)
        } else if t60 <= 0.8 {
            (8.0, 6.0)
        } else {
            (15.0, 12.0)
        };
        Some(Self { colour, t60, direct_ms: d, hw_ms: h, seed: 7 })
    }
}

#[derive(Clone, Copy)]
struct Bq {
    b: [f64; 3],
    a: [f64; 2],
    z: [f64; 2],
}

impl Bq {
    fn run(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
    fn norm(b: [f64; 3], a: [f64; 3]) -> Self {
        Self { b: [b[0] / a[0], b[1] / a[0], b[2] / a[0]], a: [a[1] / a[0], a[2] / a[0]], z: [0.0; 2] }
    }
    fn lp(fc: f64, fs: f64) -> Self {
        let w = 2.0 * PI * fc / fs;
        let al = w.sin() / (2.0 * std::f64::consts::FRAC_1_SQRT_2);
        let c = w.cos();
        Self::norm([(1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0], [1.0 + al, -2.0 * c, 1.0 - al])
    }
    fn hp(fc: f64, fs: f64) -> Self {
        let w = 2.0 * PI * fc / fs;
        let al = w.sin() / (2.0 * std::f64::consts::FRAC_1_SQRT_2);
        let c = w.cos();
        Self::norm([(1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0], [1.0 + al, -2.0 * c, 1.0 - al])
    }
    fn peak(fc: f64, g_db: f64, q: f64, fs: f64) -> Self {
        let a = 10f64.powf(g_db / 40.0);
        let w = 2.0 * PI * fc / fs;
        let al = w.sin() / (2.0 * q);
        let c = w.cos();
        Self::norm([1.0 + al * a, -2.0 * c, 1.0 - al * a], [1.0 + al / a, -2.0 * c, 1.0 - al / a])
    }
    fn bandpass(fc: f64, q: f64, fs: f64) -> Self {
        let w = 2.0 * PI * fc / fs;
        let al = w.sin() / (2.0 * q);
        let c = w.cos();
        Self::norm([al, 0.0, -al], [1.0 + al, -2.0 * c, 1.0 - al])
    }
}

fn gauss(r: &mut Rng) -> f64 {
    let u1 = (0.5 * (r.bipolar() as f64 + 1.0)).max(1e-12);
    let u2 = 0.5 * (r.bipolar() as f64 + 1.0);
    (-2.0 * u1.ln()).sqrt() * (2.0 * PI * u2).cos()
}

/// A room: its impulse response and its magnitude on a fine grid.
pub struct Room {
    pub spec: RoomSpec,
    pub fs: f64,
    pub ir: Vec<f64>,
    /// |H| in dB on bins of `df` Hz (0 … fs / 2)
    pub h_db: Vec<f32>,
    pub df: f64,
    /// the three highest loop peaks (Hz), at least 1/6 octave apart
    pub peaks: [f64; 3],
}

impl Room {
    pub fn new(spec: RoomSpec, fs: f64) -> Self {
        let mut r = Rng::new(spec.seed);
        let len = (fs * spec.t60 * 1.2) as usize;
        let d0 = ((spec.direct_ms + spec.hw_ms) * fs / 1000.0) as usize;
        let mut h = vec![0.0f64; len];
        match spec.colour {
            Colour::Modal => {
                // 30 decaying modes at seeded frequencies (log-uniform 120 Hz – 6 kHz), levels spread 10 dB,
                // over a diffuse tail 12 dB under them
                let mut modes = Vec::new();
                for _ in 0..30 {
                    let u = 0.5 * (r.bipolar() as f64 + 1.0);
                    let f = 120.0 * (6000.0f64 / 120.0).powf(u);
                    let lv = 10f64.powf(-10.0 * 0.5 * (r.bipolar() as f64 + 1.0) / 20.0);
                    let tm = spec.t60 * (0.6 + 0.8 * 0.5 * (r.bipolar() as f64 + 1.0));
                    let ph = PI * r.bipolar() as f64;
                    modes.push((f, lv, tm, ph));
                }
                let tail = 10f64.powf(-12.0 / 20.0);
                for n in d0..len {
                    let t = (n - d0) as f64 / fs;
                    let mut v = 0.0;
                    for &(f, lv, tm, ph) in &modes {
                        v += lv * 10f64.powf(-3.0 * t / tm) * (2.0 * PI * f * t + ph).sin();
                    }
                    h[n] = v * 0.05 + tail * 0.05 * gauss(&mut r) * 10f64.powf(-3.0 * t / spec.t60);
                }
            }
            _ => {
                for n in d0..len {
                    let t = (n - d0) as f64 / fs;
                    h[n] = gauss(&mut r) * 10f64.powf(-3.0 * t / spec.t60);
                }
            }
        }
        let mut filt = vec![Bq::hp(100.0, fs), Bq::lp(8000.0, fs)];
        match spec.colour {
            Colour::Wedge => {
                filt.push(Bq::peak(2800.0, 6.0, 2.0, fs));
                filt.push(Bq::peak(1150.0, 5.0, 4.0, fs));
            }
            Colour::Body(f) => filt.push(Bq::peak(f, 8.0, 5.0, fs)),
            _ => {}
        }
        for b in filt.iter_mut() {
            for v in h.iter_mut() {
                *v = b.run(*v);
            }
        }
        // the spectrum on a fine grid
        let nf = (8 * len).next_power_of_two().max(1 << 18);
        let mut planner = RealFftPlanner::<f64>::new();
        let fft = planner.plan_fft_forward(nf);
        let mut buf = vec![0.0f64; nf];
        buf[..len].copy_from_slice(&h);
        let mut spec_c = fft.make_output_vec();
        fft.process(&mut buf, &mut spec_c).expect("fft");
        let mag: Vec<f64> = spec_c.iter().map(|c| c.norm()).collect();
        let peak = mag.iter().cloned().fold(0.0, f64::max);
        for v in h.iter_mut() {
            *v /= peak;
        }
        let h_db: Vec<f32> = mag.iter().map(|m| (20.0 * (m / peak).max(1e-12).log10()) as f32).collect();
        let df = fs / nf as f64;
        let mut room = Self { spec, fs, ir: h, h_db, df, peaks: [0.0; 3] };
        room.peaks = room.top_peaks();
        room
    }

    fn top_peaks(&self) -> [f64; 3] {
        let mut idx: Vec<usize> = (1..self.h_db.len() - 1).filter(|&k| self.h_db[k] >= self.h_db[k - 1] && self.h_db[k] >= self.h_db[k + 1]).collect();
        idx.sort_by(|&a, &b| self.h_db[b].total_cmp(&self.h_db[a]));
        let mut out = [0.0; 3];
        let mut n = 0;
        for k in idx {
            let f = k as f64 * self.df;
            if f < 60.0 {
                continue;
            }
            if out[..n].iter().all(|&g| (f / g).log2().abs() > 1.0 / 6.0) {
                out[n] = f;
                n += 1;
                if n == 3 {
                    break;
                }
            }
        }
        out
    }

    /// −max over 60 Hz – 16 kHz of the loop response with `notch_db(f)` added (dB re gain 0).
    pub fn msg_with(&self, notch_db: impl Fn(f64) -> f64) -> f64 {
        let k0 = (60.0 / self.df) as usize;
        let k1 = ((16000.0f64.min(0.45 * self.fs)) / self.df) as usize;
        let mut mx = f64::MIN;
        for k in k0..k1 {
            let v = self.h_db[k] as f64;
            if v < mx - 31.0 {
                continue;
            }
            mx = mx.max(v + notch_db(k as f64 * self.df));
        }
        -mx
    }

    /// Peaks within 3 dB of the top (README §1.5).
    pub fn near_top(&self) -> usize {
        let k0 = (60.0 / self.df) as usize;
        (k0..self.h_db.len() - 1).filter(|&k| self.h_db[k] > -3.0 && self.h_db[k] >= self.h_db[k - 1] && self.h_db[k] >= self.h_db[k + 1]).count()
    }
}

/// The oracle (review): ideal notches placed greedily on the loop response — the highest peak gets a new
/// notch, or 3 dB more on the notch already there, up to `count` notches of width `w` (¢ at −6 dB, deeper
/// is narrower) and depth `depth`; Learn's ladder starts at 3 dB, the others' at 6. Returns its MSG.
pub fn oracle(room: &Room, count: usize, w: f64, depth: f64, first: f64, lowest: f64) -> f64 {
    let fs = room.fs;
    let k0 = (lowest.max(60.0) / room.df) as usize;
    let k1 = ((12000.0f64.min(0.45 * fs)) / room.df) as usize;
    let mut tot: Vec<f64> = room.h_db[k0..k1].iter().map(|&v| v as f64).collect();
    let mut notches: Vec<(f64, f64)> = Vec::new();
    let band = |f: f64| -> (usize, usize) {
        let lo = ((f / 2.0) / room.df) as usize;
        let hi = ((f * 2.0) / room.df) as usize;
        (lo.max(k0) - k0, hi.min(k1 - 1) - k0)
    };
    for _ in 0..200 {
        let (im, _) = tot.iter().enumerate().fold((0, f64::MIN), |a, (i, &v)| if v > a.1 { (i, v) } else { a });
        let f = (im + k0) as f64 * room.df;
        // a notch whose half-depth band holds the peak
        let near = notches.iter().position(|&(nf, _)| (1200.0 * (f / nf).log2()).abs() <= 0.5 * w);
        let (nf, old, new) = match near {
            Some(i) => {
                let (nf, c) = notches[i];
                if c >= depth {
                    break;
                }
                let nc = (c + 3.0).min(depth);
                notches[i].1 = nc;
                (nf, c, nc)
            }
            None => {
                if notches.len() >= count {
                    break;
                }
                notches.push((f, first));
                (f, 0.0, first)
            }
        };
        let (lo, hi) = band(nf);
        for j in lo..=hi {
            let fr = (j + k0) as f64 * room.df;
            tot[j] += bell_db(fr, nf, new, w, fs) - if old > 0.0 { bell_db(fr, nf, old, w, fs) } else { 0.0 };
        }
    }
    -tot.iter().cloned().fold(f64::MIN, f64::max)
}

// ---------------------------------------------------------------------------------------------
// the convolver and the loop

struct Upols {
    b: usize,
    parts: Vec<Vec<Complex<f64>>>,
    fdl: Vec<Vec<Complex<f64>>>,
    head: usize,
    inbuf: Vec<f64>,
    fwd: Arc<dyn realfft::RealToComplex<f64>>,
    inv: Arc<dyn realfft::ComplexToReal<f64>>,
    acc: Vec<Complex<f64>>,
    tbuf: Vec<f64>,
    obuf: Vec<f64>,
}

impl Upols {
    /// The convolution with `ir` shifted by `b` (its first `b` taps must be zero): the output of block j is
    /// the true feedback for block j + 1.
    fn new(ir: &[f64], b: usize) -> Self {
        let n = 2 * b;
        let mut planner = RealFftPlanner::<f64>::new();
        let fwd = planner.plan_fft_forward(n);
        let inv = planner.plan_fft_inverse(n);
        assert!(ir[..b].iter().all(|&v| v == 0.0), "the loop delay must be longer than the block");
        let tail = &ir[b..];
        let np = tail.len().div_ceil(b).max(1);
        let mut parts = Vec::with_capacity(np);
        for p in 0..np {
            let mut t = vec![0.0f64; n];
            for i in 0..b {
                if let Some(&v) = tail.get(p * b + i) {
                    t[i] = v;
                }
            }
            let mut s = fwd.make_output_vec();
            fwd.process(&mut t, &mut s).expect("fft");
            parts.push(s);
        }
        let nb = b + 1;
        Self {
            b,
            fdl: vec![vec![Complex::new(0.0, 0.0); nb]; np],
            parts,
            head: 0,
            inbuf: vec![0.0; n],
            fwd,
            inv,
            acc: vec![Complex::new(0.0, 0.0); nb],
            tbuf: vec![0.0; n],
            obuf: vec![0.0; n],
        }
    }

    fn block(&mut self, x: &[f64], out: &mut [f64]) {
        let b = self.b;
        self.inbuf.copy_within(b.., 0);
        self.inbuf[b..].copy_from_slice(x);
        self.tbuf.copy_from_slice(&self.inbuf);
        let np = self.parts.len();
        self.head = (self.head + np - 1) % np;
        let h = self.head;
        self.fwd.process(&mut self.tbuf, &mut self.fdl[h]).expect("fft");
        for a in self.acc.iter_mut() {
            *a = Complex::new(0.0, 0.0);
        }
        for p in 0..np {
            let xs = &self.fdl[(h + p) % np];
            let hs = &self.parts[p];
            for k in 0..=b {
                self.acc[k] += xs[k] * hs[k];
            }
        }
        self.inv.process(&mut self.acc, &mut self.obuf).expect("ifft");
        let sc = 1.0 / (2 * b) as f64;
        for i in 0..b {
            out[i] = self.obuf[b + i] * sc;
        }
    }
}

/// What a loop run returns.
pub struct LoopRun {
    pub mic: Vec<f32>,
    pub stats: Option<Stats>,
    pub events: Vec<Event>,
    /// MSG with the notches at the end of each gain step (dB), and the step's gain
    pub steps: Vec<(f64, f64)>,
    /// the notches at the end of each step (hz, cut, width)
    pub notches: Vec<Vec<(f32, f32, f32)>>,
}

/// The settings of a loop run.
pub struct LoopCfg<'a> {
    pub sets: &'a [(String, f32)],
    /// gain (dB re the howl point) per sample: a function of time (s)
    pub gain: &'a dyn Fn(f64) -> f64,
    /// the step boundaries at which the notches are read (s)
    pub reads: &'a [f64],
    pub comp: bool,
    /// Learn: turned off at this time (s)
    pub learn_off_at: Option<f64>,
    /// the pedal in the loop (false: the bare loop)
    pub pedal: bool,
}

pub fn run_loop(room: &Room, src: &[f32], cfg: &LoopCfg) -> LoopRun {
    const B: usize = 128;
    const PB: usize = 32;
    let fs = room.fs;
    let mut conv = Upols::new(&room.ir, B);
    let mut sup = Suppressor::new();
    sup.prepare(fs as f32, PB, 1);
    // the gate measures Live: six slots unless a row sets fewer (the plugin's default is 0 since v1)
    sup.set_param("live_count", 6.0);
    for (k, v) in cfg.sets {
        sup.set_param(k, *v);
    }
    sup.reset();
    sup.set_log(true);
    let mut comp = gfx_comp::Comp::new();
    comp.prepare(fs as f32, PB, 1);
    for (k, v) in [("thresh", -20.0), ("ratio", 4.0), ("makeup", 0.0), ("attack", 10.0), ("release", 100.0), ("auto_release", 0.0)] {
        comp.set_param(k, v);
    }
    comp.reset();
    let n = src.len() / B * B;
    let mut mic = vec![0.0f32; n];
    let mut fb = vec![0.0f64; B];
    let mut ublk = vec![0.0f64; B];
    let mut y = [0.0f32; B];
    let mut events = Vec::new();
    let mut steps = Vec::new();
    let mut notches = Vec::new();
    let mut ri = 0;
    let mut learn_off = cfg.learn_off_at;
    for blk in 0..n / B {
        let s0 = blk * B;
        let t = s0 as f64 / fs;
        if let Some(lt) = learn_off {
            if t >= lt {
                sup.set_param("learn", 0.0);
                learn_off = None;
            }
        }
        for i in 0..B {
            let m = src[s0 + i] as f64 + fb[i];
            mic[s0 + i] = m as f32;
            y[i] = m as f32;
        }
        for c in 0..B / PB {
            let sl = &mut y[c * PB..(c + 1) * PB];
            if cfg.pedal {
                sup.process(&mut [sl]);
            }
            if cfg.comp {
                comp.process(&mut [sl]);
            }
        }
        for i in 0..B {
            let g = 10f64.powf((cfg.gain)((s0 + i) as f64 / fs) / 20.0);
            ublk[i] = 2.0 * (0.5 * g * y[i] as f64).tanh();
        }
        conv.block(&ublk, &mut fb);
        while ri < cfg.reads.len() && t + B as f64 / fs >= cfg.reads[ri] {
            let g = (cfg.gain)(cfg.reads[ri] - 0.01);
            let msg = if cfg.pedal { room.msg_with(|f| sup.response_db(f)) } else { 0.0 };
            steps.push((g, msg));
            notches.push(sup.notches());
            ri += 1;
        }
        if blk % 64 == 0 {
            sup.take_events(&mut events);
        }
    }
    sup.take_events(&mut events);
    LoopRun { mic, stats: cfg.pedal.then(|| sup.stats()), events, steps, notches }
}

// ---------------------------------------------------------------------------------------------
// sources

/// The −60 dBFS noise floor (white, RMS).
pub fn noise_floor(n: usize, seed: u64) -> Vec<f32> {
    let mut r = Rng::new(seed);
    let a = 10f32.powf(-60.0 / 20.0) * 3f32.sqrt();
    (0..n).map(|_| a * r.bipolar()).collect()
}

/// A synthetic sung voice (README §3.8): phrases of notes 0.6 – 3 s, f0 100 – 400 Hz, straight or with a
/// 5.5 Hz ±1.2 % vibrato, 0.3 % jitter, harmonics through three vowel formants, breath; RMS ≈ `rms_db`
/// dBFS during the notes. `straight` 0 – 1: the share of straight notes.
pub fn voice(n: usize, fs: f64, seed: u64, rms_db: f64, straight: f64) -> Vec<f32> {
    let mut r = Rng::new(seed);
    let vowels: [[(f64, f64); 3]; 5] = [
        [(700.0, 110.0), (1220.0, 120.0), (2600.0, 160.0)],
        [(300.0, 60.0), (2300.0, 120.0), (3000.0, 170.0)],
        [(500.0, 80.0), (1000.0, 100.0), (2500.0, 160.0)],
        [(350.0, 70.0), (800.0, 90.0), (2300.0, 150.0)],
        [(550.0, 90.0), (1800.0, 120.0), (2600.0, 160.0)],
    ];
    let mut out = vec![0.0f32; n];
    let mut i = 0usize;
    let u = |r: &mut Rng| 0.5 * (r.bipolar() as f64 + 1.0);
    let mut jit = 0.0f64;
    while i < n {
        let gap = ((0.15 + 0.6 * u(&mut r)) * fs) as usize;
        i += gap;
        let len = ((0.6 + 2.4 * u(&mut r)) * fs) as usize;
        if i >= n {
            break;
        }
        let f0 = 100.0 * 4f64.powf(u(&mut r));
        let vib = if u(&mut r) < straight { 0.0 } else { 0.012 };
        let vw = vowels[(u(&mut r) * 4.999) as usize];
        let lvl = 10f64.powf((rms_db + 6.0 * r.bipolar() as f64 * 0.5) / 20.0);
        let nh = ((5000.0 / f0) as usize).clamp(1, 48);
        let mut amps = vec![0.0f64; nh];
        for (k, a) in amps.iter_mut().enumerate() {
            let fk = (k + 1) as f64 * f0;
            let mut env = 1.0 / ((k + 1) as f64).powf(1.2);
            for &(fc, bw) in &vw {
                let d = (fk - fc) / bw;
                env *= 1.0 + 3.0 / (1.0 + d * d);
            }
            *a = env;
        }
        let norm = (amps.iter().map(|a| a * a).sum::<f64>() / 2.0).sqrt();
        let mut ph = vec![0.0f64; nh];
        let vph0 = 2.0 * PI * u(&mut r);
        let end = (i + len).min(n);
        let att = (0.04 * fs) as usize;
        for j in i..end {
            let jj = j - i;
            // jitter: a slow random walk of 0.3 % RMS
            jit = 0.999 * jit + 0.0447 * 0.003 * r.bipolar() as f64 * 1.732;
            let fi = f0 * (1.0 + jit + vib * (vph0 + 2.0 * PI * 5.5 * jj as f64 / fs).sin());
            let e = (jj.min(end - 1 - j) as f64 / att as f64).min(1.0);
            let mut v = 0.0;
            for k in 0..nh {
                ph[k] += 2.0 * PI * fi * (k + 1) as f64 / fs;
                if ph[k] > 2.0 * PI {
                    ph[k] -= 2.0 * PI;
                }
                v += amps[k] * ph[k].sin();
            }
            let breath = 0.01 * r.bipolar() as f64;
            out[j] += (lvl * e * (v / norm + breath)) as f32;
        }
        i = end;
    }
    out
}

/// Near-pure sustained tones (flute, whistle): 523 – 1,319 Hz, 2nd harmonic −35 dB, 0.1 % jitter, notes
/// 1 – 3 s, RMS ≈ −20 dBFS.
pub fn tones(n: usize, fs: f64, seed: u64) -> Vec<f32> {
    let mut r = Rng::new(seed);
    let u = |r: &mut Rng| 0.5 * (r.bipolar() as f64 + 1.0);
    let mut out = vec![0.0f32; n];
    let mut i = 0;
    let mut jit = 0.0f64;
    while i < n {
        i += ((0.1 + 0.4 * u(&mut r)) * fs) as usize;
        let len = ((1.0 + 2.0 * u(&mut r)) * fs) as usize;
        let f = 523.0 * 2.52f64.powf(u(&mut r));
        let a = 0.1 * 10f64.powf(3.0 * r.bipolar() as f64 / 20.0) * 1.414;
        let end = (i + len).min(n);
        let att = (0.03 * fs) as usize;
        let mut ph = 0.0f64;
        for j in i..end {
            jit = 0.999 * jit + 0.0447 * 0.001 * r.bipolar() as f64 * 1.732;
            ph += 2.0 * PI * f * (1.0 + jit) / fs;
            let e = ((j - i).min(end - 1 - j) as f64 / att as f64).min(1.0);
            out[j] += (a * e * (ph.sin() + 0.018 * (2.0 * ph).sin())) as f32;
        }
        i = end;
    }
    out
}

/// A held organ / pad (the bleed of row 1b): three-note chords of drawbar sines (8', 4', 2 2/3'), 4 s each,
/// RMS ≈ −20 dBFS.
pub fn organ(n: usize, fs: f64, seed: u64) -> Vec<f32> {
    let mut r = Rng::new(seed);
    let mut out = vec![0.0f32; n];
    let len = (4.0 * fs) as usize;
    let mut i = 0;
    while i < n {
        let root = 48.0 + (12.0 * 0.5 * (r.bipolar() as f64 + 1.0)).floor();
        let notes = [root, root + 4.0, root + 7.0];
        let end = (i + len).min(n);
        for (q, &m) in notes.iter().enumerate() {
            let f = 440.0 * 2f64.powf((m - 69.0) / 12.0);
            for (h, a) in [(1.0, 1.0), (2.0, 0.7), (3.0, 0.5)] {
                let w = 2.0 * PI * f * h / fs;
                let p0 = q as f64 + h;
                for j in i..end {
                    let e = (((j - i).min(end - 1 - j)) as f64 / (0.02 * fs)).min(1.0);
                    out[j] += (0.03 * a * e * (w * (j - i) as f64 + p0).sin()) as f32;
                }
            }
        }
        i = end;
    }
    out
}

/// A file as a mono source at `fs`, its level brought to `rms_db` dBFS.
pub fn file_source(p: &Path, fs: f64) -> Result<Vec<f32>, String> {
    let a = wav::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let x = &a.channels[0];
    let x: Vec<f32> = if (a.sample_rate as f64 - fs).abs() < 1.0 {
        x.clone()
    } else {
        // linear resampling: enough for a false-alarm count
        let ratio = a.sample_rate as f64 / fs;
        let m = (x.len() as f64 / ratio) as usize;
        (0..m)
            .map(|i| {
                let t = i as f64 * ratio;
                let k = t as usize;
                let f = (t - k as f64) as f32;
                x[k] * (1.0 - f) + x.get(k + 1).copied().unwrap_or(0.0) * f
            })
            .collect()
    };
    Ok(x)
}

fn rms_db(x: &[f32]) -> f64 {
    let s = x.iter().map(|&v| (v as f64).powi(2)).sum::<f64>() / x.len().max(1) as f64;
    10.0 * s.max(1e-30).log10()
}

/// Material looped to `n` samples with level offsets −6 / 0 / +6 dB per pass, normalised to `rms` dBFS,
/// over the −60 dBFS floor.
pub fn looped(parts: &[Vec<f32>], n: usize, rms: f64, seed: u64) -> Vec<f32> {
    let mut out = noise_floor(n, seed);
    let mut i = 0;
    let mut pass = 0usize;
    while i < n {
        for p in parts {
            if i >= n {
                break;
            }
            let g = 10f64.powf((rms - rms_db(p) + [-6.0, 0.0, 6.0][pass % 3]) / 20.0) as f32;
            for (j, &v) in p.iter().enumerate() {
                if i + j >= n {
                    break;
                }
                out[i + j] += g * v;
            }
            i += p.len();
        }
        pass += 1;
    }
    out
}

// ---------------------------------------------------------------------------------------------
// measures

/// Open loop: the pedal on a source; stats.
pub fn open_loop(x: &[f32], fs: f64, sets: &[(String, f32)]) -> Stats {
    let mut sup = Suppressor::new();
    sup.prepare(fs as f32, 128, 1);
    sup.set_param("live_count", 6.0);
    for (k, v) in sets {
        sup.set_param(k, *v);
    }
    sup.reset();
    let ev = std::env::var("SUP_EVENTS").is_ok();
    sup.set_log(ev);
    let mut buf = vec![0.0f32; 128];
    let mut evs = Vec::new();
    for c in x.chunks(128) {
        buf[..c.len()].copy_from_slice(c);
        sup.process(&mut [&mut buf[..c.len()]]);
        if ev {
            sup.take_events(&mut evs);
        }
    }
    if std::env::var("SUP_DEBUG").is_ok() {
        eprintln!("grids: {:?} / {:?}", sup.grid(0).stats, sup.grid(1).stats);
    }
    if ev {
        for e in evs {
            if !matches!(e.ev, Ev::Deepen) {
                eprintln!("  {:8.3} s {:?} {:.1} Hz {:.1} dB", e.t, e.ev, e.hz, e.cut);
            }
        }
    }
    sup.stats()
}

/// The open-loop row of one class: trials per minute, share confirmed, confirmed count, s / min under
/// a trial or provisional notch.
pub struct OpenRow {
    pub class: String,
    pub sens: f32,
    pub minutes: f64,
    pub st: Stats,
}

impl OpenRow {
    pub fn trials_pm(&self) -> f64 {
        self.st.trials as f64 / self.minutes
    }
    pub fn conf_share(&self) -> f64 {
        if self.st.trials == 0 {
            0.0
        } else {
            (self.st.confirms_fast + self.st.confirms_regrow) as f64 / self.st.trials as f64
        }
    }
    pub fn under_spm(&self) -> f64 {
        (self.st.trial_s + self.st.prov_s) / self.minutes
    }
}

/// The howl line level (sine-equivalent dBFS, 20 ms windows): the largest of the Q 30 band-passes at the
/// room's three highest peaks.
pub fn line_db(x: &[f32], room: &Room) -> Vec<f64> {
    let fs = room.fs;
    let w = (0.02 * fs) as usize;
    let mut bps: Vec<Bq> = room.peaks.iter().filter(|&&f| f > 0.0).map(|&f| Bq::bandpass(f, 30.0, fs)).collect();
    let mut acc = vec![0.0f64; bps.len()];
    let mut out = Vec::with_capacity(x.len() / w + 1);
    for (i, &v) in x.iter().enumerate() {
        for (b, a) in bps.iter_mut().zip(acc.iter_mut()) {
            let y = b.run(v as f64);
            *a += y * y;
        }
        if (i + 1) % w == 0 {
            let m = acc.iter().cloned().fold(0.0, f64::max) / w as f64;
            out.push(10.0 * (2.0 * m).max(1e-30).log10());
            acc.iter_mut().for_each(|a| *a = 0.0);
        }
    }
    out
}

fn pass(b: bool) -> &'static str {
    if b {
        "pass"
    } else {
        "**FAIL**"
    }
}

fn sets_of(kv: &[(&str, f32)]) -> Vec<(String, f32)> {
    kv.iter().map(|(k, v)| (k.to_string(), *v)).collect()
}

/// Row 2's run: steps of 0.5 dB from +0.5, `step_s` each; ASG and the MSGs.
pub struct AsgRow {
    pub room: String,
    pub policy: &'static str,
    pub asg: f64,
    pub oracle: f64,
    pub min_msg: f64,
    pub steps: Vec<(f64, f64)>,
    pub stats: Option<Stats>,
}

pub fn asg(room: &Room, policy: &'static str, step_s: f64, comp: bool, max_steps: usize) -> AsgRow {
    let fs = room.fs;
    let (sets, learn) = match policy {
        "Speech" => (sets_of(&[("content", 1.0)]), false),
        "Learn" => (sets_of(&[("learn", 1.0), ("live_count", 0.0)]), true),
        _ => (sets_of(&[("content", 0.0)]), false),
    };
    let first = if learn { 3.0 } else { 6.0 };
    let orc = oracle(room, 6, 60.0, 18.0, first, 100.0);
    let nsteps = max_steps.min(((orc + 2.5) / 0.5).ceil().max(4.0) as usize);
    let total = step_s * nsteps as f64;
    let src = noise_floor((total * fs) as usize + 256, 11);
    let gain = move |t: f64| 0.5 * ((t / step_s).floor() + 1.0);
    let reads: Vec<f64> = (1..=nsteps).map(|k| k as f64 * step_s).collect();
    let run = run_loop(room, &src, &LoopCfg { sets: &sets, gain: &gain, reads: &reads, comp, learn_off_at: None, pedal: true });
    // ASG: the MSG on the frozen notches at the highest step that ended under control (the mic's last
    // 2 s under −40 dBFS RMS: no howl); never below 0 (the bare room's)
    let mut asg = 0.0f64;
    let mut min_msg = f64::MAX;
    for (k, &(_, msg)) in run.steps.iter().enumerate() {
        min_msg = min_msg.min(msg);
        let b = ((k + 1) as f64 * step_s * fs) as usize;
        let a = b.saturating_sub((2.0 * fs) as usize);
        let controlled = b <= run.mic.len() && rms_db(&run.mic[a..b]) < -40.0;
        if controlled {
            asg = msg.max(0.0);
        }
    }
    AsgRow { room: room.spec.name(), policy, asg, oracle: orc, min_msg, steps: run.steps, stats: run.stats }
}

/// The bare loop's howl point (dB re the MSG proxy max |H|): the lowest gain, to 0.25 dB, at which the
/// noise-driven loop runs away within 8 s. The phase must turn to 0 where |H| peaks: it lies 0 – 2 dB over
/// the proxy.
pub fn howl_point(room: &Room, comp: bool) -> f64 {
    let fs = room.fs;
    let src = noise_floor((8.0 * fs) as usize, 3);
    let howls = |g: f64| {
        let r = run_loop(room, &src, &LoopCfg { sets: &[], gain: &move |_| g, reads: &[], comp, learn_off_at: None, pedal: false });
        let n = r.mic.len();
        rms_db(&r.mic[n - fs as usize..]) > -45.0
    };
    let (mut lo, mut hi) = (0.0f64, 4.0f64);
    if !howls(hi) {
        return hi;
    }
    while hi - lo > 0.25 {
        let m = 0.5 * (lo + hi);
        if howls(m) {
            hi = m;
        } else {
            lo = m;
        }
    }
    hi
}

/// Rows 3, 3b, 4, 5: a step from −3 dB to `step_db` over the howl point at 5 s, 10 s after; the howl line
/// against the reference, the first notch's delay from its track's birth.
pub struct ReactRow {
    pub room: String,
    pub source: &'static str,
    pub step_db: f64,
    pub ref_db: f64,
    pub peak_over: f64,
    pub back_s: f64,
    pub hot_s: f64,
    pub first_notch_s: f64,
    pub caught_peak_db: f64,
    /// the bare loop's howl point and the oracle (dB re the proxy)
    pub howl_db: f64,
    pub oracle_db: f64,
    /// the line's first pass over −12 dBFS to the first overrun notch (s; NAN: none)
    pub overrun_s: f64,
}

pub fn react(room: &Room, step_db: f64, cap: bool, src_kind: &'static str, comp: bool, sets: &[(String, f32)]) -> ReactRow {
    let fs = room.fs;
    let n = (15.0 * fs) as usize;
    let src: Vec<f32> = match src_kind {
        "voice" => {
            let mut v = voice(n, fs, 5, -20.0, 0.5);
            for (a, b) in v.iter_mut().zip(noise_floor(n, 3)) {
                *a += b;
            }
            v
        }
        _ => noise_floor(n, 3),
    };
    let hp = howl_point(room, comp);
    let oracle_db = oracle(room, 6, 60.0, 18.0, 6.0, 100.0);
    // the +3 dB step, capped 0.5 dB under the oracle where +3 is beyond what six notches can hold
    let step_db = if cap { step_db.min(oracle_db - hp - 0.5).max(0.25) } else { step_db };
    let gain = move |t: f64| if t < 5.0 { hp - 3.0 } else { hp + step_db };
    // the reference: the bare loop at −3 dB (broadband RMS), or the voice's RMS
    let bare = run_loop(room, &src[..(5.0 * fs) as usize], &LoopCfg { sets, gain: &move |_| hp - 3.0, reads: &[], comp, learn_off_at: None, pedal: false });
    let ref_db = if src_kind == "voice" { -20.0 } else { rms_db(&bare.mic[(fs as usize)..]) + 3.0 };
    let run = run_loop(room, &src, &LoopCfg { sets, gain: &gain, reads: &[], comp, learn_off_at: None, pedal: true });
    let lines = line_db(&run.mic, room);
    let w = 0.02;
    let k5 = (5.0 / w) as usize;
    let thr = if src_kind == "voice" { ref_db } else { ref_db + 20.0 };
    let mut peak = f64::MIN;
    let mut last_over = 5.0;
    let mut hot = 0.0f64;
    let mut hot_run = 0.0f64;
    for (k, &l) in lines.iter().enumerate().skip(k5) {
        peak = peak.max(l);
        if l > thr {
            last_over = (k + 1) as f64 * w;
        }
        if l > -12.0 {
            hot_run += w;
            hot = hot.max(hot_run);
        } else {
            hot_run = 0.0;
        }
    }
    let first = run.events.iter().find(|e| e.t >= 5.0 && matches!(e.ev, Ev::Trial | Ev::Set | Ev::Overrun) && !e.born.is_nan()).map_or(f64::NAN, |e| e.t - e.born.max(5.0));
    let hot_at = lines.iter().enumerate().skip(k5).find(|(_, &l)| l > -12.0).map(|(k, _)| k as f64 * w);
    let overrun_s = match hot_at {
        Some(h) => run.events.iter().find(|e| matches!(e.ev, Ev::Overrun | Ev::State5) && e.t >= h - 0.25).map_or(f64::NAN, |e| (e.t - h).max(0.0)),
        None => f64::NAN,
    };
    ReactRow { room: room.spec.name(), source: src_kind, step_db, ref_db, peak_over: peak - ref_db, back_s: last_over - 5.0, hot_s: hot, first_notch_s: first, caught_peak_db: peak, howl_db: hp, oracle_db, overrun_s }
}

// ---------------------------------------------------------------------------------------------
// the command lines

fn parse_sets(args: &[String], i: &mut usize, sets: &mut Vec<(String, f32)>) -> bool {
    if args[*i] == "--set" {
        if let Some((k, v)) = args.get(*i + 1).and_then(|s| s.split_once('=')) {
            sets.push((k.to_string(), v.parse::<f32>().unwrap_or(0.0)));
        }
        *i += 1;
        true
    } else {
        false
    }
}

/// `gfx-bench loop`: the generic loop around any effect; prints the mic's level per second.
pub fn loop_main(args: &[String]) -> Result<bool, String> {
    let name = args.first().ok_or("loop <effect> --room <spec> …")?;
    let (mut room, mut source, mut gain, mut secs, mut sr, mut out, mut comp) = (None, "noise".to_string(), "0".to_string(), 20.0, 48000.0, None, false);
    let mut sets = Vec::new();
    let mut i = 1;
    while i < args.len() {
        if parse_sets(args, &mut i, &mut sets) {
        } else {
            match args[i].as_str() {
                "--room" => room = args.get(i + 1).and_then(|s| RoomSpec::parse(s)),
                "--source" => source = args.get(i + 1).cloned().unwrap_or_default(),
                "--gain" => gain = args.get(i + 1).cloned().unwrap_or_default(),
                "--secs" => secs = args.get(i + 1).and_then(|s| s.parse().ok()).unwrap_or(20.0),
                "--sr" => sr = args.get(i + 1).and_then(|s| s.parse().ok()).unwrap_or(48000.0),
                "--out" => out = args.get(i + 1).map(PathBuf::from),
                "--comp" => {
                    comp = true;
                    i -= 1;
                }
                a => return Err(format!("unknown option {a}")),
            }
            i += 1;
        }
        i += 1;
    }
    let room = Room::new(room.ok_or("--room flat|wedge|body110|body220|modal[:t60]")?, sr);
    let n = (secs * sr) as usize;
    let src = match source.as_str() {
        "noise" => noise_floor(n, 3),
        "voice" => voice(n, sr, 5, -20.0, 0.5),
        p => {
            let mut x = file_source(Path::new(p), sr)?;
            x.resize(n, 0.0);
            x
        }
    };
    let step_at: Option<(f64, f64, f64)> = gain.split_once('@').and_then(|(a, rest)| {
        let (t, b) = rest.split_once(':')?;
        Some((a.parse().ok()?, t.parse().ok()?, b.parse().ok()?))
    });
    let gain = if step_at.is_some() { "0".to_string() } else { gain };
    let (g0, g1) = gain.split_once(':').map_or_else(|| (gain.parse().unwrap_or(0.0), gain.parse().unwrap_or(0.0)), |(a, b)| (a.parse().unwrap_or(0.0), b.parse().unwrap_or(0.0)));
    let gf = move |t: f64| match step_at {
        Some((a, ts, b)) => if t < ts { a } else { b },
        None => g0 + (g1 - g0) * (t / secs).min(1.0),
    };
    let pedal = name != "none";
    if pedal && name != "gfx-suppressor" && name != "feedback-suppressor" {
        return Err("the loop's ASG reading needs gfx-suppressor; other effects: not yet".into());
    }
    let run = run_loop(&room, &src, &LoopCfg { sets: &sets, gain: &gf, reads: &[secs - 0.01], comp, learn_off_at: None, pedal });
    if let (Some(st), Some(nt)) = (run.steps.last(), run.notches.last()) {
        println!("room peaks {:?}; at the end MSG {:.2} dB with notches {:?}", room.peaks, st.1, nt);
    }
    println!("# loop {name} in {} ({} peaks within 3 dB of the top), gain {gain} dB, {secs} s\n", room.spec.name(), room.near_top());
    println!("| s | gain dB | mic dBFS RMS | line dBFS |\n|---|---|---|---|");
    let lines = line_db(&run.mic, &room);
    for s in 0..secs as usize {
        let a = s * sr as usize;
        let b = ((s + 1) * sr as usize).min(run.mic.len());
        let lmax = lines[(s * 50).min(lines.len())..((s + 1) * 50).min(lines.len())].iter().cloned().fold(f64::MIN, f64::max);
        println!("| {s} | {:.1} | {:.1} | {:.1} |", gf(s as f64), rms_db(&run.mic[a..b]), lmax);
    }
    if let Some(st) = run.stats {
        println!("\n{st:?}");
    }
    if std::env::var("SUP_EVENTS").is_ok() {
        for e in &run.events {
            println!("{:8.3} {:?} {:.1} Hz {:.0} dB (born {:.3})", e.t, e.ev, e.hz, e.cut, e.born);
        }
    }
    if let Some(o) = out {
        wav::write(&o, &wav::Audio { sample_rate: sr as u32, channels: vec![run.mic] }).map_err(|e| e.to_string())?;
    }
    Ok(true)
}

/// `gfx-bench suppressor gate | open`.
pub fn main(args: &[String]) -> Result<bool, String> {
    match args.first().map(String::as_str) {
        Some("gate") => gate(&args[1..]),
        Some("open") => open(&args[1..]),
        _ => Err("suppressor gate [--rows …] | suppressor open <wav>…".into()),
    }
}

fn open(args: &[String]) -> Result<bool, String> {
    let mut files = Vec::new();
    let mut sets = Vec::new();
    let mut minutes = 20.0;
    let mut i = 0;
    while i < args.len() {
        if parse_sets(args, &mut i, &mut sets) {
        } else if args[i] == "--minutes" {
            minutes = args.get(i + 1).and_then(|s| s.parse().ok()).unwrap_or(20.0);
            i += 1;
        } else {
            files.push(PathBuf::from(&args[i]));
        }
        i += 1;
    }
    let fs = 48000.0;
    let parts: Result<Vec<_>, _> = files.iter().map(|p| file_source(p, fs)).collect();
    let x = looped(&parts?, (minutes * 60.0 * fs) as usize, -20.0, 9);
    let st = open_loop(&x, fs, &sets);
    let row = OpenRow { class: "files".into(), sens: 50.0, minutes, st };
    println!("trials {:.1} / min, confirmed {:.2} % ({} in all), {:.2} s / min under a trial or provisional notch; {:?}", row.trials_pm(), 100.0 * row.conf_share(), row.st.confirmed(), row.under_spm(), row.st);
    Ok(row.st.confirmed() == 0)
}

fn guitar_dis() -> Vec<PathBuf> {
    let d = dirs_home().join("golem/library/di-refs/guitar");
    ["clean", "crunch", "djent", "funk", "high-gain", "lead-clean", "lead"].iter().map(|n| d.join(format!("{n}.wav"))).collect()
}

fn dirs_home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into()))
}

fn gate(args: &[String]) -> Result<bool, String> {
    let mut rows: Vec<String> = ["0", "1", "1b", "2", "3", "3b", "4", "5"].iter().map(|s| s.to_string()).collect();
    let mut minutes = 20.0;
    let mut fs = 48000.0;
    let mut step_s = 20.0;
    let mut voice_files: Vec<PathBuf> = Vec::new();
    let mut bass_files: Vec<PathBuf> = Vec::new();
    let mut classes: Vec<String> = ["voice", "tones", "guitar", "bass"].iter().map(|s| s.to_string()).collect();
    let mut i = 0;
    while i < args.len() {
        let v = args.get(i + 1).cloned().unwrap_or_default();
        match args[i].as_str() {
            "--rows" => rows = v.split(',').map(String::from).collect(),
            "--minutes" => minutes = v.parse().unwrap_or(20.0),
            "--sr" => fs = v.parse().unwrap_or(48000.0),
            "--step-s" => step_s = v.parse().unwrap_or(20.0),
            "--voice" => voice_files.push(PathBuf::from(v)),
            "--bass" => bass_files.push(PathBuf::from(v)),
            "--classes" => classes = v.split(',').map(String::from).collect(),
            a => return Err(format!("unknown option {a}")),
        }
        i += 2;
    }
    let mut ok = true;
    let n = (minutes * 60.0 * fs) as usize;
    println!("# gfx-suppressor gate (README §3.8), {fs} Hz\n");
    if rows.iter().any(|r| r == "0" || r == "1" || r == "1b") {
        println!("## Rows 0 / 1 / 1b: open loop, Music, {minutes} min per class over a −60 dBFS floor\n");
        if voice_files.is_empty() {
            println!("Voice: synthetic (jitter 0.3 %, half straight notes) — **pending Raph's takes** (`--voice <wav>`).\n");
        }
        println!("| Row | Class | sens | trials / min (≤ 6) | confirmed share (≤ 1 %) | confirmed (0) | s / min under trial or prov. | Result |\n|---|---|---|---|---|---|---|---|");
        let mut jobs: Vec<(String, Vec<f32>)> = Vec::new();
        let mk_voice = || -> Result<Vec<f32>, String> {
            if voice_files.is_empty() {
                let mut v = voice(n, fs, 21, -20.0, 0.5);
                for (a, b) in v.iter_mut().zip(noise_floor(n, 22)) {
                    *a += b;
                }
                Ok(v)
            } else {
                let parts: Result<Vec<_>, _> = voice_files.iter().map(|p| file_source(p, fs)).collect();
                Ok(looped(&parts?, n, -20.0, 23))
            }
        };
        if rows.iter().any(|r| r == "0" || r == "1") {
            for c in &classes {
                let x = match c.as_str() {
                    "voice" => mk_voice()?,
                    "tones" => {
                        let mut v = tones(n, fs, 31);
                        for (a, b) in v.iter_mut().zip(noise_floor(n, 32)) {
                            *a += b;
                        }
                        v
                    }
                    "guitar" => {
                        let parts: Result<Vec<_>, _> = guitar_dis().iter().map(|p| file_source(p, fs)).collect();
                        looped(&parts?, n, -20.0, 33)
                    }
                    "bass" => {
                        if bass_files.is_empty() {
                            println!("| 0 / 1 | bass | — | — | — | — | — | skipped (`--bass <wav>`: golem's bass DIs are FLAC) |");
                            continue;
                        }
                        let parts: Result<Vec<_>, _> = bass_files.iter().map(|p| file_source(p, fs)).collect();
                        looped(&parts?, n, -20.0, 34)
                    }
                    _ => continue,
                };
                jobs.push((c.clone(), x));
            }
        }
        if rows.iter().any(|r| r == "1b") {
            let mut v = mk_voice()?;
            let org = organ(n, fs, 41);
            let gparts: Result<Vec<_>, _> = guitar_dis().iter().map(|p| file_source(p, fs)).collect();
            let gl = looped(&gparts?, n, -35.0, 42);
            let bl = if bass_files.is_empty() {
                vec![0.0; n]
            } else {
                let bparts: Result<Vec<_>, _> = bass_files.iter().map(|p| file_source(p, fs)).collect();
                looped(&bparts?, n, -35.0, 43)
            };
            let og = 10f64.powf((-35.0 - rms_db(&org)) / 20.0) as f32;
            for j in 0..n {
                v[j] += og * org[j] + gl[j] + bl[j];
            }
            jobs.push(("bleed (1b)".into(), v));
        }
        let results: Vec<(String, f32, Stats)> = std::thread::scope(|sc| {
            let hs: Vec<_> = jobs
                .iter()
                .flat_map(|(c, x)| [50.0f32, 70.0].map(|s| (c.clone(), s, x)))
                .map(|(c, s, x)| sc.spawn(move || (c, s, open_loop(x, fs, &sets_of(&[("content", 0.0), ("sens", s)])))))
                .collect();
            hs.into_iter().map(|h| h.join().expect("thread")).collect()
        });
        for (c, s, st) in results {
            let row = OpenRow { class: c.clone(), sens: s, minutes, st };
            let tones_cls = c == "tones";
            let p0 = row.trials_pm() <= 6.0 && row.conf_share() <= 0.01;
            let p1 = row.st.confirmed() == 0 && row.under_spm() <= if tones_cls { 2.0 } else { 0.5 };
            let r = if c.starts_with("bleed") { "1b" } else { "0 / 1" };
            println!(
                "| {r} | {c} | {s:.0} | {:.1} | {:.2} % | {} | {:.2} | row 0 {}, row 1 {} |",
                row.trials_pm(),
                100.0 * row.conf_share(),
                row.st.confirmed(),
                row.under_spm(),
                pass(p0),
                pass(p1)
            );
            if c == "voice" || c.starts_with("bleed") {
                ok &= p0 && p1;
            }
            if std::env::var("SUP_DEBUG").is_ok() {
                eprintln!("{c} {s}: {:?}", row.st);
            }
        }
        println!();
    }
    let rooms: Vec<RoomSpec> = [("flat", 0.3), ("flat", 0.6), ("flat", 1.2), ("wedge", 0.3), ("wedge", 0.6), ("wedge", 1.2), ("modal", 0.6)]
        .iter()
        .map(|(c, t)| RoomSpec::parse(&format!("{c}:{t}")).expect("room"))
        .collect();
    if rows.iter().any(|r| r == "2" || r == "4") {
        let comp_rows = rows.iter().any(|r| r == "4");
        println!("## Row 2: added stable gain vs the oracle ({step_s} s per 0.5 dB step; six notches, 60 ¢, 18 dB)\n");
        println!("| Room | Policy | ASG dB | Oracle dB | ASG − oracle | lowest MSG | Pass |\n|---|---|---|---|---|---|---|");
        let mut jobs = Vec::new();
        for spec in &rooms {
            for pol in ["Speech", "Learn", "Music"] {
                jobs.push((*spec, pol, false));
            }
            if comp_rows {
                jobs.push((*spec, "Speech", true));
                jobs.push((*spec, "Music", true));
            }
        }
        let res: Vec<(bool, AsgRow)> = std::thread::scope(|sc| {
            let hs: Vec<_> = jobs
                .chunks(jobs.len().div_ceil(8).max(1))
                .map(|ch| {
                    let ch = ch.to_vec();
                    sc.spawn(move || ch.into_iter().map(|(spec, pol, comp)| (comp, asg(&Room::new(spec, fs), pol, step_s, comp, 24))).collect::<Vec<_>>())
                })
                .collect();
            hs.into_iter().flat_map(|h| h.join().expect("thread")).collect()
        });
        let mut base: Vec<(String, &str, f64)> = Vec::new();
        for (comp, r) in &res {
            let tol = if r.policy == "Music" { 2.0 } else { 1.0 };
            let p = r.asg >= r.oracle - tol && r.min_msg >= -1e-6;
            if !comp {
                base.push((r.room.clone(), r.policy, r.asg));
                if r.policy != "Music" {
                    ok &= p;
                }
            }
            let label = if *comp { format!("{} + comp (row 4)", r.policy) } else { r.policy.to_string() };
            let extra = if *comp {
                let b = base.iter().find(|(rm, pl, _)| rm == &r.room && *pl == r.policy).map(|x| x.2).unwrap_or(f64::NAN);
                format!("{} (vs {:.1} without: within 1 dB {})", pass((r.asg - b).abs() <= 1.0), b, pass((r.asg - b).abs() <= 1.0))
            } else {
                pass(p).to_string()
            };
            println!("| {} | {} | {:.1} | {:.1} | {:+.1} | {:.1} | {} |", r.room, label, r.asg, r.oracle, r.asg - r.oracle, r.min_msg, extra);
        }
        println!();
    }
    if rows.iter().any(|r| r == "3" || r == "3b" || r == "4" || r == "5") {
        println!("## Rows 3 / 3b / 4 / 5: reaction (step from 3 dB under the howl point at 5 s, 10 s after)\n");
        println!("The howl point is the bare loop's (bisection, 0.25 dB; it lies 0.5 – 2.5 dB over the MSG proxy max |H|: the phase must turn to 0 at a peak). Three runs per room: **timing**, +3 dB over the howl point, judged on the first notch's delay from its track's birth (≤ 0.3 s; low grid 0.6 s), the line reported; **control**, the +3 dB step capped 0.5 dB under the oracle (six ideal notches) where +3 dB is beyond it, judged on the line (≤ the noise-driven level + 20 dB; under a voice ≤ its RMS); **overrun**, +6 dB, beyond the oracle in every room here, judged on the overrun notch (`state` 5) within 0.5 s of the line passing −12 dBFS.\n");
        println!("| Row | Room | Policy | Source | Run | Step dB | howl point / oracle dB | line over ref dB | first notch after birth s | overrun after −12 dBFS s | Pass |\n|---|---|---|---|---|---|---|---|---|---|---|");
        #[derive(Clone, Copy, PartialEq)]
        enum Run {
            Timing,
            Control,
            Overrun,
        }
        let mut jobs: Vec<(&str, RoomSpec, Run, &'static str, bool, &'static str)> = Vec::new();
        let main_rooms = [rooms[1], rooms[4], rooms[6]];
        for pol in ["Music", "Speech"] {
            if rows.iter().any(|r| r == "3") {
                for r in main_rooms {
                    for run in [Run::Timing, Run::Control, Run::Overrun] {
                        jobs.push(("3", r, run, "noise", false, pol));
                    }
                }
            }
            if rows.iter().any(|r| r == "3b") {
                for r in main_rooms {
                    jobs.push(("3b", r, Run::Timing, "voice", false, pol));
                    jobs.push(("3b", r, Run::Control, "voice", false, pol));
                }
            }
            if rows.iter().any(|r| r == "4") {
                for r in main_rooms {
                    jobs.push(("4", r, Run::Timing, "noise", true, pol));
                    jobs.push(("4", r, Run::Control, "noise", true, pol));
                }
            }
            if rows.iter().any(|r| r == "5") {
                for f in ["body110", "body220"] {
                    let r = RoomSpec::parse(&format!("{f}:0.6")).expect("room");
                    for run in [Run::Timing, Run::Control, Run::Overrun] {
                        jobs.push(("5", r, run, "noise", false, pol));
                    }
                }
            }
        }
        let res: Vec<(&str, Run, &str, bool, ReactRow)> = std::thread::scope(|sc| {
            let hs: Vec<_> = jobs
                .chunks(jobs.len().div_ceil(10).max(1))
                .map(|ch| {
                    let ch = ch.to_vec();
                    sc.spawn(move || {
                        ch.into_iter()
                            .map(|(row, spec, run, src, comp, pol)| {
                                let sets = sets_of(&[("content", if pol == "Speech" { 1.0 } else { 0.0 })]);
                                let step = if run == Run::Overrun { 6.0 } else { 3.0 };
                                (row, run, pol, comp, react(&Room::new(spec, fs), step, run == Run::Control, src, comp, &sets))
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            hs.into_iter().flat_map(|h| h.join().expect("thread")).collect()
        });
        for (row, run, pol, comp, r) in res {
            let limit_first = if row == "5" { 0.6 } else { 0.3 };
            let (name, p) = match run {
                // 3b is judged on the line under the voice (its own criterion), the others on the delay
                Run::Timing if r.source == "voice" => ("timing", r.peak_over <= 0.0),
                Run::Timing => ("timing", r.first_notch_s <= limit_first),
                Run::Control => ("control", if r.source == "voice" { r.peak_over <= 0.0 } else { r.peak_over <= 20.0 }),
                // the line never passed −12 dBFS: nothing to warn about
                Run::Overrun => ("overrun", r.overrun_s <= 0.5 || r.hot_s == 0.0),
            };
            let beyond = r.howl_db + r.step_db > r.oracle_db && run != Run::Overrun;
            let verdict = if beyond && r.source == "voice" { format!("n/a (beyond the oracle; {})", pass(p)) } else { pass(p).to_string() };
            let polname = if comp { format!("{pol} + comp") } else { pol.to_string() };
            println!(
                "| {row} | {} | {polname} | {} | {name} | +{:.2} | {:.2} / {:.1} | {:+.1} | {:.3} | {:.2} | {} |",
                r.room,
                r.source,
                r.step_db,
                r.howl_db,
                r.oracle_db,
                r.peak_over,
                r.first_notch_s,
                r.overrun_s,
                verdict
            );
        }
        println!();
    }
    Ok(ok)
}
