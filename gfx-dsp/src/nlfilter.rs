// SPDX-License-Identifier: GPL-3.0-or-later
//! Non-linear resonant filters that self-oscillate (gfx-seqfilter §2.2, its review applied).
//!
//! - [`Ladder`]: the 4-pole transistor ladder (Huovilainen's ODEs: dy_i/dt = ω (tanh(y_{i−1}) − tanh(y_i)),
//!   stage 1 fed tanh(x − k·y₄)), multimode by tap mixing (Zavalishin §5.5) over (u, y₁, y₂, y₃, y₄).
//! - [`NlSvf`]: a 2-pole TPT state-variable filter whose damping saturates with the band-pass level,
//!   R_eff = 1 − r · T(β · bp), r = reso / 90 %; optional linear pre-filter (Q 0.707) for 4 poles.
//!
//! **The solve.** TPT integrators prewarped at the cut-off (the caller gives g = tan(π fc / f_i)). Each
//! tanh is replaced by its secant gain T(v) = tanh(v) / v, which makes the sample linear and exactly
//! solvable: (1) solve with the gains kept from the previous sample; (2) recompute the gains at that
//! solution; (3) solve again with them: the sample's outputs; (4) update the states from that second solve;
//! (5) keep the gains of step 2 for the next sample's step 1. Two linear solves and one set of tanh per
//! sample (5 for the ladder, 1 for the SVF), no iteration, no convergence test. f64 state.
//!
//! tanh is the [7/6] continued fraction clamped at 1 ([`tanh_r`]): odd, monotonic, exactly bounded by 1,
//! max error 9.6·10⁻⁵.
//!
//! Self-oscillation starts at **reso 90 %** in both voices (k = 4 · reso / 90 %, R = 1 − reso / 90 %). It
//! goes flat as the resonance rises (the tanh's amplitude dependence), by an amount that does not depend
//! on the cut-off once the corrector pass is there: one tuning column per voice ([`LADDER_TUNING`],
//! [`SVF_TUNING`], cents at 90, 91 … 100 %), applied by the caller to the cut-off ([`tuning_ratio`]).

/// The filter response (gfx-seqfilter's `type`, in its order).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum NlType {
    #[default]
    LowPass,
    BandPass,
    HighPass,
    Notch,
    Peak,
}

impl NlType {
    pub const ALL: [NlType; 5] = [NlType::LowPass, NlType::BandPass, NlType::HighPass, NlType::Notch, NlType::Peak];

    pub fn from_index(i: usize) -> NlType {
        *Self::ALL.get(i).unwrap_or(&NlType::LowPass)
    }
}

/// Where tanh_r reaches 1: x · N(x²) / D(x²) = 1.
const TANH_CLAMP: f64 = 4.971_786_858_527_936;

#[inline]
fn nd(x2: f64) -> (f64, f64) {
    (135135.0 + x2 * (17325.0 + x2 * (378.0 + x2)), 135135.0 + x2 * (62370.0 + x2 * (3150.0 + 28.0 * x2)))
}

/// tanh as the [7/6] continued fraction, clamped at ±1 from |x| = 4.9718: odd, monotonic, |f| ≤ 1,
/// error < 9.7·10⁻⁵.
#[inline]
pub fn tanh_r(x: f64) -> f64 {
    let (n, d) = nd(x * x);
    (x * n / d).clamp(-1.0, 1.0)
}

/// The secant gain tanh_r(v) / v (1 at 0), without a division by v: N / D below the clamp, 1 / |v| above.
#[inline]
pub fn secant(v: f64) -> f64 {
    let a = v.abs();
    if a < TANH_CLAMP {
        let (n, d) = nd(v * v);
        n / d
    } else {
        1.0 / a
    }
}

/// The ladder's feedback for a 0 – 1 resonance: k = 4 · reso / 0.9 (4.44 at 1).
#[inline]
pub fn ladder_k(reso: f64) -> f64 {
    4.0 * reso / 0.9
}

/// The SVF's r = reso / 0.9 (R = 1 − r; 1.11 at 1).
#[inline]
pub fn svf_r(reso: f64) -> f64 {
    reso / 0.9
}

/// The ladder's free self-oscillation detuning (cents) at reso 90, 91 … 100 %, measured on this code (gate row 3, f_i
/// 96 kHz, 1.28 kHz; the same from 80 Hz to 5 kHz and 88.2 – 192 kHz within 1.0 cent).
pub const LADDER_TUNING: [f64; 11] = [0.0, -4.70, -9.19, -13.48, -17.59, -21.53, -25.30, -28.92, -32.39, -35.72, -38.92];

