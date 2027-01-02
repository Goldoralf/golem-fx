// SPDX-License-Identifier: GPL-3.0-or-later
//! gfx-dyneq — golem's dynamic EQ (design: README.md). A new golem block (`dyn-eq`): four bells /
//! shelves, each a static EQ band whose gain also moves with the level of its own frequency region,
//! only when that region crosses a threshold. Zero latency.
//!
//! - **Audio** (§2.1 – 2.3): four TPT state-variable sections in series, each realising gfx-dsp
//!   `matched::Plan`'s design of the band's analog bell / shelf at its total gain (static gain + dynamic
//!   gain), redesigned per control tick (fs / 3,000 samples, 0.33 ms at every rate) only when the gain
//!   moved by more than 0.005 dB or the band's geometry moved, the coefficients reaching the new set
//!   linearly over the next tick. A band at rest (|G| < 0.001 dB, its ramp ended) passes its input bit
//!   for bit while its filter keeps running on it.
//! - **Detection** (§2.4): feed-forward from the input (or the key), the band's own shape at 4th order
//!   (a Butterworth band-pass of the bell's width; Butterworth low / high-pass at a shelf's corner), RMS
//!   5 ms and the peak, each through a sliding maximum over 1.2 periods of the band's lowest content
//!   (`sidechain::window_secs`). The maxima run at the tick rate on each tick's maximum (the window's
//!   granularity is one tick). The full-band reference: the same reading over 40 ms, released in 300 ms.
//! - **Gain computer** (§2.5): four modes (Cut Above, Lift Below, Boost Above, Cut Below), quadratic
//!   knee, range, Amount scaling the move, Sensitivity moving every threshold toward more action, the
//!   noise guard on boosts, ballistics in dB at the tick rate with an attack floor of 0.5 ms; no action
//!   when the source's full band is under −80 dBFS (silence, an unrouted key).
//!
//! Real-time safe (everything sized in `prepare`), deterministic, block-size independent.

#![allow(clippy::needless_range_loop)]

#[cfg(feature = "plugin")]
pub mod plugin;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod di_bench;

use gfx_dsp::envelope::SlidingMax;
use gfx_dsp::exp_smooth::ExpSmoother;
use gfx_dsp::matched::{Analog, Plan};
use gfx_dsp::sidechain::window_secs;
use gfx_dsp::smooth::{LinearRamp, OnePole};
use gfx_dsp::svf::{Svf, SvfCoefs};
use gfx_dsp::{Effect, ParamInfo};
use std::f64::consts::PI;

pub const NP: usize = 55;
pub const BANDS: usize = 4;
/// Parameters per band.
const PER_BAND: usize = 11;

pub static PARAMS: [ParamInfo; NP] = [
    // the face
    ParamInfo::float("amount", "Amount", 0.0, 200.0, 100.0).with_exp(),
    ParamInfo::float("sens", "Sensitivity", -24.0, 24.0, 0.0).with_exp(),
    ParamInfo::float("time", "Time", 10.0, 400.0, 100.0),
    ParamInfo::float("level", "Level", -24.0, 12.0, 0.0).with_exp(),
    // the bands: shape, freq, q, gain, mode, thresh, ratio, range, attack, release, sc
    ParamInfo::enumeration("b1_shape", "Band 1 Shape", 4, 1),
    ParamInfo::float("b1_freq", "Band 1 Frequency", 20.0, 20000.0, 100.0).with_exp(),
    ParamInfo::float("b1_q", "Band 1 Q", 0.1, 10.0, 1.0),
    ParamInfo::float("b1_gain", "Band 1 Gain", -24.0, 24.0, 0.0).with_exp(),
    ParamInfo::enumeration("b1_mode", "Band 1 Mode", 4, 0),
    ParamInfo::float("b1_thresh", "Band 1 Threshold", -60.0, 0.0, -6.0),
    ParamInfo::float("b1_ratio", "Band 1 Ratio", 1.0, 20.0, 4.0),
    ParamInfo::float("b1_range", "Band 1 Range", 0.0, 24.0, 6.0),
    ParamInfo::float("b1_attack", "Band 1 Attack", 0.5, 200.0, 15.0),
    ParamInfo::float("b1_release", "Band 1 Release", 10.0, 2000.0, 180.0),
    ParamInfo::enumeration("b1_sc", "Band 1 Source", 4, 0),
    ParamInfo::enumeration("b2_shape", "Band 2 Shape", 4, 1),
    ParamInfo::float("b2_freq", "Band 2 Frequency", 20.0, 20000.0, 400.0).with_exp(),
    ParamInfo::float("b2_q", "Band 2 Q", 0.1, 10.0, 1.4),
    ParamInfo::float("b2_gain", "Band 2 Gain", -24.0, 24.0, 0.0).with_exp(),
    ParamInfo::enumeration("b2_mode", "Band 2 Mode", 4, 0),
    ParamInfo::float("b2_thresh", "Band 2 Threshold", -60.0, 0.0, -12.0),
    ParamInfo::float("b2_ratio", "Band 2 Ratio", 1.0, 20.0, 3.0),
    ParamInfo::float("b2_range", "Band 2 Range", 0.0, 24.0, 0.0),
    ParamInfo::float("b2_attack", "Band 2 Attack", 0.5, 200.0, 8.0),
    ParamInfo::float("b2_release", "Band 2 Release", 10.0, 2000.0, 120.0),
    ParamInfo::enumeration("b2_sc", "Band 2 Source", 4, 0),
    ParamInfo::enumeration("b3_shape", "Band 3 Shape", 4, 1),
    ParamInfo::float("b3_freq", "Band 3 Frequency", 20.0, 20000.0, 3000.0).with_exp(),
    ParamInfo::float("b3_q", "Band 3 Q", 0.1, 10.0, 2.0),
    ParamInfo::float("b3_gain", "Band 3 Gain", -24.0, 24.0, 0.0).with_exp(),
    ParamInfo::enumeration("b3_mode", "Band 3 Mode", 4, 0),
    ParamInfo::float("b3_thresh", "Band 3 Threshold", -60.0, 0.0, -18.0),
    ParamInfo::float("b3_ratio", "Band 3 Ratio", 1.0, 20.0, 4.0),
    ParamInfo::float("b3_range", "Band 3 Range", 0.0, 24.0, 6.0),
    ParamInfo::float("b3_attack", "Band 3 Attack", 0.5, 200.0, 2.0),
    ParamInfo::float("b3_release", "Band 3 Release", 10.0, 2000.0, 80.0),
    ParamInfo::enumeration("b3_sc", "Band 3 Source", 4, 0),
    ParamInfo::enumeration("b4_shape", "Band 4 Shape", 4, 3),
    ParamInfo::float("b4_freq", "Band 4 Frequency", 20.0, 20000.0, 8000.0).with_exp(),
    ParamInfo::float("b4_q", "Band 4 Q", 0.1, 10.0, 0.7),
    ParamInfo::float("b4_gain", "Band 4 Gain", -24.0, 24.0, 0.0).with_exp(),
    ParamInfo::enumeration("b4_mode", "Band 4 Mode", 4, 0),
    ParamInfo::float("b4_thresh", "Band 4 Threshold", -60.0, 0.0, -24.0),
    ParamInfo::float("b4_ratio", "Band 4 Ratio", 1.0, 20.0, 3.0),
    ParamInfo::float("b4_range", "Band 4 Range", 0.0, 24.0, 4.0),
    ParamInfo::float("b4_attack", "Band 4 Attack", 0.5, 200.0, 1.0),
    ParamInfo::float("b4_release", "Band 4 Release", 10.0, 2000.0, 60.0),
    ParamInfo::enumeration("b4_sc", "Band 4 Source", 4, 0),
    // expert
    ParamInfo::enumeration("detect", "Detection", 2, 0),
    ParamInfo::float("knee", "Knee", 0.0, 24.0, 6.0),
    ParamInfo::float("guard", "Noise Guard", -96.0, -36.0, -72.0),
    ParamInfo::float("link", "Stereo Link", 0.0, 100.0, 100.0),
    ParamInfo::enumeration("audition", "Audition", 5, 0),
    ParamInfo::boolean("delta", "Delta", false),
    ParamInfo::boolean("bypass", "Bypass", false),
];

