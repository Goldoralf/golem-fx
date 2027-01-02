// SPDX-License-Identifier: GPL-3.0-or-later
//! The detector (README §2.2 – §2.3): an STFT grid on a decimated copy of the input, its peaks, their
//! tracks and the features that make a track a suspect.
//!
//! - Two grids. **Main**: the analysis stream (44.1 / 48 kHz family), N 3,072, hop 384 (8 ms), floor over
//!   ±½ octave with k ± 3 excluded, PNPR neighbours k ± 4 … 8, candidates from 280 Hz up. **Low**: the
//!   stream decimated by 4 again, N 1,536, hop 192 (16 ms), floor over ±1 octave with k ± 2 excluded,
//!   PNPR neighbours k ± 3 … 6, candidates 60 – 280 Hz.
//! - Levels in dBFS for a sine (the window's sum), the local floor F_k is the median of the dB spectrum
//!   over the floor span, R = L − F.
//! - Frequency: the phase vocoder across the hop; a track's frequency is the median of its last four.
//! - Every threshold is in dB / s and seconds (the per-frame figures of the README are the main grid's).
//!
//! The FFT is realfft's (one transform per hop: a 3,072-point real FFT every 8 ms, a few µs). Allocates
//! in [`Grid::new`] only.

use realfft::num_complex::Complex;
use realfft::{RealFftPlanner, RealToComplex};
use std::sync::Arc;

/// Frames kept per track (~0.4 s on the main grid).
pub const HIST: usize = 48;
pub const MAX_TRACKS: usize = 32;
pub const MAX_CANDS: usize = 96;
pub const MAX_PEAKS: usize = 256;
/// Frames a track must have before its features are read (IPMP 8 / 8).
pub const AGE: usize = 8;
/// The boundary between the grids (Hz): a candidate at or above it belongs to the main one.
pub const SPLIT_HZ: f32 = 280.0;

/// A grid's geometry.
#[derive(Clone, Copy, Debug)]
pub struct GridCfg {
    pub n: usize,
    pub hop: usize,
    /// the grid's sample rate (Hz)
    pub fs: f32,
    /// floor: bins excluded each side of the peak
    pub excl: usize,
    /// floor: span ratio (√2 = ±½ octave, 2 = ±1 octave)
    pub span: f32,
    /// PNPR neighbours k ± lo … k ± hi
    pub pn_lo: usize,
    pub pn_hi: usize,
    /// candidate band (Hz)
    pub f_lo: f32,
    pub f_hi: f32,
}

impl GridCfg {
    pub fn main(fa: f32) -> Self {
        Self { n: 3072, hop: 384, fs: fa, excl: 3, span: std::f32::consts::SQRT_2, pn_lo: 4, pn_hi: 8, f_lo: SPLIT_HZ, f_hi: 16000.0 }
    }
    pub fn low(fa: f32) -> Self {
        Self { n: 1536, hop: 192, fs: fa / 4.0, excl: 2, span: 2.0, pn_lo: 3, pn_hi: 6, f_lo: 55.0, f_hi: SPLIT_HZ }
    }
    pub fn bin_hz(&self) -> f32 {
        self.fs / self.n as f32
    }
    /// One frame (s).
    pub fn dt(&self) -> f64 {
        self.hop as f64 / self.fs as f64
    }
}

/// A peak of this frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct Cand {
    pub k: usize,
    pub f: f32,
    pub l: f32,
    pub fl: f32,
}

/// A peak followed over frames.
#[derive(Clone, Copy, Debug)]
pub struct Track {
    pub alive: bool,
    pub seen: bool,
    pub miss: u32,
    /// frames stored (≤ HIST) and the ring's next write position
    pub n: usize,
    head: usize,
    f: [f32; HIST],
    l: [f32; HIST],
    fl: [f32; HIST],
    t: [f64; HIST],
    pub born_t: f64,
    /// the broadband onset it was born with (NEG_INFINITY: none)
    pub onset_t: f64,
    /// when its continued growth started (NAN: not growing)
    pub grow_t: f64,
    /// when it went over −12 dBFS, steady (NAN: not there)
    pub hot_t: f64,
}

