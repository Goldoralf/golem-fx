// SPDX-License-Identifier: GPL-3.0-or-later
//! Vowels for a talking filter (design: gfx-talkbox/README.md §2.4 – 2.6, §2.8, §2.9, its review applied).
//!
//! - **Tables**: three mouths (Peterson & Barney's men, women and children; OH from Hillenbrand's /o/ moved
//!   into PB's space), twelve targets each (eleven vowels and a closed mouth), F1 – F5, B1 – B5 (Klatt's
//!   Table II bandwidths, his F4 / F5 defaults) and a gain; Klatt's Table III consonant positions; the named
//!   paths.
//! - **Interpolation** ([`lerp`], [`path_at`]): formants on the ERB-rate scale, bandwidths in log, the gain in dB.
//! - **[`CascadeTract`]**: Klatt's cascade as five TPT state-variable low-passes in f64, the bandwidth
//!   compensated for the bilinear map, (g, k) ramped linearly every sample between exact values computed on
//!   a grid by the caller, and Klatt's lip radiation as a bounded first-order shelf ([`Radiation`]).
//! - **[`tract_power`]**: the power the tract (and the talk box's driver band) passes of a driven guitar's
//!   reference spectrum, one residue per formant: the `even` law's estimate.
//!
//! `specenv::VOWELS` (five of these rows, gfx-formant's templates) stays where it is, pinned to this table by
//! a test. No allocation; the tables are `const`.

use crate::svf::tan_fast;
use std::f64::consts::PI;

/// The targets, in `v1` … `v4`'s option order.
pub const N_VOWELS: usize = 12;
pub const OO: usize = 0;
pub const UU: usize = 1;
pub const OH: usize = 2;
pub const AW: usize = 3;
pub const AH: usize = 4;
pub const UH: usize = 5;
pub const AE: usize = 6;
pub const EH: usize = 7;
pub const IH: usize = 8;
pub const EE: usize = 9;
pub const ER: usize = 10;
pub const CLOSED: usize = 11;
pub const VOWEL_NAMES: [&str; N_VOWELS] = ["OO", "UU", "OH", "AW", "AH", "UH", "AE", "EH", "IH", "EE", "ER", "Closed"];

/// `mouth`: Man · Woman · Child.
pub const MOUTHS: usize = 3;

/// F1 – F3 (Hz) per mouth and target (README §2.5; the review checked every row within 3 % of the raw PB means).
pub const F123: [[[f32; 3]; N_VOWELS]; MOUTHS] = [
    [
        [300.0, 870.0, 2240.0],
        [440.0, 1020.0, 2240.0],
        [450.0, 790.0, 2300.0],
        [570.0, 840.0, 2410.0],
        [730.0, 1090.0, 2440.0],
        [640.0, 1190.0, 2390.0],
        [660.0, 1720.0, 2410.0],
        [530.0, 1840.0, 2480.0],
        [390.0, 1990.0, 2550.0],
        [270.0, 2290.0, 3010.0],
        [490.0, 1350.0, 1690.0],
        [250.0, 800.0, 2200.0],
    ],
    [
        [370.0, 950.0, 2670.0],
        [470.0, 1160.0, 2680.0],
        [450.0, 880.0, 2710.0],
        [590.0, 920.0, 2710.0],
        [850.0, 1220.0, 2810.0],
        [760.0, 1400.0, 2780.0],
        [860.0, 2050.0, 2850.0],
        [610.0, 2330.0, 2990.0],
        [430.0, 2480.0, 3070.0],
        [310.0, 2790.0, 3310.0],
        [500.0, 1640.0, 1960.0],
        [265.0, 890.0, 2550.0],
    ],
    [
        [430.0, 1170.0, 3260.0],
        [560.0, 1410.0, 3310.0],
        [540.0, 990.0, 3290.0],
        [680.0, 1060.0, 3180.0],
        [1030.0, 1370.0, 3170.0],
        [850.0, 1590.0, 3360.0],
        [1010.0, 2320.0, 3320.0],
        [690.0, 2610.0, 3570.0],
        [530.0, 2730.0, 3600.0],
        [370.0, 3200.0, 3730.0],
        [560.0, 1820.0, 2160.0],
        [310.0, 1055.0, 3070.0],
    ],
];