/// Parameter indices.
pub mod p {
    use super::PER_BAND;
    pub const AMOUNT: usize = 0;
    pub const SENS: usize = 1;
    pub const TIME: usize = 2;
    pub const LEVEL: usize = 3;
    /// Band b's block starts at 4 + 11 b.
    pub const fn shape(b: usize) -> usize {
        4 + PER_BAND * b
    }
    pub const fn freq(b: usize) -> usize {
        5 + PER_BAND * b
    }
    pub const fn q(b: usize) -> usize {
        6 + PER_BAND * b
    }
    pub const fn gain(b: usize) -> usize {
        7 + PER_BAND * b
    }
    pub const fn mode(b: usize) -> usize {
        8 + PER_BAND * b
    }
    pub const fn thresh(b: usize) -> usize {
        9 + PER_BAND * b
    }
    pub const fn ratio(b: usize) -> usize {
        10 + PER_BAND * b
    }
    pub const fn range(b: usize) -> usize {
        11 + PER_BAND * b
    }
    pub const fn attack(b: usize) -> usize {
        12 + PER_BAND * b
    }
    pub const fn release(b: usize) -> usize {
        13 + PER_BAND * b
    }
    pub const fn sc(b: usize) -> usize {
        14 + PER_BAND * b
    }
    pub const DETECT: usize = 48;
    pub const KNEE: usize = 49;
    pub const GUARD: usize = 50;
    pub const LINK: usize = 51;
    pub const AUDITION: usize = 52;
    pub const DELTA: usize = 53;
    pub const BYPASS: usize = 54;
}

/// Enum option labels (enum order, final: options only grow at the end).
pub const SHAPES: [&str; 4] = ["Off", "Bell", "Low Shelf", "High Shelf"];
pub const MODES: [&str; 4] = ["Cut Above", "Lift Below", "Boost Above", "Cut Below"];
pub const SOURCES: [&str; 4] = ["Band", "Wide", "Key Band", "Key Wide"];
pub const DETECTS: [&str; 2] = ["Relative", "Absolute"];
pub const AUDITIONS: [&str; 5] = ["Off", "Band 1", "Band 2", "Band 3", "Band 4"];
/// Read-only meters (golem contract), in the plugin's order.
pub const METERS: [&str; 5] = ["b1_dyn", "b2_dyn", "b3_dyn", "b4_dyn", "gr"];

pub const OFF: usize = 0;
pub const BELL: usize = 1;
pub const LOW_SHELF: usize = 2;
pub const HIGH_SHELF: usize = 3;
pub const CUT_ABOVE: usize = 0;
pub const LIFT_BELOW: usize = 1;
pub const BOOST_ABOVE: usize = 2;
pub const CUT_BELOW: usize = 3;
pub const SRC_BAND: usize = 0;
pub const SRC_WIDE: usize = 1;
pub const SRC_KEY_BAND: usize = 2;
pub const SRC_KEY_WIDE: usize = 3;

/// Control ticks per second (§2.3): T = round(fs / 3,000) samples.
pub const TICK_HZ: f32 = 3000.0;
/// The attack floor (§1.5), applied after `time`.
pub const ATTACK_FLOOR_MS: f64 = 0.5;
/// Total band gain and dynamic move are held within ± this (dB).
pub const MAX_GAIN_DB: f64 = 30.0;
/// Under this full-band level of the source (dBFS) a band's target is 0 dB in every mode (§2.4).
pub const FLOOR_DB: f64 = -80.0;
/// Under this total gain (dB) a band is at rest and passes its input once its ramp has ended.
pub const REST_DB: f64 = 0.001;
/// A band is redesigned when its total gain moved by more than this (dB).
pub const REDESIGN_DB: f64 = 0.0005;
/// Shelves' Q is held here (§2.2).
pub const SHELF_Q_MAX: f64 = 2.0;
/// The bell's detection band-pass holds its Q here (§2.4).
pub const DET_Q_MIN: f64 = 0.35;
/// Frequencies are held at this fraction of the sample rate.
pub const TOP: f64 = 0.45;
const RMS_MS: f64 = 5.0;
const REF_RELEASE_MS: f64 = 300.0;
const FULL_WINDOW_S: f32 = 0.040;
const SHAPE_FADE_MS: f32 = 20.0;
const SOURCE_FADE_MS: f64 = 20.0;
const LISTEN_FADE_MS: f32 = 10.0;
/// A band switched Off lets its dynamic gain go with this time constant (ms).
const OFF_RELEASE_MS: f64 = 20.0;
const Q1_BW4: f64 = 0.541_196_100_146_197; // 1 / (2 cos π/8)
const Q2_BW4: f64 = 1.306_562_964_876_376_5; // 1 / (2 cos 3π/8)

/// The control tick in samples at `sample_rate`.
#[inline]
pub fn tick_len(sample_rate: f32) -> usize {
    (sample_rate / TICK_HZ).round().max(1.0) as usize
}

/// dB → gain, exactly 1.0 at 0 dB.
#[inline]
fn gain(db: f64) -> f64 {
    if db == 0.0 {
        1.0
    } else {
        (db * (std::f64::consts::LN_10 / 20.0)).exp()
    }
}

/// The analog prototype of a band (gfx-eq's curves).
#[inline]
pub fn proto(shape: usize, q: f64, gain_db: f64) -> Analog {
    match shape {
        LOW_SHELF => Analog::low_shelf(q, gain_db),
        HIGH_SHELF => Analog::high_shelf(q, gain_db),
        _ => Analog::bell(q, gain_db),
    }
}