impl Default for Track {
    fn default() -> Self {
        Self {
            alive: false,
            seen: false,
            miss: 0,
            n: 0,
            head: 0,
            f: [0.0; HIST],
            l: [0.0; HIST],
            fl: [0.0; HIST],
            t: [0.0; HIST],
            born_t: 0.0,
            onset_t: f64::NEG_INFINITY,
            grow_t: f64::NAN,
            hot_t: f64::NAN,
        }
    }
}

impl Track {
    #[inline]
    fn idx(&self, j: usize) -> usize {
        (self.head + HIST - 1 - j) % HIST
    }
    /// The j-th most recent frame's frequency, level, floor and time.
    #[inline]
    pub fn f(&self, j: usize) -> f32 {
        self.f[self.idx(j)]
    }
    #[inline]
    pub fn l(&self, j: usize) -> f32 {
        self.l[self.idx(j)]
    }
    #[inline]
    pub fn fl(&self, j: usize) -> f32 {
        self.fl[self.idx(j)]
    }
    #[inline]
    pub fn r(&self, j: usize) -> f32 {
        self.l(j) - self.fl(j)
    }
    #[inline]
    pub fn t(&self, j: usize) -> f64 {
        self.t[self.idx(j)]
    }
    fn push(&mut self, c: &Cand, t: f64) {
        self.f[self.head] = c.f;
        self.l[self.head] = c.l;
        self.fl[self.head] = c.fl;
        self.t[self.head] = t;
        self.head = (self.head + 1) % HIST;
        self.n = (self.n + 1).min(HIST);
    }
    /// The notch centre: the median of the last four frequencies.
    pub fn centre(&self) -> f32 {
        let m = self.n.min(4);
        let mut v = [0.0f32; 4];
        for (j, x) in v.iter_mut().enumerate().take(m) {
            *x = self.f(j);
        }
        let s = &mut v[..m];
        s.sort_by(|a, b| a.total_cmp(b));
        if m == 0 {
            0.0
        } else if m % 2 == 1 {
            s[m / 2]
        } else {
            0.5 * (s[m / 2 - 1] + s[m / 2])
        }
    }
    /// Least-squares slope (per second) of R over frames [j0, j0 + m) counted back from the newest.
    pub fn slope_r(&self, j0: usize, m: usize) -> f32 {
        slope_by(m, |j| (self.t(j0 + j), self.r(j0 + j)))
    }
    pub fn slope_l(&self, j0: usize, m: usize) -> f32 {
        slope_by(m, |j| (self.t(j0 + j), self.l(j0 + j)))
    }
    /// Standard deviation of the frequency over the last m frames (Hz).
    pub fn f_std(&self, m: usize) -> f32 {
        let m = m.min(self.n);
        if m < 2 {
            return f32::INFINITY;
        }
        let mean = (0..m).map(|j| self.f(j) as f64).sum::<f64>() / m as f64;
        ((0..m).map(|j| (self.f(j) as f64 - mean).powi(2)).sum::<f64>() / m as f64).sqrt() as f32
    }
}

/// Least-squares slope of m points (t, v), in v per t.
pub fn slope_by(m: usize, mut p: impl FnMut(usize) -> (f64, f32)) -> f32 {
    if m < 2 {
        return 0.0;
    }
    let (mut st, mut sv, mut stt, mut stv) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let t0 = p(0).0;
    for j in 0..m {
        let (t, v) = p(j);
        let t = t - t0;
        let v = v as f64;
        st += t;
        sv += v;
        stt += t * t;
        stv += t * v;
    }
    let n = m as f64;
    let den = n * stt - st * st;
    if den.abs() < 1e-15 {
        0.0
    } else {
        ((n * stv - st * sv) / den) as f32
    }
}