/// B1 – B3 (Hz) per target, every mouth (Klatt's Table II; Closed by inference).
pub const B123: [[f32; 3]; N_VOWELS] = [
    [65.0, 110.0, 140.0],
    [80.0, 100.0, 80.0],
    [80.0, 70.0, 70.0],
    [90.0, 100.0, 80.0],
    [130.0, 70.0, 160.0],
    [80.0, 50.0, 140.0],
    [70.0, 150.0, 320.0],
    [60.0, 90.0, 200.0],
    [50.0, 100.0, 140.0],
    [45.0, 200.0, 400.0],
    [100.0, 60.0, 110.0],
    [60.0, 100.0, 140.0],
];

/// F4, F5 (Hz) of the men's mouth (Klatt's defaults) and their bandwidths; women × 1.15, children × 1.30.
pub const F45: [f32; 2] = [3300.0, 3750.0];
pub const B45: [f32; 2] = [250.0, 200.0];
pub const F45_SCALE: [f32; MOUTHS] = [1.0, 1.15, 1.30];

/// The closed mouth's gain (dB), applied after the `even` law.
pub const CLOSED_DB: f32 = -24.0;

/// `consonant`'s positions, in its option order after Off: W · Y · L · R · B · D · G.
pub const N_CONSONANTS: usize = 7;
pub const CONSONANT_NAMES: [&str; N_CONSONANTS] = ["W", "Y", "L", "R", "B", "D", "G"];
/// Klatt's Table III, men (F1 – F3, B1 – B3).
pub const CONS_F: [[f32; 3]; N_CONSONANTS] = [
    [290.0, 610.0, 2150.0],
    [260.0, 2070.0, 3020.0],
    [310.0, 1050.0, 2880.0],
    [310.0, 1060.0, 1380.0],
    [200.0, 1100.0, 2150.0],
    [200.0, 1600.0, 2600.0],
    [200.0, 1990.0, 2850.0],
];
pub const CONS_B: [[f32; 3]; N_CONSONANTS] = [
    [50.0, 80.0, 60.0],
    [40.0, 250.0, 500.0],
    [50.0, 100.0, 280.0],
    [70.0, 100.0, 120.0],
    [60.0, 110.0, 130.0],
    [60.0, 100.0, 170.0],
    [60.0, 150.0, 280.0],
];
/// The stops (B, D, G: indices 4 – 6) start F1 and F3 this far from their locus towards the vowel, and F2
/// this far (Sussman et al.'s locus slopes, from memory); the sonorants start at their position.
pub const STOP_F13: f64 = 1.0 / 3.0;
pub const STOP_F2: [f64; 3] = [0.8, 0.4, 0.7];
pub fn is_stop(c: usize) -> bool {
    c >= 4
}

/// The named paths, heel → toe, in `path`'s option order (Custom, index 7, is the caller's `v1` … `v4`).
pub const PATH_NAMES: [&str; 8] = ["Wow", "Yeah", "Ooh-Aah-Ee", "Mwah", "Oy", "Why", "Ee-Oh", "Custom"];
pub const CUSTOM: usize = 7;
pub const PATHS: [&[usize]; 7] = [&[OO, AH], &[EE, EH, AE], &[OO, AH, EE], &[CLOSED, OO, OH, AH], &[OH, EE], &[AH, EE], &[EE, ER, OH]];

/// One mouth shape: five formants and bandwidths (Hz) and a gain (dB).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub f: [f64; 5],
    pub b: [f64; 5],
    pub gain_db: f64,
}

/// A table target.
pub fn target(mouth: usize, vowel: usize) -> Target {
    let m = mouth.min(MOUTHS - 1);
    let v = vowel.min(N_VOWELS - 1);
    let r = &F123[m][v];
    let b = &B123[v];
    let s = F45_SCALE[m] as f64;
    Target {
        f: [r[0] as f64, r[1] as f64, r[2] as f64, F45[0] as f64 * s, F45[1] as f64 * s],
        b: [b[0] as f64, b[1] as f64, b[2] as f64, B45[0] as f64, B45[1] as f64],
        gain_db: if v == CLOSED { CLOSED_DB as f64 } else { 0.0 },
    }
}

/// The mean ratio of a mouth's F1 – F3 to the men's over the eleven vowels (the consonants scale by it).
pub fn mouth_ratio(mouth: usize) -> [f64; 3] {
    let m = mouth.min(MOUTHS - 1);
    let mut r = [0.0; 3];
    for v in 0..CLOSED {
        for k in 0..3 {
            r[k] += F123[m][v][k] as f64 / F123[0][v][k] as f64;
        }
    }
    r.map(|x| x / CLOSED as f64)
}