/// The band's effective Q: shelves held ≤ 2 (§2.2).
#[inline]
pub fn effective_q(shape: usize, q: f64) -> f64 {
    let q = q.clamp(0.1, 10.0);
    if shape == LOW_SHELF || shape == HIGH_SHELF {
        q.min(SHELF_Q_MAX)
    } else {
        q
    }
}

/// The dynamic gain target of a band (dB, signed: + = boost), §2.5. `level`: the band's reading (dB,
/// Relative or Absolute); `abs_level`: its absolute level (dBFS) for the guard. The move is the knee'd
/// slope past the threshold (moved by `sens` toward more action), capped at `range`, then scaled by
/// `amount` (%), held ≤ 30 dB; a boost never exceeds the band's height above `guard`.
#[allow(clippy::too_many_arguments)]
pub fn target_db(level: f64, abs_level: f64, mode: usize, thresh: f64, sens: f64, ratio: f64, knee: f64, range: f64, amount: f64, guard: f64) -> f64 {
    let above = mode == CUT_ABOVE || mode == BOOST_ABOVE;
    let o = if above { level - (thresh - sens) } else { (thresh + sens) - level };
    let r = 1.0 - 1.0 / ratio.max(1.0);
    let w = knee.max(0.0);
    let d = if 2.0 * o >= w {
        r * o
    } else if w > 0.0 && 2.0 * o > -w {
        r * (o + 0.5 * w).powi(2) / (2.0 * w)
    } else {
        0.0
    };
    let d = (d.min(range.max(0.0)) * amount * 0.01).clamp(0.0, MAX_GAIN_DB);
    if d == 0.0 {
        return 0.0;
    }
    match mode {
        CUT_ABOVE | CUT_BELOW => -d,
        _ => d.min((abs_level - guard).max(0.0)),
    }
}

/// The 4th-order Butterworth band-pass of a bell's width (§2.4): the two sections' centres and Q, and the
/// scale that puts the pair at unity at `f0` (as realised: prewarped bilinear sections).
pub fn bell_sections(f0: f64, q: f64, sample_rate: f64) -> ([(f64, f64); 2], f64) {
    let q = q.max(DET_Q_MIN);
    // a = p / 2Q, p = (−1 + j) / √2; s± = a ± √(a² − 1)
    let h = std::f64::consts::FRAC_1_SQRT_2 / (2.0 * q);
    let (ar, ai) = (-h, h);
    let (zr, zi) = (ar * ar - ai * ai - 1.0, 2.0 * ar * ai);
    let m = (zr * zr + zi * zi).sqrt();
    let sr = ((m + zr) * 0.5).max(0.0).sqrt();
    let si = ((m - zr) * 0.5).max(0.0).sqrt() * if zi < 0.0 { -1.0 } else { 1.0 };
    let top = TOP * sample_rate;
    let mut out = [(0.0, 0.0); 2];
    let t0 = (PI * f0.min(top) / sample_rate).tan();
    let mut mag = 1.0;
    for (k, sign) in [1.0f64, -1.0].into_iter().enumerate() {
        let (re, im) = (ar + sign * sr, ai + sign * si);
        let abs = (re * re + im * im).sqrt();
        let fc = (f0 * abs).clamp(1.0, top);
        let qs = abs / (-2.0 * re);
        out[k] = (fc, qs);
        let ti = (PI * fc / sample_rate).tan();
        let x = t0 / ti - ti / t0;
        mag *= (1.0 / (1.0 + qs * qs * x * x)).sqrt();
    }
    (out, 1.0 / mag.max(1e-12))
}

/// The lowest content of a band's detection (Hz): the bell's lower −3 dB edge, 30 Hz for a low shelf,
/// the corner for a high shelf (§2.4, the window rule).
pub fn detection_low_hz(shape: usize, f0: f64, q: f64) -> f64 {
    match shape {
        LOW_SHELF => 30.0,
        HIGH_SHELF => f0,
        _ => {
            let a = 1.0 / (2.0 * q.max(1e-3));
            f0 * ((1.0 + a * a).sqrt() - a)
        }
    }
}

/// One TPT section of a detection filter (bilinear, prewarped: detection only), output low-pass,
/// band-pass (unity at its centre) or high-pass.
#[derive(Clone, Copy, Debug, Default)]
struct Sec {
    a1: f64,
    a2: f64,
    a3: f64,
    k: f64,
    out: u8,
    ic1: f64,
    ic2: f64,
}

impl Sec {
    fn set(&mut self, out: u8, f: f64, q: f64, sr: f64) {
        let g = (PI * f.clamp(1.0, TOP * sr) / sr).tan();
        let k = 1.0 / q.max(1e-3);
        self.a1 = 1.0 / (1.0 + g * (g + k));
        self.a2 = g * self.a1;
        self.a3 = g * self.a2;
        self.k = k;
        self.out = out;
    }

    #[inline]
    fn process(&mut self, x: f64) -> f64 {
        let v3 = x - self.ic2;
        let v1 = self.a1 * self.ic1 + self.a2 * v3;
        let v2 = self.ic2 + self.a2 * self.ic1 + self.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        match self.out {
            0 => v2,
            1 => self.k * v1,
            _ => x - self.k * v1 - v2,
        }
    }
}

/// A band's detection filter: its own shape at 4th order (§2.4).
#[derive(Clone, Debug, Default)]
pub struct Det {
    s: [Sec; 3],
    n: usize,
    scale: f64,
}

impl Det {
    pub fn tune(&mut self, shape: usize, f0: f64, q: f64, sr: f64) {
        let f0 = f0.clamp(1.0, TOP * sr);
        match shape {
            LOW_SHELF => {
                self.s[0].set(0, f0, Q1_BW4, sr);
                self.s[1].set(0, f0, Q2_BW4, sr);
                self.n = 2;
                self.scale = 1.0;
            }
            HIGH_SHELF => {
                self.s[0].set(2, f0, Q1_BW4, sr);
                self.s[1].set(2, f0, Q2_BW4, sr);
                self.s[2].set(0, (4.0 * f0).min(18000.0).min(TOP * sr), std::f64::consts::FRAC_1_SQRT_2, sr);
                self.n = 3;
                self.scale = 1.0;
            }
            _ => {
                let (c, scale) = bell_sections(f0, q, sr);
                self.s[0].set(1, c[0].0, c[0].1, sr);
                self.s[1].set(1, c[1].0, c[1].1, sr);
                self.n = 2;
                self.scale = scale;
            }
        }
    }

    pub fn reset(&mut self) {
        for s in self.s.iter_mut() {
            s.ic1 = 0.0;
            s.ic2 = 0.0;
        }
    }

    #[inline]
    pub fn process(&mut self, x: f64) -> f64 {
        let mut y = x;
        for s in self.s[..self.n].iter_mut() {
            y = s.process(y);
        }
        y * self.scale
    }
}