/// The SVF's (β = [`SVF_BETA`]), same grid (the same from 80 Hz to 5 kHz within 1.4 cents).
pub const SVF_TUNING: [f64; 11] = [0.0, -0.05, -0.21, -0.47, -0.82, -1.26, -1.79, -2.41, -3.10, -3.87, -4.71];

/// The cut-off ratio that cancels a tuning column at a 0 – 1 resonance: 2^(−c / 1200), c interpolated
/// linearly, 0 at and below 90 %.
#[inline]
pub fn tuning_ratio(table: &[f64; 11], reso: f64) -> f64 {
    let x = (reso * 100.0 - 90.0).clamp(0.0, 10.0);
    let i = (x.floor() as usize).min(9);
    let t = x - i as f64;
    let c = table[i] + (table[i + 1] - table[i]) * t;
    (-c / 1200.0 * std::f64::consts::LN_2).exp()
}

/// One sample of the ladder: the loop's input u and the four stage outputs, plus the core's input x.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LadderTaps {
    pub x: f64,
    pub u: f64,
    pub y: [f64; 4],
}

/// Above the threshold, Band-pass and Peak's band-pass term are trimmed by 1 / (1 + LADDER_TRIM · (k − 4)).
pub const LADDER_TRIM: f64 = 1.7;
/// Low-pass and Notch are lifted by (1 + k)^LADDER_COMP (half the loop's DC loss in dB): a square root,
/// computed as one.
pub const LADDER_COMP: f64 = 0.5;

impl LadderTaps {
    /// The tap mix of a type (2 or 4 poles), with the passband compensation and the self-oscillation trim.
    #[inline]
    pub fn out(&self, ty: NlType, four: bool, k: f64) -> f64 {
        let [y1, y2, y3, y4] = self.y;
        let u = self.u;
        // (1 + k)^LADDER_COMP: LADDER_COMP is ½, and sqrt is ~10× cheaper than powf
        let comp = || (1.0 + k).sqrt();
        let trim = if k > 4.0 { 1.0 / (1.0 + LADDER_TRIM * (k - 4.0)) } else { 1.0 };
        let bp = if four { 4.0 * (y2 - 2.0 * y3 + y4) } else { 2.0 * (y1 - y2) };
        match ty {
            NlType::LowPass => (if four { y4 } else { y2 }) * comp(),
            NlType::HighPass => {
                if four {
                    u - 4.0 * y1 + 6.0 * y2 - 4.0 * y3 + y4
                } else {
                    u - 2.0 * y1 + y2
                }
            }
            NlType::BandPass => bp * trim,
            NlType::Notch => {
                let n = if four { u - 4.0 * y1 + 8.0 * y2 - 8.0 * y3 + 4.0 * y4 } else { u - 2.0 * y1 + 2.0 * y2 };
                n * comp()
            }
            NlType::Peak => self.x + 0.25 * k * bp * trim,
        }
    }
}

/// The 4-pole transistor ladder, secant ZDF with one corrector pass.
#[derive(Clone, Copy, Debug)]
pub struct Ladder {
    /// the integrators' states
    s: [f64; 4],
    /// the secant gains T(u), T(y₁) … T(y₄), from the previous sample's predictor
    gain: [f64; 5],
}

impl Default for Ladder {
    fn default() -> Self {
        Self { s: [0.0; 4], gain: [1.0; 5] }
    }
}

impl Ladder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// The linear solve for the gains `gn`: (u, y₁ … y₄).
    #[inline(always)]
    fn solve(&self, x: f64, g: f64, k: f64, gn: &[f64; 5]) -> (f64, [f64; 4]) {
        let s = &self.s;
        let d0 = 1.0 / (1.0 + g * gn[1]);
        let d1 = 1.0 / (1.0 + g * gn[2]);
        let d2 = 1.0 / (1.0 + g * gn[3]);
        let d3 = 1.0 / (1.0 + g * gn[4]);
        let al0 = g * gn[0] * d0;
        let al1 = g * gn[1] * d1;
        let al2 = g * gn[2] * d2;
        let al3 = g * gn[3] * d3;
        let be0 = s[0] * d0;
        let be1 = s[1] * d1;
        let be2 = s[2] * d2;
        let be3 = s[3] * d3;
        let a = al0 * al1 * al2 * al3;
        let b = ((be0 * al1 + be1) * al2 + be2) * al3 + be3;
        let u = (x - k * b) / (1.0 + k * a);
        let y0 = al0 * u + be0;
        let y1 = al1 * y0 + be1;
        let y2 = al2 * y1 + be2;
        let y3 = al3 * y2 + be3;
        (u, [y0, y1, y2, y3])
    }

    /// One sample: input x, g = tan(π fc / f_i), feedback k (0 – 4.44).
    #[inline]
    pub fn tick(&mut self, x: f64, g: f64, k: f64) -> LadderTaps {
        let (u, y) = self.solve(x, g, k, &self.gain);
        let gn = [secant(u), secant(y[0]), secant(y[1]), secant(y[2]), secant(y[3])];
        let (u, y) = self.solve(x, g, k, &gn);
        for i in 0..4 {
            self.s[i] = 2.0 * y[i] - self.s[i];
        }
        self.gain = gn;
        LadderTaps { x, u, y }
    }
}