/// A consonant's position (`c` 0 – 6: W … G) for a mouth; F4, F5 and their bandwidths are the mouth's.
pub fn consonant(mouth: usize, c: usize) -> Target {
    let c = c.min(N_CONSONANTS - 1);
    let r = mouth_ratio(mouth);
    let base = target(mouth, AH);
    let mut t = base;
    for k in 0..3 {
        t.f[k] = CONS_F[c][k] as f64 * r[k];
        t.b[k] = CONS_B[c][k] as f64;
    }
    t.gain_db = 0.0;
    t
}

/// Where a consonant's glide starts before `vowel`: at its position (W, Y, L, R), or for a stop F1 and F3 a
/// third of the way to the vowel and F2 0.8 / 0.4 / 0.7 of the way (on the ERB-rate scale, as every glide).
pub fn consonant_start(cons: &Target, c: usize, vowel: &Target) -> Target {
    if !is_stop(c) {
        return *cons;
    }
    let mut t = *cons;
    let fr = [STOP_F13, STOP_F2[c - 4], STOP_F13];
    for k in 0..3 {
        t.f[k] = erb_inv(erb(cons.f[k]) + fr[k] * (erb(vowel.f[k]) - erb(cons.f[k])));
        t.b[k] = (cons.b[k].ln() + fr[k] * (vowel.b[k].ln() - cons.b[k].ln())).exp();
    }
    for k in 3..5 {
        t.f[k] = vowel.f[k];
        t.b[k] = vowel.b[k];
    }
    t
}

/// ERB-rate (Glasberg & Moore 1990).
#[inline]
pub fn erb(f: f64) -> f64 {
    21.4 * (1.0 + 0.00437 * f).log10()
}

#[inline]
pub fn erb_inv(e: f64) -> f64 {
    (10f64.powf(e / 21.4) - 1.0) / 0.00437
}

/// From `a` (t = 0) to `b` (t = 1): formants on the ERB-rate scale, bandwidths in log, the gain in dB.
pub fn lerp(a: &Target, b: &Target, t: f64) -> Target {
    if t <= 0.0 {
        return *a;
    }
    if t >= 1.0 {
        return *b;
    }
    let mut o = *a;
    for k in 0..5 {
        if a.f[k] != b.f[k] {
            o.f[k] = erb_inv(erb(a.f[k]) + t * (erb(b.f[k]) - erb(a.f[k])));
        }
        if a.b[k] != b.b[k] {
            o.b[k] = (a.b[k].ln() + t * (b.b[k].ln() - a.b[k].ln())).exp();
        }
    }
    o.gain_db = a.gain_db + t * (b.gain_db - a.gain_db);
    o
}

/// A path of 2 – 4 targets at p ∈ [0, 1], spread evenly: segment min(⌊p (N − 1)⌋, N − 2).
pub fn path_at(targets: &[Target], p: f64) -> Target {
    let n = targets.len();
    if n == 0 {
        return target(0, AH);
    }
    if n == 1 {
        return targets[0];
    }
    let x = p.clamp(0.0, 1.0) * (n - 1) as f64;
    let i = (x.floor() as usize).min(n - 2);
    lerp(&targets[i], &targets[i + 1], x - i as f64)
}

/// Lowest formant, and the highest as a fraction of the sample rate (the prewarped TPT keeps a formant where
/// it is set up to there).
pub const F_MIN: f64 = 60.0;
pub const F_MAX_FS: f64 = 0.42;
pub const B_MIN: f64 = 20.0;

/// The target as played: every formant × 2^(st / 12) (`formant`), every bandwidth × 100 / q (`q`, %), then
/// the clamps (60 Hz – 0.42 fs, B ≥ 20 Hz).
pub fn shape(t: &Target, formant_st: f64, q_pct: f64, sample_rate: f64) -> Target {
    let fs = if formant_st == 0.0 { 1.0 } else { 2f64.powf(formant_st / 12.0) };
    let bs = 100.0 / q_pct.max(1.0);
    let mut o = *t;
    for k in 0..5 {
        o.f[k] = (t.f[k] * fs).clamp(F_MIN, F_MAX_FS * sample_rate);
        o.b[k] = (t.b[k] * bs).max(B_MIN);
    }
    o
}