/// The level reading (§2.4): RMS 5 ms and the peak, each tick's maximum through a sliding maximum of
/// W; the larger of 2 · mean square and peak² (the peak − 3 dB of the RMS domain), in dB re a sine's
/// peak (a sine at −18 dBFS peak reads −18).
#[derive(Clone, Debug, Default)]
struct Reader {
    ms: f64,
    tick_ms: f64,
    tick_pk: f64,
    sm_ms: SlidingMax,
    sm_pk: SlidingMax,
    db: f64,
}

impl Reader {
    fn prepare(&mut self, cap: usize) {
        self.sm_ms.prepare(cap);
        self.sm_pk.prepare(cap);
        self.reset();
    }

    fn set_window(&mut self, ticks: usize) {
        self.sm_ms.set_window(ticks);
        self.sm_pk.set_window(ticks);
    }

    fn reset(&mut self) {
        self.ms = 0.0;
        self.tick_ms = 0.0;
        self.tick_pk = 0.0;
        self.sm_ms.reset();
        self.sm_pk.reset();
        self.db = -200.0;
    }

    #[inline]
    fn feed(&mut self, u: f64, alpha: f64) {
        self.ms += alpha * (u * u - self.ms);
        if self.ms > self.tick_ms {
            self.tick_ms = self.ms;
        }
        let a = u.abs();
        if a > self.tick_pk {
            self.tick_pk = a;
        }
    }

    fn tick(&mut self) -> f64 {
        let m = self.sm_ms.next(self.tick_ms as f32) as f64;
        let pk = self.sm_pk.next(self.tick_pk as f32) as f64;
        self.tick_ms = 0.0;
        self.tick_pk = 0.0;
        let pw = (2.0 * m).max(pk * pk);
        self.db = if pw > 1e-20 { 10.0 * pw.log10() } else { -200.0 };
        self.db
    }
}

/// One band's per-channel state.
#[derive(Clone, Debug, Default)]
struct BandCh {
    svf: Svf,
    /// The previous shape during a shape crossfade.
    alt: Svf,
    det: Det,
    rd: Reader,
    /// Dynamic gain (dB, signed).
    g: f64,
    /// Total gain of the last design (NaN: none yet).
    designed: f64,
    /// At rest: the input passes, the filter runs on it.
    pass: bool,
    /// The level the gain computer read last tick, and the one held at a source change.
    level: f64,
    hold: f64,
}

/// One band.
#[derive(Clone, Debug)]
struct Band {
    ch: [BandCh; 2],
    plan: Plan,
    plan_f: f64,
    /// The shape the audio and the detector play (the last one that was not Off).
    shape: usize,
    on: bool,
    f: f64,
    q: f64,
    sc: usize,
    win: usize,
    /// Samples left of a shape crossfade.
    fade_left: u32,
    /// Ticks left of a source crossfade, and of the warm-up after the detector starts.
    sc_left: u32,
    warm: u32,
    gain_s: ExpSmoother,
    freq_s: ExpSmoother,
    q_s: OnePole,
    thresh_s: OnePole,
    ratio_s: OnePole,
    range_s: OnePole,
    att_s: OnePole,
    rel_s: OnePole,
}

impl Band {
    fn new(b: usize) -> Self {
        let d = |i: usize| PARAMS[i].default;
        Self {
            ch: Default::default(),
            plan: Plan::default(),
            plan_f: f64::NAN,
            shape: (d(p::shape(b)) as usize).max(BELL),
            on: d(p::shape(b)) as usize != OFF,
            f: d(p::freq(b)) as f64,
            q: d(p::q(b)) as f64,
            sc: d(p::sc(b)) as usize,
            win: 1,
            fade_left: 0,
            sc_left: 0,
            warm: 0,
            gain_s: ExpSmoother::new(-24.0, 24.0, 0.0),
            freq_s: ExpSmoother::new(20f32.log2(), 20000f32.log2(), d(p::freq(b)).log2()),
            q_s: OnePole::new(20.0, d(p::q(b)), 1e-6),
            thresh_s: OnePole::new(20.0, d(p::thresh(b)), 1e-5),
            ratio_s: OnePole::new(20.0, d(p::ratio(b)), 1e-5),
            range_s: OnePole::new(20.0, d(p::range(b)), 1e-5),
            att_s: OnePole::new(50.0, d(p::attack(b)), 1e-6),
            rel_s: OnePole::new(50.0, d(p::release(b)), 1e-5),
        }
    }

    #[inline]
    fn filtered(&self) -> bool {
        self.sc == SRC_BAND || self.sc == SRC_KEY_BAND
    }

    #[inline]
    fn keyed(&self) -> bool {
        self.sc == SRC_KEY_BAND || self.sc == SRC_KEY_WIDE
    }
}

/// What the meters read over the last block (§2.6): each band's dynamic gain (dB, signed, the value
/// farthest from 0 over the block and the channels) and the largest dynamic cut (dB ≥ 0).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Meters {
    pub dyn_db: [f32; BANDS],
    pub gr: f32,
}

pub struct DynEq {
    v: [f32; NP],
    sr: f32,
    nch: usize,
    tick: usize,
    tick_pos: usize,
    /// Ticks since reset (the EXP smoothers' clock at the tick rate) and samples since reset.
    ticks: u64,
    clock: u64,
    alpha: f64,
    ref_coef: f64,
    shape_fade: u32,
    sc_fade: u32,
    bands: [Band; BANDS],
    /// Full-band readers of the input and of the key, and their released references (dB).
    fb: [Reader; 2],
    kfb: [Reader; 2],
    fb_ref: [f64; 2],
    kfb_ref: [f64; 2],
    amount: ExpSmoother,
    sens: ExpSmoother,
    time: OnePole,
    knee: OnePole,
    guard: OnePole,
    link: OnePole,
    level: ExpSmoother,
    level_cache: (f32, f64),
    audition: LinearRamp,
    aud_band: usize,
    delta: LinearRamp,
    bypass: LinearRamp,
    meters: Meters,
    blk: Meters,
    /// Bypassed and settled: nothing runs, the buffers are left as they are (output = input bit for
    /// bit). Left when the bypass is switched off: bands, readers and detectors restart from rest on
    /// the current settings.
    dormant: bool,
    /// Something other than silence came in (main or key) since the last rest: until then what a patch
    /// sets lands at once (no glide, no shape crossfade, no detector warm-up).
    heard: bool,
    /// Only silence came in since reset: the bypass switches at once too.
    virgin: bool,
    dirty: bool,
    /// Samples the wake holds the bypass on the input while the bands' readers and gains, restarted
    /// from rest, catch up with the signal (see [`WAKE_MS`]).
    wake_hold: usize,
    /// The wake's unheard warm-up (ms). Public for the survey test.
    #[doc(hidden)]
    pub wake_ms: f32,
}