/// A suspect of this frame, for the policy.
#[derive(Clone, Copy, Debug, Default)]
pub struct Suspect {
    pub track: usize,
    pub f: f32,
    pub l: f32,
    pub r: f32,
    pub fl: f32,
    /// slope of R over its last six frames (dB / s): the trial's s0
    pub s0: f32,
    /// came in as loud and steady (a howl at the PA's limit)
    pub loud: bool,
    /// a line over −12 dBFS for 250 ms, steady and not falling (overrun)
    pub hot: bool,
    /// passed the tests (false: only `hot`)
    pub suspect: bool,
}

/// The thresholds of one frame (README §2.3, `sens` applied).
#[derive(Clone, Copy, Debug)]
pub struct Thresh {
    pub pnpr_db: f32,
    pub fast_db_s: f32,
    pub slow_db_s: f32,
    pub floor_db: f32,
    pub lowest: f32,
    pub highest: f32,
    /// run the harmonic comb (Music)
    pub comb: bool,
}

impl Thresh {
    /// `sens` 0 – 100 %: ±6 dB around the 50 % values (PNPR 15 ± 4 dB, fast growth 50 dB / s × 2^(∓1),
    /// floor ∓6 dB).
    pub fn new(sens: f32, floor_db: f32, lowest: f32, highest: f32, comb: bool) -> Self {
        let s = ((sens - 50.0) / 50.0).clamp(-1.0, 1.0);
        Self {
            pnpr_db: 15.0 - 4.0 * s,
            fast_db_s: 50.0 * 2f32.powf(-s),
            slow_db_s: 6.0,
            floor_db: floor_db - 6.0 * s,
            lowest,
            highest,
            comb,
        }
    }
}

/// Counters for the bench (README §8.1).
#[derive(Clone, Copy, Debug, Default)]
pub struct GridStats {
    pub frames: u64,
    pub cands: u64,
    pub comb_vetoes: u64,
    /// suspect frames by the test that made them (fast, slow, loud)
    pub s_fast: u64,
    pub s_slow: u64,
    pub s_loud: u64,
}

pub struct Grid {
    pub cfg: GridCfg,
    ring: Vec<f32>,
    pos: usize,
    filled: usize,
    since: usize,
    win: Vec<f32>,
    norm_db: f32,
    fft: Arc<dyn RealToComplex<f32>>,
    inbuf: Vec<f32>,
    spec: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    pub ldb: Vec<f32>,
    phase: Vec<f32>,
    prev_phase: Vec<f32>,
    has_prev: bool,
    tmp: Vec<f32>,
    pub cands: Vec<Cand>,
    /// every local maximum over ±1 bin above the floor (the comb's "current peaks")
    pub peaks: Vec<(f32, f32)>,
    pub tracks: [Track; MAX_TRACKS],
    pub suspects: Vec<Suspect>,
    /// time of this grid's last frame (s, the frame's end)
    pub t: f64,
    pub stats: GridStats,
}