/// A resonator's TPT coefficients (g, k) for a formant F and a −3 dB bandwidth B: g = tan θ, θ = π F / fs,
/// and k = (B / F) · θ (1 + g²) / g, which undoes the bilinear map's narrowing (sin 2θ / 2θ) so the digital
/// bandwidth is B at every F up to 0.42 fs (review, measured within 1 %).
#[inline]
pub fn section_coefs(f: f64, b: f64, sample_rate: f64) -> (f64, f64) {
    let th = PI * f / sample_rate;
    let g = tan_fast(th);
    let k = (b / f) * th * (1.0 + g * g) / g;
    (g, k)
}

/// One TPT state-variable section in f64 (Zavalishin): coefficients from (g, k), stable under any change.
#[derive(Clone, Copy, Debug, Default)]
pub struct Tpt {
    s1: f64,
    s2: f64,
}

/// A section's per-sample constants: a1 = 1 / (1 + g (g + k)), a2 = g a1, a3 = g a2, and k.
#[derive(Clone, Copy, Debug, Default)]
pub struct TptCoefs {
    pub a1: f64,
    pub a2: f64,
    pub a3: f64,
    pub k: f64,
}

impl TptCoefs {
    #[inline]
    pub fn new(g: f64, k: f64) -> Self {
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        Self { a1, a2, a3: g * a2, k }
    }
}

impl Tpt {
    pub fn reset(&mut self) {
        self.s1 = 0.0;
        self.s2 = 0.0;
    }

    /// One sample: (low-pass, band-pass, high-pass).
    #[inline]
    pub fn process(&mut self, x: f64, c: &TptCoefs) -> (f64, f64, f64) {
        let v3 = x - self.s2;
        let v1 = c.a1 * self.s1 + c.a2 * v3;
        let v2 = self.s2 + c.a2 * self.s1 + c.a3 * v3;
        self.s1 = 2.0 * v1 - self.s1;
        self.s2 = 2.0 * v2 - self.s2;
        (v2, v1, x - c.k * v1 - v2)
    }

    /// The low-pass alone.
    #[inline]
    pub fn low(&mut self, x: f64, c: &TptCoefs) -> f64 {
        let v3 = x - self.s2;
        let v1 = c.a1 * self.s1 + c.a2 * v3;
        let v2 = self.s2 + c.a2 * self.s1 + c.a3 * v3;
        self.s1 = 2.0 * v1 - self.s1;
        self.s2 = 2.0 * v2 - self.s2;
        v2
    }
}

/// (g, k) of `N` sections ramped linearly from their current values to a new set over `n` samples; the
/// per-sample constants derived each sample (one division per section).
#[derive(Clone, Copy, Debug)]
pub struct Ramped<const N: usize> {
    g: [f64; N],
    k: [f64; N],
    dg: [f64; N],
    dk: [f64; N],
    left: u32,
    pub c: [TptCoefs; N],
}

impl<const N: usize> Default for Ramped<N> {
    fn default() -> Self {
        Self { g: [0.1; N], k: [1.0; N], dg: [0.0; N], dk: [0.0; N], left: 0, c: [TptCoefs::new(0.1, 1.0); N] }
    }
}

impl<const N: usize> Ramped<N> {
    /// Jump to (g, k) now.
    pub fn set_now(&mut self, g: &[f64; N], k: &[f64; N]) {
        self.g = *g;
        self.k = *k;
        self.left = 0;
        for i in 0..N {
            self.c[i] = TptCoefs::new(g[i], k[i]);
        }
    }

    /// Reach (g, k) in `n` samples (n ≥ 1).
    pub fn set_target(&mut self, g: &[f64; N], k: &[f64; N], n: u32) {
        let n = n.max(1);
        let inv = 1.0 / n as f64;
        for i in 0..N {
            self.dg[i] = (g[i] - self.g[i]) * inv;
            self.dk[i] = (k[i] - self.k[i]) * inv;
        }
        self.left = n;
    }

    pub fn is_settled(&self) -> bool {
        self.left == 0
    }

    /// One sample: advance the ramp and derive the constants (nothing to do when settled).
    #[inline]
    pub fn tick(&mut self) {
        if self.left == 0 {
            return;
        }
        self.left -= 1;
        for i in 0..N {
            self.g[i] += self.dg[i];
            self.k[i] += self.dk[i];
            self.c[i] = TptCoefs::new(self.g[i], self.k[i]);
        }
    }
}

/// Klatt's cascade: five resonant low-passes (unity gain at DC, a peak of about F / B). The coefficients
/// ([`Ramped`]) are shared by every channel; each channel keeps a [`TractLane`].
pub type CascadeTract = Ramped<5>;