/// The wake's unheard warm-up (ms). Surveyed (`wake_survey`, held 110 Hz note, the dynamic cuts
/// acting): 0 ms overshoots the steady peak by 17 % and thumps 1.9 × the switch to bypass below 20 Hz
/// (the cuts attack from nothing under the fade); 10 ms 1.15 ×, 15 ms 0.8 ×, 20 ms 0.9 ×; heard within
/// 1 dB after 30 ms from 0 to 20 ms, 36 ms at 30.
const WAKE_MS: f32 = 15.0;

/// Below this peak the input and the key count as silence (−50 dBFS): the floor of what sits before
/// the pedal (a NAM model's hiss) before a patch's signal arrives (gfx-fuzz's `QUIET`).
const QUIET: f32 = 3.16e-3;

impl Default for DynEq {
    fn default() -> Self {
        Self::new()
    }
}

/// A 0 – 1 ramp's next value, raised-cosine shaped while it moves (exact 0 or 1 once settled).
#[inline]
fn ramp_shape(r: &mut LinearRamp) -> f64 {
    let v = r.next() as f64;
    if r.is_settled() {
        v
    } else {
        0.5 - 0.5 * (PI * v).cos()
    }
}

impl DynEq {
    pub fn new() -> Self {
        let d = |i: usize| PARAMS[i].default;
        let mut e = Self {
            v: core::array::from_fn(|i| PARAMS[i].default),
            sr: 48000.0,
            nch: 1,
            tick: 16,
            tick_pos: 0,
            ticks: 0,
            clock: 0,
            alpha: 0.0,
            ref_coef: 0.0,
            shape_fade: 960,
            sc_fade: 60,
            bands: core::array::from_fn(Band::new),
            fb: Default::default(),
            kfb: Default::default(),
            fb_ref: [-200.0; 2],
            kfb_ref: [-200.0; 2],
            amount: ExpSmoother::new(0.0, 200.0, d(p::AMOUNT)),
            sens: ExpSmoother::new(-24.0, 24.0, d(p::SENS)),
            time: OnePole::new(50.0, d(p::TIME), 1e-5),
            knee: OnePole::new(20.0, d(p::KNEE), 1e-5),
            guard: OnePole::new(20.0, d(p::GUARD), 1e-5),
            link: OnePole::new(20.0, d(p::LINK), 1e-5),
            level: ExpSmoother::new(-24.0, 12.0, d(p::LEVEL)),
            level_cache: (0.0, 1.0),
            audition: LinearRamp::new(LISTEN_FADE_MS, 0.0),
            aud_band: 0,
            delta: LinearRamp::new(LISTEN_FADE_MS, 0.0),
            bypass: LinearRamp::new(LISTEN_FADE_MS, 0.0),
            meters: Meters::default(),
            blk: Meters::default(),
            dormant: false,
            heard: false,
            virgin: true,
            dirty: false,
            wake_hold: 0,
            wake_ms: WAKE_MS,
        };
        e.prepare(48000.0, 512, 1);
        e
    }

    /// Bypassed and settled (tests, golem-rack's load figures).
    pub fn is_dormant(&self) -> bool {
        self.dormant
    }

    /// From rest on the current settings, as `reset`, the bypass keeping its fade and the silence so
    /// far remembered (the wake, a patch landing before any signal).
    fn restart(&mut self) {
        let (bv, virgin) = (self.bypass.value(), self.virgin);
        self.rest(true);
        self.bypass.set_immediate(bv);
        self.bypass.set_target(if self.v[p::BYPASS] >= 0.5 { 1.0 } else { 0.0 });
        self.virgin = virgin;
    }

    /// `reset`, or from rest keeping the bands' designs where their frequency did not move
    /// (`keep_plans`: the wake, a patch before any signal; a new plan is the costly part).
    fn rest(&mut self, keep_plans: bool) {
        let v = self.v;
        let sr = self.sr as f64;
        self.tick_pos = 0;
        self.ticks = 0;
        self.clock = 0;
        for b in 0..BANDS {
            let shape_p = (v[p::shape(b)].round().max(0.0) as usize).min(3);
            let band = &mut self.bands[b];
            band.on = shape_p != OFF;
            if band.on {
                band.shape = shape_p;
            }
            band.sc = (v[p::sc(b)].round().max(0.0) as usize).min(3);
            band.fade_left = 0;
            band.sc_left = 0;
            band.warm = 0;
            let g0 = if band.on { v[p::gain(b)] } else { 0.0 };
            band.gain_s.settle(g0);
            band.gain_s.reset();
            let lf = (v[p::freq(b)] as f64).min(TOP * sr).max(20.0).log2() as f32;
            band.freq_s.settle(lf);
            band.freq_s.reset();
            band.q_s.set_immediate(v[p::q(b)]);
            band.thresh_s.set_immediate(v[p::thresh(b)]);
            band.ratio_s.set_immediate(v[p::ratio(b)]);
            band.range_s.set_immediate(v[p::range(b)]);
            band.att_s.set_immediate(v[p::attack(b)]);
            band.rel_s.set_immediate(v[p::release(b)]);
            band.f = 2f64.powf(lf as f64).clamp(20.0, TOP * sr);
            band.q = effective_q(band.shape, v[p::q(b)] as f64);
            if !keep_plans {
                band.plan_f = f64::NAN;
            }
            for c in band.ch.iter_mut() {
                c.svf.reset();
                c.alt.reset();
                c.det.reset();
                c.rd.reset();
                c.g = 0.0;
                c.level = -200.0;
                c.hold = -200.0;
            }
            self.retune(b);
            let mut g = g0 as f64;
            if g.abs() < REST_DB {
                g = 0.0;
            }
            let k = self.coefs(b, g);
            for c in 0..2 {
                self.apply(b, c, k, g, true);
                self.bands[b].ch[c].pass = g == 0.0;
            }
        }
        for r in self.fb.iter_mut().chain(self.kfb.iter_mut()) {
            r.reset();
        }
        self.fb_ref = [-200.0; 2];
        self.kfb_ref = [-200.0; 2];
        self.amount.settle(v[p::AMOUNT]);
        self.amount.reset();
        self.sens.settle(v[p::SENS]);
        self.sens.reset();
        self.time.set_immediate(v[p::TIME]);
        self.knee.set_immediate(v[p::KNEE]);
        self.guard.set_immediate(v[p::GUARD]);
        self.link.set_immediate(v[p::LINK]);
        self.level.settle(v[p::LEVEL]);
        self.level.reset();
        self.level_cache = (v[p::LEVEL], gain(v[p::LEVEL] as f64));
        let a = v[p::AUDITION].round().max(0.0) as usize;
        if a > 0 {
            self.aud_band = (a - 1).min(BANDS - 1);
        }
        self.audition.set_immediate(if a > 0 { 1.0 } else { 0.0 });
        self.delta.set_immediate(if v[p::DELTA] >= 0.5 { 1.0 } else { 0.0 });
        self.bypass.set_immediate(if v[p::BYPASS] >= 0.5 { 1.0 } else { 0.0 });
        self.meters = Meters::default();
        self.blk = Meters::default();
        self.dormant = false;
        self.heard = false;
        self.virgin = true;
        self.dirty = false;
        self.wake_hold = 0;
    }