impl Grid {
    pub fn new(cfg: GridCfg) -> Self {
        let n = cfg.n;
        let mut planner = RealFftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(n);
        let win: Vec<f32> = (0..n).map(|i| (0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / n as f64).cos()) as f32).collect();
        let wsum: f64 = win.iter().map(|&w| w as f64).sum();
        let nb = n / 2 + 1;
        let scratch = fft.make_scratch_vec();
        Self {
            cfg,
            ring: vec![0.0; n],
            pos: 0,
            filled: 0,
            since: 0,
            norm_db: (20.0 * (wsum / 2.0).log10()) as f32,
            win,
            fft,
            inbuf: vec![0.0; n],
            spec: vec![Complex::new(0.0, 0.0); nb],
            scratch,
            ldb: vec![-200.0; nb],
            phase: vec![0.0; nb],
            prev_phase: vec![0.0; nb],
            has_prev: false,
            tmp: vec![0.0; nb],
            cands: Vec::with_capacity(MAX_CANDS),
            peaks: Vec::with_capacity(MAX_PEAKS),
            tracks: [Track::default(); MAX_TRACKS],
            suspects: Vec::with_capacity(MAX_TRACKS),
            t: 0.0,
            stats: GridStats::default(),
        }
    }

    pub fn reset(&mut self) {
        self.ring.iter_mut().for_each(|x| *x = 0.0);
        self.pos = 0;
        self.filled = 0;
        self.since = 0;
        self.ldb.iter_mut().for_each(|x| *x = -200.0);
        self.has_prev = false;
        self.cands.clear();
        self.tracks = [Track::default(); MAX_TRACKS];
        self.suspects.clear();
        self.t = 0.0;
        self.stats = GridStats::default();
    }

    /// Forgets the tracks (Clear): their features start again.
    pub fn clear_tracks(&mut self) {
        self.tracks = [Track::default(); MAX_TRACKS];
        self.suspects.clear();
    }

    /// One sample into the window only (dormant bypass): no frame is due; [`Grid::rewake`] then
    /// analyses this history at once.
    #[inline]
    pub fn feed(&mut self, x: f32) {
        self.ring[self.pos] = x;
        self.pos = if self.pos + 1 == self.cfg.n { 0 } else { self.pos + 1 };
        self.filled = (self.filled + 1).min(self.cfg.n);
    }

    /// After a dormant bypass: the window (fed meanwhile) is kept, what was read from frames is
    /// forgotten (spectra, candidates, tracks), and a frame is due at the next sample.
    pub fn rewake(&mut self) {
        self.since = self.cfg.hop - 1;
        self.ldb.iter_mut().for_each(|x| *x = -200.0);
        self.has_prev = false;
        self.cands.clear();
        self.tracks = [Track::default(); MAX_TRACKS];
        self.suspects.clear();
    }

    /// One sample of the grid's stream; true when a frame is due (call [`Grid::frame`]).
    #[inline]
    pub fn push(&mut self, x: f32) -> bool {
        self.ring[self.pos] = x;
        self.pos = (self.pos + 1) % self.cfg.n;
        self.filled = (self.filled + 1).min(self.cfg.n);
        self.since += 1;
        if self.since >= self.cfg.hop {
            self.since = 0;
            self.filled == self.cfg.n
        } else {
            false
        }
    }

    /// The local floor at bin k (dB): the median over the floor span, k ± excl left out.
    pub fn floor_at(&mut self, k: usize) -> f32 {
        let nb = self.ldb.len();
        let lo = ((k as f32 / self.cfg.span).floor() as usize).max(1);
        let hi = ((k as f32 * self.cfg.span).ceil() as usize).min(nb - 1);
        let mut m = 0;
        for j in lo..=hi {
            if j + self.cfg.excl < k || j > k + self.cfg.excl {
                self.tmp[m] = self.ldb[j];
                m += 1;
            }
        }
        if m == 0 {
            return -200.0;
        }
        let mid = m / 2;
        let (_, v, _) = self.tmp[..m].select_nth_unstable_by(mid, |a, b| a.total_cmp(b));
        *v
    }

    /// R and the floor at a notch's frequency: the largest of the three bins around it, minus the local
    /// floor (the trial's reading, README §2.4). None outside the grid.
    pub fn read(&mut self, hz: f32) -> Option<(f32, f32)> {
        self.read_co(hz).map(|(r, fl, _)| (r, fl))
    }

    /// As [`Grid::read`], plus the co-partial level (dB): the power over the floor span with k ± excl + 1
    /// left out, the other partials near the notch, which a notch in a loop does not move and a source's
    /// note change does (review, candidate A).
    pub fn read_co(&mut self, hz: f32) -> Option<(f32, f32, f32)> {
        let k0 = (hz / self.cfg.bin_hz()).round() as usize;
        if k0 < 3 || k0 + 3 >= self.ldb.len() || !self.has_prev {
            return None;
        }
        let l = self.ldb[k0 - 1].max(self.ldb[k0]).max(self.ldb[k0 + 1]);
        let fl = self.floor_at(k0);
        let nb = self.ldb.len();
        let lo = ((k0 as f32 / self.cfg.span).floor() as usize).max(1);
        let hi = ((k0 as f32 * self.cfg.span).ceil() as usize).min(nb - 1);
        let ex = self.cfg.excl + 1;
        let mut p = 1e-30f64;
        for j in lo..=hi {
            if j + ex < k0 || j > k0 + ex {
                p += 10f64.powf(self.ldb[j] as f64 / 10.0);
            }
        }
        Some((l - fl, fl, (10.0 * p.log10()) as f32))
    }

    /// Whether `hz` is this grid's to read.
    pub fn owns(&self, hz: f32) -> bool {
        hz >= self.cfg.f_lo && hz < self.cfg.f_hi.min(0.45 * self.cfg.fs)
    }

    /// The frame: spectrum, candidates, tracks, features. `t` is the frame's time (s), `onset_t` the last
    /// broadband onset (s).
    pub fn frame(&mut self, t: f64, onset_t: f64, th: &Thresh) {
        let n = self.cfg.n;
        self.t = t;
        self.stats.frames += 1;
        // the frame in time order, windowed
        for i in 0..n {
            self.inbuf[i] = self.ring[(self.pos + i) % n] * self.win[i];
        }
        let _ = self.fft.process_with_scratch(&mut self.inbuf, &mut self.spec, &mut self.scratch);
        let nb = self.spec.len();
        for k in 0..nb {
            let c = self.spec[k];
            let p = c.re * c.re + c.im * c.im;
            self.ldb[k] = 10.0 * (p + 1e-30).log10() - self.norm_db;
            self.phase[k] = c.im.atan2(c.re);
        }
        let bin = self.cfg.bin_hz();
        let hop = self.cfg.hop as f32;
        let nf = n as f32;
        // candidates
        self.cands.clear();
        let f_lo = self.cfg.f_lo.max(th.lowest);
        let f_hi = self.cfg.f_hi.min(th.highest).min(0.45 * self.cfg.fs);
        let k_lo = ((f_lo / bin).floor() as usize).max(self.cfg.pn_hi + 1).max(3);
        let k_hi = ((f_hi / bin).ceil() as usize).min(nb - self.cfg.pn_hi - 2);
        let mut k = k_lo;
        while k <= k_hi && self.cands.len() < MAX_CANDS {
            let l = self.ldb[k];
            if l >= th.floor_db && l > self.ldb[k - 1] && l >= self.ldb[k + 1] && l > self.ldb[k - 2] && l >= self.ldb[k + 2] {
                // PNPR: L over the power mean of k ± pn_lo … pn_hi
                let mut s = 0.0f64;
                let mut c = 0;
                for d in self.cfg.pn_lo..=self.cfg.pn_hi {
                    s += 10f64.powf(self.ldb[k - d] as f64 / 10.0) + 10f64.powf(self.ldb[k + d] as f64 / 10.0);
                    c += 2;
                }
                let pnpr = l - (10.0 * (s / c as f64).log10()) as f32;
                if pnpr >= th.pnpr_db {
                    let f = if self.has_prev {
                        let expect = 2.0 * std::f32::consts::PI * k as f32 * hop / nf;
                        let d = wrap(self.phase[k] - self.prev_phase[k] - expect);
                        (k as f32 + d * nf / (2.0 * std::f32::consts::PI * hop)) * bin
                    } else {
                        k as f32 * bin
                    };
                    let fl = self.floor_at(k);
                    if f >= f_lo && f < f_hi {
                        self.cands.push(Cand { k, f, l, fl });
                    }
                    k += 2;
                    continue;
                }
            }
            k += 1;
        }
        self.stats.cands += self.cands.len() as u64;
        // the comb's peaks: every local maximum over ±1 bin above the floor, 60 Hz – 8 kHz
        self.peaks.clear();
        if th.comb {
            let pk_lo = ((60.0 / bin) as usize).max(2);
            let pk_hi = ((8000.0f32.min(0.45 * self.cfg.fs) / bin) as usize).min(nb - 2);
            for k in pk_lo..pk_hi {
                let l = self.ldb[k];
                if l >= th.floor_db && l > self.ldb[k - 1] && l >= self.ldb[k + 1] && self.peaks.len() < MAX_PEAKS {
                    let f = if self.has_prev {
                        let expect = 2.0 * std::f32::consts::PI * k as f32 * hop / nf;
                        let d = wrap(self.phase[k] - self.prev_phase[k] - expect);
                        (k as f32 + d * nf / (2.0 * std::f32::consts::PI * hop)) * bin
                    } else {
                        k as f32 * bin
                    };
                    self.peaks.push((f, l));
                }
            }
        }
        // tracks
        for tr in self.tracks.iter_mut() {
            tr.seen = false;
        }
        for ci in 0..self.cands.len() {
            let c = self.cands[ci];
            let mut best: Option<(usize, f32)> = None;
            for (ti, tr) in self.tracks.iter().enumerate() {
                if !tr.alive || tr.seen {
                    continue;
                }
                let d = (tr.f(0) - c.f).abs();
                if d < 1.2 * bin && best.is_none_or(|(_, bd)| d < bd) {
                    best = Some((ti, d));
                }
            }
            if let Some((ti, _)) = best {
                let tr = &mut self.tracks[ti];
                tr.push(&c, t);
                tr.seen = true;
                tr.miss = 0;
            } else if let Some(ti) = self.tracks.iter().position(|tr| !tr.alive) {
                let tr = &mut self.tracks[ti];
                *tr = Track::default();
                tr.alive = true;
                tr.seen = true;
                tr.born_t = t;
                // born within ±30 ms of a broadband onset: note-born (README §2.3)
                if (t - onset_t).abs() <= 0.030 {
                    tr.onset_t = onset_t;
                }
                tr.push(&c, t);
            }
        }
        for tr in self.tracks.iter_mut() {
            if tr.alive && !tr.seen {
                tr.miss += 1;
                if tr.miss >= 3 {
                    tr.alive = false;
                }
            }
        }
        // an onset just after a track's birth marks it too
        for tr in self.tracks.iter_mut() {
            if tr.alive && tr.onset_t == f64::NEG_INFINITY && onset_t >= tr.born_t && onset_t - tr.born_t <= 0.030 {
                tr.onset_t = onset_t;
            }
        }
        // features
        self.suspects.clear();
        for ti in 0..MAX_TRACKS {
            let tr = self.tracks[ti];
            if !tr.alive || !tr.seen || tr.n < AGE {
                continue;
            }
            let f = tr.centre();
            let tol = 0.5 + 0.001 * f;
            let stable = tr.f_std(AGE) < tol;
            let l0 = tr.l(0);
            let r0 = tr.r(0);
            // the overrun line: over −12 dBFS, steady, not falling, for 250 ms
            let hot_now = stable && l0 >= -12.0 && tr.slope_l(0, AGE) >= -6.0;
            let mut tr_hot_t = tr.hot_t;
            if hot_now {
                if tr_hot_t.is_nan() {
                    tr_hot_t = t;
                }
            } else {
                tr_hot_t = f64::NAN;
            }
            let hot = hot_now && t - tr_hot_t >= 0.25;
            // the floor fell ≥ 6 dB over the test: the note ended
            let mut fl_max = f32::MIN;
            for j in 0..AGE {
                fl_max = fl_max.max(tr.fl(j));
            }
            let floor_fell = fl_max - tr.fl(0) >= 6.0;
            // fast growth: both halves of the last 8 frames; a note-born track only past its attack
            let past_attack = tr.t(AGE - 1) >= tr.onset_t + 0.040;
            let fast = past_attack && tr.slope_r(0, AGE / 2) >= th.fast_db_s && tr.slope_r(AGE / 2, AGE / 2) >= th.fast_db_s;
            // slow growth: each third of 48 frames, a stable frequency throughout
            let slow = tr.n >= HIST && tr.f_std(HIST) < tol && (0..3).all(|q| tr.slope_r(q * HIST / 3, HIST / 3) >= th.slow_db_s);
            let loud = stable && l0 >= -25.0 && r0 >= 15.0;
            let raw = stable && !floor_fell && (fast || slow || loud);
            let mut grow_t = tr.grow_t;
            if stable && (fast || slow) {
                if grow_t.is_nan() {
                    grow_t = t;
                }
            } else {
                grow_t = f64::NAN;
            }
            let mut suspect = raw;
            let expired = !grow_t.is_nan() && t - grow_t >= 0.4;
            if raw && th.comb && !expired && self.musical(tr.f(0), l0) {
                // the veto expires after 0.4 s of continued growth
                self.stats.comb_vetoes += 1;
                suspect = false;
            }
            let trm = &mut self.tracks[ti];
            trm.hot_t = tr_hot_t;
            trm.grow_t = grow_t;
            if suspect {
                self.stats.s_fast += fast as u64;
                self.stats.s_slow += slow as u64;
                self.stats.s_loud += loud as u64;
            }
            if suspect || hot {
                let s0 = tr.slope_r(0, 6.min(tr.n));
                if self.suspects.len() < MAX_TRACKS {
                    self.suspects.push(Suspect { track: ti, f, l: l0, r: r0, fl: tr.fl(0), s0, loud: loud && !fast && !slow, hot, suspect });
                }
            }
        }
        std::mem::swap(&mut self.phase, &mut self.prev_phase);
        self.has_prev = true;
    }

    /// The harmonic comb (README §2.3): musical if at least two other current peaks within 30 dB fit a
    /// common f0 ≥ 70 Hz with the candidate, p ≈ m · f0 · √(1 + B m²) within max(1.5 Hz, 0.3 %),
    /// B ∈ [0, 4·10⁻⁴] on 9 points. The lowest member with every partner ≥ 20 dB under it is a clipped
    /// howl's own harmonics: not vetoed.
    pub fn musical(&self, f: f32, l: f32) -> bool {
        for kh in 1..=16usize {
            if f / (kh as f32) < 70.0 {
                break;
            }
            for bi in 0..9 {
                let b = 4e-4 * bi as f32 / 8.0;
                let khf = kh as f32;
                let f0 = f / (khf * (1.0 + b * khf * khf).sqrt());
                let mut hits = 0;
                let mut all_low_above = true;
                for &(cf, cl) in &self.peaks {
                    if (cf - f).abs() < 1.5 * self.cfg.bin_hz() || l - cl > 30.0 {
                        continue;
                    }
                    let mut m = (cf / f0).round().max(1.0);
                    m = (cf / (f0 * (1.0 + b * m * m).sqrt())).round().max(1.0);
                    if m as usize == kh {
                        continue;
                    }
                    let pred = m * f0 * (1.0 + b * m * m).sqrt();
                    if (cf - pred).abs() < (1.5f32).max(0.003 * cf) {
                        hits += 1;
                        if !(cf > f && l - cl >= 20.0) {
                            all_low_above = false;
                        }
                    }
                }
                if kh == 1 && hits > 0 && all_low_above {
                    continue;
                }
                if hits >= 2 {
                    return true;
                }
            }
        }
        false
    }
}