/// A channel's cascade state and its radiation shelf.
#[derive(Clone, Copy, Debug, Default)]
pub struct TractLane {
    s: [Tpt; 5],
    rad: f64,
}

impl TractLane {
    pub fn reset(&mut self) {
        self.s.iter_mut().for_each(Tpt::reset);
        self.rad = 0.0;
    }

    /// One sample through the five sections, then the radiation shelf.
    #[inline]
    pub fn process(&mut self, x: f64, tract: &CascadeTract, rad: &Radiation) -> f64 {
        let mut y = x;
        for i in 0..5 {
            y = self.s[i].low(y, &tract.c[i]);
        }
        rad.process(&mut self.rad, y)
    }
}

/// Klatt's lip radiation (+6 dB / oct) bounded: a first-order shelf, zero at 250 Hz, pole at 5 kHz, 0 dB at
/// 1 kHz (−12.1 dB below 100 Hz, +13.9 dB above 10 kHz), a TPT one-pole prewarped at the pole with the
/// zero's ratio prewarped too, so both corners stand where they are set at every rate.
#[derive(Clone, Copy, Debug)]
pub struct Radiation {
    big_g: f64,
    r: f64,
    norm: f64,
}

pub const RAD_ZERO_HZ: f64 = 250.0;
pub const RAD_POLE_HZ: f64 = 5000.0;

impl Default for Radiation {
    fn default() -> Self {
        Self::new(RAD_ZERO_HZ, RAD_POLE_HZ, 48000.0)
    }
}

impl Radiation {
    pub fn new(zero_hz: f64, pole_hz: f64, sample_rate: f64) -> Self {
        let tz = (PI * zero_hz.min(0.45 * sample_rate) / sample_rate).tan();
        let tp = (PI * pole_hz.min(0.45 * sample_rate) / sample_rate).tan();
        let r = tz / tp;
        // |H| at 1 kHz: H = (j t / tp + r) / (1 + j t / tp)
        let t = (PI * 1000.0 / sample_rate).tan() / tp;
        let mag = ((t * t + r * r) / (1.0 + t * t)).sqrt();
        Self { big_g: tp / (1.0 + tp), r, norm: 1.0 / mag }
    }

    /// The analog shelf's power at f (normalised at 1 kHz): what the `even` estimate weighs.
    pub fn power(f: f64, zero_hz: f64, pole_hz: f64) -> f64 {
        let h = |f: f64| (f * f + zero_hz * zero_hz) / (f * f + pole_hz * pole_hz);
        h(f) / h(1000.0)
    }

    #[inline]
    pub fn process(&self, state: &mut f64, x: f64) -> f64 {
        let v = (x - *state) * self.big_g;
        let lp = v + *state;
        *state = lp + v;
        self.norm * (x - lp + self.r * lp)
    }
}

/// The talk box's driver band for the `even` estimate: a 2nd-order Butterworth high-pass at `hp_hz` and a
/// 2nd-order low-pass at `lp_hz` with quality `lp_q`.
#[derive(Clone, Copy, Debug)]
pub struct DriverBand {
    pub hp_hz: f64,
    pub lp_hz: f64,
    pub lp_q: f64,
}

impl DriverBand {
    /// `tube` 0 – 1 (README §2.3): HP 20 Hz · 16^tube, LP 20 kHz · 4^−tube (clamped to 0.45 fs), Q 0.707 +
    /// 0.193 · tube.
    pub fn at(tube: f64, sample_rate: f64) -> Self {
        let t = tube.clamp(0.0, 1.0);
        Self { hp_hz: 20.0 * 16f64.powf(t), lp_hz: (20000.0 * 0.25f64.powf(t)).min(0.45 * sample_rate), lp_q: std::f64::consts::FRAC_1_SQRT_2 + 0.193 * t }
    }

    pub fn power(&self, f: f64) -> f64 {
        let w = f / self.hp_hz;
        let w2 = w * w;
        let hp = w2 * w2 / ((1.0 - w2) * (1.0 - w2) + 2.0 * w2);
        let u = f / self.lp_hz;
        let u2 = u * u;
        let lp = 1.0 / ((1.0 - u2) * (1.0 - u2) + u2 / (self.lp_q * self.lp_q));
        hp * lp
    }
}