    /// The meters over the last processed block.
    pub fn meters(&self) -> Meters {
        self.meters
    }

    /// Band `b`'s current dynamic gain on channel `c` (dB, signed).
    pub fn dyn_db(&self, b: usize, c: usize) -> f64 {
        self.bands[b].ch[c].g
    }

    /// Band `b`'s last reading on channel `c` (dB, Relative or Absolute as set, linked).
    pub fn level_db(&self, b: usize, c: usize) -> f64 {
        self.bands[b].ch[c].level
    }

    /// The input's full-band reading on channel `c` (dBFS, sine-peak calibrated, before the release).
    pub fn full_db(&self, c: usize) -> f64 {
        self.fb[c].db
    }

    /// The control tick in samples.
    pub fn tick_samples(&self) -> usize {
        self.tick
    }

    /// The frozen and running reading windows of band `b` (ticks), for the bench.
    pub fn window_ticks(&self, b: usize) -> usize {
        self.bands[b].win
    }

    fn tick_rate(&self) -> f32 {
        self.sr / self.tick as f32
    }

    /// Retunes a band's plan, detectors and window to its current geometry.
    fn retune(&mut self, b: usize) {
        let sr = self.sr as f64;
        let tick_s = self.tick as f64 / sr;
        let band = &mut self.bands[b];
        if band.f != band.plan_f {
            band.plan = Plan::new(band.f, sr);
            band.plan_f = band.f;
        }
        for c in band.ch.iter_mut() {
            c.det.tune(band.shape, band.f, band.q, sr);
        }
        let w = window_secs(detection_low_hz(band.shape, band.f, band.q) as f32, 1.0) as f64;
        band.win = ((w / tick_s).ceil() as usize).max(1);
        let win = band.win;
        for c in band.ch.iter_mut() {
            c.rd.set_window(win);
        }
    }

    /// The TPT coefficients of band `b` at total gain `g` (None: no realisation, keep the last set).
    fn coefs(&self, b: usize, g: f64) -> Option<SvfCoefs> {
        let band = &self.bands[b];
        SvfCoefs::from_biquad(&band.plan.design(proto(band.shape, band.q, g)))
    }

    /// Gives band `b` on channel `c` the coefficients `k` for total gain `g`, ramped over a tick or at once.
    fn apply(&mut self, b: usize, c: usize, k: Option<SvfCoefs>, g: f64, now: bool) {
        let tick = self.tick as u32;
        let ch = &mut self.bands[b].ch[c];
        if let Some(k) = k {
            if now {
                ch.svf.set_coefs(&k);
            } else {
                ch.svf.set_coefs_ramped(&k, tick);
            }
        }
        ch.designed = g;
    }