#[inline]
fn wrap(x: f32) -> f32 {
    let tau = 2.0 * std::f32::consts::PI;
    x - tau * ((x + std::f32::consts::PI) / tau).floor()
}

/// Decimation by 2^stages with gfx-dsp `oversample`'s IIR half-bands (`Oversampler2x::down`).
pub struct Decim {
    stages: [gfx_dsp::oversample::Oversampler2x; 4],
    pend: [f32; 4],
    have: [bool; 4],
    n: usize,
}

impl Default for Decim {
    fn default() -> Self {
        Self { stages: Default::default(), pend: [0.0; 4], have: [false; 4], n: 0 }
    }
}

impl Decim {
    pub fn set_stages(&mut self, n: usize) {
        self.n = n.min(4);
        self.reset();
    }
    pub fn reset(&mut self) {
        for s in self.stages.iter_mut() {
            s.reset();
        }
        self.pend = [0.0; 4];
        self.have = [false; 4];
    }
    /// One input sample; Some(y) when an output sample is ready.
    #[inline]
    pub fn push(&mut self, x: f32) -> Option<f32> {
        let mut v = x;
        for s in 0..self.n {
            if !self.have[s] {
                self.pend[s] = v;
                self.have[s] = true;
                return None;
            }
            self.have[s] = false;
            v = self.stages[s].down([self.pend[s], v]);
        }
        Some(v)
    }
}