/// The SVF's self-oscillation level: lp = bp = hp ≈ 0.68 / β at 100 %.
pub const SVF_BETA: f64 = 3.4;

/// One sample of the non-linear SVF: its input and outputs, and the damping it solved with.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SvfTaps {
    pub x: f64,
    pub hp: f64,
    pub bp: f64,
    pub lp: f64,
    pub r_eff: f64,
}

impl SvfTaps {
    /// Low-pass lp, High-pass hp, Band-pass 2·bp, Notch x − 2·max(R_eff, 0)·bp, Peak lp − hp.
    #[inline]
    pub fn out(&self, ty: NlType) -> f64 {
        match ty {
            NlType::LowPass => self.lp,
            NlType::HighPass => self.hp,
            NlType::BandPass => 2.0 * self.bp,
            NlType::Notch => self.x - 2.0 * self.r_eff.max(0.0) * self.bp,
            NlType::Peak => self.lp - self.hp,
        }
    }
}

/// The non-linear 2-pole SVF (OTA / SEM-like), secant ZDF with one corrector pass, and its linear
/// pre-filter for 4 poles.
#[derive(Clone, Copy, Debug)]
pub struct NlSvf {
    s1: f64,
    s2: f64,
    /// T(β · bp) of the previous sample's predictor
    t: f64,
    /// the pre-filter's states (a linear TPT SVF, R = 1 / √2)
    p1: f64,
    p2: f64,
}

impl Default for NlSvf {
    fn default() -> Self {
        Self { s1: 0.0, s2: 0.0, t: 1.0, p1: 0.0, p2: 0.0 }
    }
}

/// The pre-filter's three outputs at one sample: low-pass, band-pass normalised to 0 dB at fc, high-pass.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PreOut {
    pub lp: f64,
    pub bp: f64,
    pub hp: f64,
}

impl NlSvf {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// The pre-filter for 4 poles (linear, Q 0.707, same g): advance it one sample.
    #[inline]
    pub fn pre(&mut self, x: f64, g: f64) -> PreOut {
        const R: f64 = std::f64::consts::FRAC_1_SQRT_2;
        let hp = (x - (2.0 * R + g) * self.p1 - self.p2) / (1.0 + 2.0 * R * g + g * g);
        let bp = g * hp + self.p1;
        let lp = g * bp + self.p2;
        self.p1 = 2.0 * bp - self.p1;
        self.p2 = 2.0 * lp - self.p2;
        PreOut { lp, bp: 2.0 * R * bp, hp }
    }

    #[inline(always)]
    fn solve(&self, x: f64, g: f64, r_eff: f64) -> (f64, f64, f64) {
        let hp = (x - (2.0 * r_eff + g) * self.s1 - self.s2) / (1.0 + 2.0 * r_eff * g + g * g);
        let bp = g * hp + self.s1;
        let lp = g * bp + self.s2;
        (hp, bp, lp)
    }

    /// One sample of the resonant core: input x, g = tan(π fc / f_i), r = reso / 0.9 (0 – 1.11).
    #[inline]
    pub fn tick(&mut self, x: f64, g: f64, r: f64) -> SvfTaps {
        let (_, bp, _) = self.solve(x, g, 1.0 - r * self.t);
        let t = secant(SVF_BETA * bp);
        let r_eff = 1.0 - r * t;
        let (hp, bp, lp) = self.solve(x, g, r_eff);
        self.s1 = 2.0 * bp - self.s1;
        self.s2 = 2.0 * lp - self.s2;
        self.t = t;
        SvfTaps { x, hp, bp, lp, r_eff }
    }
}

#[cfg(test)]
mod tests;