    /// One control tick (§2.3 – 2.5).
    fn control(&mut self, nch: usize, key: bool) {
        self.ticks += 1;
        let now = self.ticks;
        let v = self.v;
        let sr = self.sr as f64;
        let tick_ms = self.tick as f64 * 1000.0 / sr;
        // globals
        if self.amount.target() != v[p::AMOUNT] {
            self.amount.set_target(v[p::AMOUNT], now);
        }
        if self.sens.target() != v[p::SENS] {
            self.sens.set_target(v[p::SENS], now);
        }
        self.time.set_target(v[p::TIME]);
        self.knee.set_target(v[p::KNEE]);
        self.guard.set_target(v[p::GUARD]);
        self.link.set_target(v[p::LINK]);
        let amount = self.amount.next() as f64;
        let sens = self.sens.next() as f64;
        let time = self.time.next() as f64 * 0.01;
        let knee = self.knee.next() as f64;
        let guard = self.guard.next() as f64;
        let link = if nch == 2 { self.link.next() as f64 * 0.01 } else { 0.0 };
        let relative = v[p::DETECT] < 0.5;
        // full-band readings (raw dB and the released reference), linked
        let rc = self.ref_coef;
        let mut fb_raw = [-200.0f64; 2];
        let mut kfb_raw = [-200.0f64; 2];
        for c in 0..nch {
            fb_raw[c] = self.fb[c].tick();
            kfb_raw[c] = if key { self.kfb[c].tick() } else { -200.0 };
        }
        let lk = |a: [f64; 2]| -> [f64; 2] {
            if link > 0.0 {
                let m = a[0].max(a[1]);
                [link * m + (1.0 - link) * a[0], link * m + (1.0 - link) * a[1]]
            } else {
                a
            }
        };
        let fb_raw = lk(fb_raw);
        let kfb_raw = lk(kfb_raw);
        let mut fb_ref = [0.0f64; 2];
        let mut kfb_ref = [0.0f64; 2];
        for c in 0..nch {
            for (raw, r) in [(fb_raw[c], &mut self.fb_ref[c]), (kfb_raw[c], &mut self.kfb_ref[c])] {
                if raw > *r {
                    *r = raw;
                } else {
                    *r += (raw - *r) * rc;
                }
            }
            fb_ref[c] = self.fb_ref[c];
            kfb_ref[c] = self.kfb_ref[c];
        }
        let c_off = 1.0 - (-tick_ms / OFF_RELEASE_MS).exp();
        let mut blk = self.blk;

        for b in 0..BANDS {
            // parameters → the band's state
            let shape_p = (v[p::shape(b)].round().max(0.0) as usize).min(3);
            let on = shape_p != OFF;
            let at_rest = self.bands[b].ch[..nch].iter().all(|c| c.pass);
            let mut geom = false;
            let mut jump = false;
            if on && shape_p != self.bands[b].shape {
                let fade = self.shape_fade;
                let band = &mut self.bands[b];
                band.shape = shape_p;
                geom = true;
                if !at_rest {
                    // crossfade from the old shape (frozen) to the new one, set at once (§2.2)
                    for c in band.ch.iter_mut() {
                        c.alt = c.svf.clone();
                    }
                    band.fade_left = fade;
                    jump = true;
                }
            }
            if on && !self.bands[b].on {
                // the detector starts from rest: no action until its reading has built up
                let band = &mut self.bands[b];
                for c in band.ch.iter_mut() {
                    c.det.reset();
                    c.rd.reset();
                }
                band.warm = band.win as u32 + (RMS_MS / tick_ms).ceil() as u32;
            }
            self.bands[b].on = on;
            let sc = (v[p::sc(b)].round().max(0.0) as usize).min(3);
            if sc != self.bands[b].sc {
                let fade = self.sc_fade;
                let band = &mut self.bands[b];
                let was_filtered = band.filtered();
                band.sc = sc;
                let restart = band.filtered() && !was_filtered;
                for c in band.ch.iter_mut() {
                    c.hold = c.level;
                    if restart {
                        c.det.reset();
                        c.rd.reset();
                    }
                }
                band.sc_left = fade;
            }
            let band = &mut self.bands[b];
            let gt = if on { v[p::gain(b)] } else { 0.0 };
            if band.gain_s.target() != gt {
                band.gain_s.set_target(gt, now);
            }
            let ft = (v[p::freq(b)] as f64).min(TOP * sr).max(20.0).log2() as f32;
            if band.freq_s.target() != ft {
                band.freq_s.set_target(ft, now);
            }
            band.q_s.set_target(v[p::q(b)]);
            band.thresh_s.set_target(v[p::thresh(b)]);
            band.ratio_s.set_target(v[p::ratio(b)]);
            band.range_s.set_target(v[p::range(b)]);
            band.att_s.set_target(v[p::attack(b)]);
            band.rel_s.set_target(v[p::release(b)]);
            let g_static = band.gain_s.next() as f64;
            let f = (2f64.powf(band.freq_s.next() as f64)).clamp(20.0, TOP * sr);
            let q = effective_q(band.shape, band.q_s.next() as f64);
            let thresh = band.thresh_s.next() as f64;
            let ratio = band.ratio_s.next() as f64;
            let range = band.range_s.next() as f64;
            let att = (band.att_s.next() as f64 * time).max(ATTACK_FLOOR_MS);
            let rel = (band.rel_s.next() as f64 * time).max(tick_ms);
            if f != band.f || q != band.q {
                band.f = f;
                band.q = q;
                geom = true;
            }
            if geom {
                self.retune(b);
            }
            let band = &mut self.bands[b];
            let c_att = 1.0 - (-tick_ms / att).exp();
            let c_rel = 1.0 - (-tick_ms / rel).exp();
            let mode = (v[p::mode(b)].round().max(0.0) as usize).min(3);

            // readings
            let mut lv = [-200.0f64; 2];
            let mut ab = [-200.0f64; 2];
            let keyed = band.keyed();
            let filtered = band.filtered();
            for c in 0..nch {
                if on && filtered {
                    let x = band.ch[c].rd.tick();
                    ab[c] = x;
                } else {
                    ab[c] = if keyed { kfb_raw[c] } else { fb_raw[c] };
                }
            }
            let ab = lk(ab);
            let full = if keyed { kfb_raw } else { fb_raw };
            let rf = if keyed { kfb_ref } else { fb_ref };
            for c in 0..nch {
                lv[c] = if filtered && relative { ab[c] - rf[c] } else { ab[c] };
                if band.sc_left > 0 {
                    let t = 1.0 - band.sc_left as f64 / self.sc_fade.max(1) as f64;
                    lv[c] = band.ch[c].hold + (lv[c] - band.ch[c].hold) * t;
                }
                band.ch[c].level = lv[c];
            }
            if band.sc_left > 0 {
                band.sc_left -= 1;
            }
            let warm = band.warm > 0;
            if warm {
                band.warm -= 1;
            }

            // gain computer and ballistics
            for c in 0..nch {
                let quiet = full[c] < FLOOR_DB;
                let tgt = if !on || warm || quiet { 0.0 } else { target_db(lv[c], ab[c], mode, thresh, sens, ratio, knee, range, amount, guard) };
                let ch = &mut band.ch[c];
                let more = tgt.abs() > ch.g.abs() && tgt * ch.g >= 0.0;
                let k = if !on {
                    c_off
                } else if more {
                    c_att
                } else {
                    c_rel
                };
                ch.g += (tgt - ch.g) * k;
                if ch.g > 0.0 {
                    // the guard holds a boost under the band's height above it at once, not at release speed
                    ch.g = ch.g.min((ab[c] - guard).max(0.0));
                }
                if tgt == 0.0 && ch.g.abs() < REST_DB {
                    ch.g = 0.0;
                }
                let gd = ch.g as f32;
                if gd.abs() > blk.dyn_db[b].abs() {
                    blk.dyn_db[b] = gd;
                }
                blk.gr = blk.gr.max(-gd);
            }

            // audio designs (a linked pair at the same gain shares one design)
            let mut last: Option<(f64, Option<SvfCoefs>)> = None;
            for c in 0..nch {
                let mut gtot = (g_static + self.bands[b].ch[c].g).clamp(-MAX_GAIN_DB, MAX_GAIN_DB);
                if gtot.abs() < REST_DB {
                    gtot = 0.0;
                }
                let ch = &self.bands[b].ch[c];
                let need = geom || ch.designed.is_nan() || (gtot - ch.designed).abs() > REDESIGN_DB || (gtot == 0.0 && ch.designed != 0.0);
                if need {
                    let k = match last {
                        Some((g, k)) if g == gtot => k,
                        _ => self.coefs(b, gtot),
                    };
                    last = Some((gtot, k));
                    self.apply(b, c, k, gtot, jump);
                    self.bands[b].ch[c].pass = false;
                } else {
                    let band = &mut self.bands[b];
                    band.ch[c].pass = band.ch[c].designed == 0.0 && band.fade_left == 0;
                }
            }
        }
        self.blk = blk;
    }
}