/// A reference spectrum (power density per Hz): flat from 120 Hz to `hi_hz`, −12 dB / oct below 120 Hz, (hi / f)^`hi_exp`
/// above (`hi_exp` 2 = −6 dB / oct).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RefSpectrum {
    pub hi_hz: f64,
    pub hi_exp: f64,
}

/// The design's (README §2.6: a driven guitar, −6 dB / oct above 800 Hz; ∫ = 1,504 Hz).
pub const DESIGN_REF: RefSpectrum = RefSpectrum { hi_hz: 800.0, hi_exp: 2.0 };
/// Refitted on golem's lead and crunch DIs through the pedal's drive at 40 % (gate (d)'s named fallback: they fall
/// about −13 dB / oct from 800 Hz to 6.4 kHz; gfx-talkbox README As coded).
pub const GUITAR_REF: RefSpectrum = RefSpectrum { hi_hz: 800.0, hi_exp: 4.0 };

impl RefSpectrum {
    #[inline]
    pub fn at(&self, f: f64) -> f64 {
        if f < 120.0 {
            let r = f / 120.0;
            r * r * r * r
        } else if f > self.hi_hz {
            (self.hi_hz / f).powf(self.hi_exp)
        } else {
            1.0
        }
    }

    /// ∫ S df (Hz).
    pub fn power(&self) -> f64 {
        24.0 + (self.hi_hz - 120.0) + self.hi_hz / (self.hi_exp - 1.0)
    }
}

/// The design's reference spectrum at f.
#[inline]
pub fn ref_spectrum(f: f64) -> f64 {
    DESIGN_REF.at(f)
}

pub const REF_POWER: f64 = 24.0 + 680.0 + 800.0;

/// An analog resonance's power at f: 1 / ((1 − w²)² + (w / Q)²), w = f / F, Q = F / B.
#[inline]
fn res_power(f: f64, ff: f64, bb: f64) -> f64 {
    let w = f / ff;
    let w2 = w * w;
    let iq = bb / ff;
    1.0 / ((1.0 - w2) * (1.0 - w2) + w2 * iq * iq)
}

/// The `even` law's estimate P̂ (README §2.6): the power out of the talk box re the power in on the reference
/// spectrum, one residue per formant, (π / 2) Σ (F²/B) S(F) D(F) R(F) Π_{j≠k} |H_j(F)|² ÷ ∫S. Twenty rational
/// evaluations (the design's reference).
pub fn tract_power(t: &Target, driver: &DriverBand, rad_zero_hz: f64) -> f64 {
    tract_power_on(t, driver, rad_zero_hz, &DESIGN_REF)
}

/// [`tract_power`] on another reference spectrum.
pub fn tract_power_on(t: &Target, driver: &DriverBand, rad_zero_hz: f64, s: &RefSpectrum) -> f64 {
    let mut p = 0.0;
    for k in 0..5 {
        let (f, b) = (t.f[k], t.b[k]);
        let mut w = f * f / b * s.at(f) * driver.power(f) * Radiation::power(f, rad_zero_hz, RAD_POLE_HZ);
        for j in 0..5 {
            if j != k {
                w *= res_power(f, t.f[j], t.b[j]);
            }
        }
        p += w;
    }
    0.5 * PI * p / s.power()
}

/// The same power by dense integration of the analog responses (the estimate's reference, for tests and
/// the bench).
pub fn tract_power_dense(t: &Target, driver: &DriverBand, rad_zero_hz: f64) -> f64 {
    tract_power_dense_on(t, driver, rad_zero_hz, &DESIGN_REF)
}

pub fn tract_power_dense_on(t: &Target, driver: &DriverBand, rad_zero_hz: f64, s: &RefSpectrum) -> f64 {
    // log-spaced, 4000 points per decade from 10 Hz to 40 kHz (trapezoid in f)
    let n = 14_408;
    let (lo, hi) = (10f64.ln(), 40_000f64.ln());
    let mut acc = 0.0;
    let mut prev: Option<(f64, f64)> = None;
    for i in 0..=n {
        let f = (lo + (hi - lo) * i as f64 / n as f64).exp();
        let mut g = s.at(f) * driver.power(f) * Radiation::power(f, rad_zero_hz, RAD_POLE_HZ);
        for k in 0..5 {
            g *= res_power(f, t.f[k], t.b[k]);
        }
        if let Some((pf, pg)) = prev {
            acc += 0.5 * (g + pg) * (f - pf);
        }
        prev = Some((f, g));
    }
    acc / s.power()
}

#[cfg(test)]
mod tests;