impl Effect for DynEq {
    fn params(&self) -> &'static [ParamInfo] {
        &PARAMS
    }

    fn prepare(&mut self, sample_rate: f32, _max_block: usize, channels: usize) {
        self.sr = sample_rate;
        self.nch = channels.clamp(1, 2);
        self.tick = tick_len(sample_rate);
        let sr = sample_rate as f64;
        let tick_ms = self.tick as f64 * 1000.0 / sr;
        self.alpha = 1.0 - (-1000.0 / (RMS_MS * sr)).exp();
        self.ref_coef = 1.0 - (-tick_ms / REF_RELEASE_MS).exp();
        self.shape_fade = (SHAPE_FADE_MS * 0.001 * sample_rate).round().max(1.0) as u32;
        self.sc_fade = (SOURCE_FADE_MS / tick_ms).ceil().max(1.0) as u32;
        let tr = self.tick_rate();
        let cap = (FULL_WINDOW_S as f64 * 1000.0 / tick_ms).ceil() as usize + 2;
        for band in self.bands.iter_mut() {
            band.gain_s.prepare(tr);
            band.freq_s.prepare(tr);
            for s in [&mut band.q_s, &mut band.thresh_s, &mut band.ratio_s, &mut band.range_s, &mut band.att_s, &mut band.rel_s] {
                s.prepare(tr);
            }
            for c in band.ch.iter_mut() {
                c.rd.prepare(cap);
            }
        }
        for r in self.fb.iter_mut().chain(self.kfb.iter_mut()) {
            r.prepare(cap);
            r.set_window(cap - 2);
        }
        self.amount.prepare(tr);
        self.sens.prepare(tr);
        for s in [&mut self.time, &mut self.knee, &mut self.guard, &mut self.link] {
            s.prepare(tr);
        }
        self.level.prepare(sample_rate);
        for r in [&mut self.audition, &mut self.delta, &mut self.bypass] {
            r.prepare(sample_rate);
        }
        self.reset();
    }

    fn reset(&mut self) {
        self.rest(false);
    }

    fn set_param(&mut self, id: &str, value: f32) {
        if let Some(i) = PARAMS.iter().position(|p| p.id == id) {
            let pi = &PARAMS[i];
            let x = value.clamp(pi.min, pi.max);
            if x != self.v[i] {
                self.v[i] = x;
                self.dirty = true;
            }
        }
    }

    fn meter(&self, id: &str) -> Option<f32> {
        match METERS.iter().position(|m| *m == id)? {
            4 => Some(self.meters.gr),
            b => Some(self.meters.dyn_db[b]),
        }
    }

    fn process(&mut self, buffers: &mut [&mut [f32]]) {
        self.process_with_key(buffers, None);
    }

    fn process_with_key(&mut self, buffers: &mut [&mut [f32]], key: Option<&[&[f32]]>) {
        let nch = buffers.len().min(self.nch);
        if nch == 0 {
            return;
        }
        let _ftz = gfx_dsp::util::FtzGuard::new();
        let n = buffers[0].len();
        let key = key.filter(|k| !k.is_empty() && k[0].len() >= n);
        let has_key = key.is_some();
        let nk = key.map_or(0, |k| k.len());
        let bypassed = self.v[p::BYPASS] >= 0.5;
        let quiet = |b: &[&mut [f32]], from: usize| {
            b[..nch].iter().all(|c| c[from..].iter().all(|x| x.abs() < QUIET)) && key.is_none_or(|k| k.iter().all(|c| c[from..n].iter().all(|x| x.abs() < QUIET)))
        };
        // ---- dormant bypass: nothing runs, the buffers are left as they are
        if self.dormant {
            if bypassed {
                self.virgin = self.virgin && quiet(buffers, 0);
                return;
            }
            // switched on: what changed meanwhile lands at once, everything restarts from rest; the
            // bypass fades 1 → 0 (10 ms) after the unheard warm-up
            self.restart();
            self.wake_hold = (self.wake_ms * 0.001 * self.sr).round() as usize;
        }
        if !self.heard && self.dirty {
            // nothing heard yet: a patch lands at once
            self.restart();
        }
        let v = self.v;
        if self.level.target() != v[p::LEVEL] {
            self.level.set_target(v[p::LEVEL], self.clock);
        }
        let a = v[p::AUDITION].round().max(0.0) as usize;
        if a > 0 {
            self.aud_band = (a - 1).min(BANDS - 1);
        }
        self.audition.set_target(if a > 0 { 1.0 } else { 0.0 });
        self.delta.set_target(if v[p::DELTA] >= 0.5 { 1.0 } else { 0.0 });
        self.bypass.set_target(if v[p::BYPASS] >= 0.5 { 1.0 } else { 0.0 });
        let ticks0 = self.ticks;
        self.blk = Meters::default();
        let alpha = self.alpha;
        let fade_len = self.shape_fade as f32;
        let aud_band = self.aud_band;
        for i in 0..n {
            if self.virgin {
                self.bypass.settle();
            }
            // ---- the bypass settled: dormant from this sample on (block-size independent)
            if bypassed && self.bypass.is_settled() {
                self.dormant = true;
                self.virgin = self.virgin && quiet(buffers, i);
                self.meters = Meters::default();
                return;
            }
            if !self.heard || self.virgin {
                let mut pk = 0.0f32;
                for c in 0..nch {
                    pk = pk.max(buffers[c][i].abs());
                }
                if let Some(k) = key {
                    for c in k {
                        pk = pk.max(c[i].abs());
                    }
                }
                self.heard = self.heard || pk >= QUIET;
                self.virgin = self.virgin && pk < QUIET;
            }
            if self.tick_pos == 0 {
                self.control(nch, has_key);
            }
            self.tick_pos += 1;
            if self.tick_pos >= self.tick {
                self.tick_pos = 0;
            }
            self.clock += 1;
            let ldb = self.level.next();
            if ldb != self.level_cache.0 {
                self.level_cache = (ldb, gain(ldb as f64));
            }
            let level = self.level_cache.1;
            let ag = ramp_shape(&mut self.audition);
            let dl = ramp_shape(&mut self.delta);
            let bp = if self.wake_hold > 0 {
                self.wake_hold -= 1;
                1.0
            } else {
                ramp_shape(&mut self.bypass)
            };
            for c in 0..nch {
                let x = buffers[c][i];
                let xd = x as f64;
                let kx = match key {
                    Some(k) => k[c.min(nk - 1)][i] as f64,
                    None => 0.0,
                };
                self.fb[c].feed(xd, alpha);
                if has_key {
                    self.kfb[c].feed(kx, alpha);
                }
                // detection
                let mut au = 0.0f64;
                for b in 0..BANDS {
                    let band = &mut self.bands[b];
                    let src = if band.keyed() { kx } else { xd };
                    let listen = ag > 0.0 && aud_band == b;
                    let filtered = band.filtered();
                    if band.on && filtered {
                        let u = band.ch[c].det.process(src);
                        band.ch[c].rd.feed(u, alpha);
                        if listen {
                            au = u;
                        }
                    } else if listen {
                        au = if filtered { band.ch[c].det.process(src) } else { src };
                    }
                }
                // audio: the bands in series
                let mut y = x;
                for band in self.bands.iter_mut() {
                    let ch = &mut band.ch[c];
                    if band.fade_left > 0 {
                        let t = 1.0 - band.fade_left as f32 / fade_len;
                        let yo = ch.alt.process(y);
                        let yn = ch.svf.process(y);
                        y = yo + (yn - yo) * t;
                    } else if ch.pass {
                        let _ = ch.svf.process(y);
                    } else {
                        y = ch.svf.process(y);
                    }
                }
                if level == 1.0 && dl == 0.0 && ag == 0.0 && bp == 0.0 {
                    buffers[c][i] = y;
                    continue;
                }
                let mut out = y as f64 * level;
                if dl > 0.0 {
                    out = out * (1.0 - dl) + dl * (y as f64 - xd) * level;
                }
                if ag > 0.0 {
                    out = out * (1.0 - ag) + ag * au;
                }
                buffers[c][i] = if bp == 0.0 { out as f32 } else { (bp * xd + (1.0 - bp) * out) as f32 };
            }
            for band in self.bands.iter_mut() {
                if band.fade_left > 0 {
                    band.fade_left -= 1;
                }
            }
        }
        if self.ticks != ticks0 {
            self.meters = self.blk;
        }
    }
}
