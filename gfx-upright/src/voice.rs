// SPDX-License-Identifier: GPL-3.0-or-later
//! One voicing's audio stages (README §2.3 – 2.7), run twice during a 30 ms model / pickup crossfade:
//! source → attack shelves → growl → note shaper (4-band tree, per-band time law) → (+ slap) → body.

use crate::control::{Kind, LAW_N, XOVER};
use crate::{Body as BodyKind, Voicing, POSITION_X, VOICINGS};
use gfx_acoustic::{emf_biquad, GUITARS};
use gfx_dsp::body::{Body, FirstOrder};
use gfx_dsp::crossover::{Order, Tree};
use gfx_dsp::matched;
use gfx_dsp::svf::{tan_fast, OnePoleTpt, Svf, SvfMode};
use std::f64::consts::PI;

/// The bass's open strings' wave speed (m/s, README §2.3): 2 · 0.864 m · 63.6 Hz.
pub const BASS_STRING_SPEED: f64 = 109.9;
/// The position shelf's integrator bound (Hz), and the sound-hole reference of the Acoustic Bass (Hz).
pub const POS_POLE_HZ: f64 = 25.0;
pub const SOUND_HOLE_HZ: f64 = 46.0;
/// The pluck shelf (README §1.2): +0.6 dB below, −3.9 dB above, centre 150 Hz.
pub const PLUCK_LO_DB: f64 = 0.6;
pub const PLUCK_HI_DB: f64 = -3.9;
pub const PLUCK_HZ: f64 = 150.0;
/// The shortening's cap (dB): the gate's fallback lowers it to 24 (README §2.11).
pub const DEPTH_CAP_DB: f64 = 48.0;
/// The lengthening's cap (dB) and its margin over the floor (dB).
pub const LENGTHEN_CAP_DB: f64 = 9.0;
pub const LENGTHEN_MARGIN_DB: f64 = 12.0;
/// Below floor + this the shortening is held (dB).
pub const HOLD_MARGIN_DB: f64 = 6.0;
/// Re-arm ramps (s).
pub const PICK_RETURN_S: f64 = 0.003;
pub const LEGATO_RETURN_S: f64 = 0.020;
/// The band rule's dead zone and full-scale rise (dB).
pub const BAND_DEAD_DB: f32 = 2.0;
pub const BAND_FULL_DB: f32 = 6.0;
/// The attack shelves' corners (Hz).
pub const ATT_HI_HZ: f64 = 1200.0;
pub const ATT_LO_HZ: f64 = 180.0;

/// The position shelf's corner f_x = c / (2 √2 π x_p) (Hz).
pub fn position_corner_hz(x: f64) -> f64 {
    BASS_STRING_SPEED / (2.0 * std::f64::consts::SQRT_2 * PI * x)
}

#[inline]
fn db(x: f64) -> f64 {
    10f64.powf(x / 20.0)
}

/// A biquad, transposed direct form II, f64.
#[derive(Clone, Copy, Debug)]
struct Bq {
    b: [f64; 3],
    a: [f64; 2],
    s: [f64; 2],
}

impl Bq {
    const IDENTITY: Bq = Bq { b: [1.0, 0.0, 0.0], a: [0.0, 0.0], s: [0.0; 2] };
    fn from(m: matched::Biquad) -> Self {
        Self { b: [m.b0, m.b1, m.b2], a: [m.a1, m.a2], s: [0.0; 2] }
    }
    #[inline]
    fn process(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.s[0];
        self.s[0] = self.b[1] * x - self.a[0] * y + self.s[1];
        self.s[1] = self.b[2] * x - self.a[1] * y;
        y
    }

    fn reset(&mut self) {
        self.s = [0.0; 2];
    }
}

/// The source (README §2.3): EMF inverse, position shelf to the bridge force (or the sound-hole
/// reference for the Acoustic Bass), pluck shelf, string tilt. Identity on the body-less models.
#[derive(Clone, Debug)]
pub struct Source {
    pub on: bool,
    emf: Bq,
    pos: FirstOrder,
    pluck: Option<(FirstOrder, f64)>,
    tilt: Option<Svf>,
}

impl Default for Source {
    fn default() -> Self {
        Self { on: false, emf: Bq::IDENTITY, pos: FirstOrder::default(), pluck: None, tilt: None }
    }
}

impl Source {
    pub fn new(model: usize, pickup: usize, pos: usize, fs: f64) -> Self {
        let v = &VOICINGS[model];
        if v.body == BodyKind::None {
            return Self::default();
        }
        let mut s = Self { on: true, ..Self::default() };
        // Piezo: the DI is a force already (identity)
        if pickup < GUITARS.len() {
            let g = &GUITARS[pickup];
            if g.l > 0.0 {
                s.emf = Bq::from(emf_biquad(g, fs));
            }
            let fx = position_corner_hz(POSITION_X[pos.min(POSITION_X.len() - 1)]);
            let pole = if v.body == BodyKind::Jumbo { SOUND_HOLE_HZ } else { POS_POLE_HZ };
            s.pos = FirstOrder::new(fx, pole, fs);
        } else {
            s.pos = FirstOrder::new(1.0, 1.0, fs);
        }
        if v.pluck {
            let r = db((PLUCK_LO_DB - PLUCK_HI_DB) / 2.0);
            s.pluck = Some((FirstOrder::new(PLUCK_HZ * r, PLUCK_HZ / r, fs), db(PLUCK_HI_DB)));
        }
        if v.tilt_db != 0.0 {
            let mut f = Svf::new();
            f.set(SvfMode::HighShelf, 1200.0, std::f32::consts::FRAC_1_SQRT_2, v.tilt_db as f32, fs as f32);
            s.tilt = Some(f);
        }
        s
    }

    #[inline]
    pub fn process(&mut self, x: f64) -> f64 {
        if !self.on {
            return x;
        }
        let mut y = self.pos.process(self.emf.process(x));
        if let Some((f, k)) = self.pluck.as_mut() {
            y = f.process(y) * *k;
        }
        if let Some(t) = self.tilt.as_mut() {
            y = t.process(y as f32) as f64;
        }
        y
    }

    pub fn reset(&mut self) {
        self.emf.reset();
        self.pos.reset();
        if let Some((f, _)) = self.pluck.as_mut() {
            f.reset();
        }
        if let Some(t) = self.tilt.as_mut() {
            t.reset();
        }
    }
}

/// The growl's TPT SVF peak y = x + (A − 1) · k · v₁ (README §2.5), coefficients ramped over 16 samples.
#[derive(Clone, Copy, Debug, Default)]
pub struct Growl {
    ic1: f64,
    ic2: f64,
    c: [f64; 4],
    st: [f64; 4],
    left: u32,
}

impl Growl {
    /// As new: states and coefficients (the first growl tick after a reset ramps from the same place
    /// as in a fresh instance).
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// New target: centre (Hz), Q, gain (dB), over `n` samples.
    pub fn set(&mut self, fc: f64, q: f64, gain_db: f64, fs: f64, n: u32, ramp: bool) {
        let g = tan_fast(PI * (fc / fs).min(0.45));
        let k = 1.0 / q;
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        let m1 = (db(gain_db) - 1.0) * k;
        let t = [a1, a2, a3, m1];
        if ramp && n > 0 {
            for i in 0..4 {
                self.st[i] = (t[i] - self.c[i]) / n as f64;
            }
            self.left = n;
        } else {
            self.c = t;
            self.left = 0;
        }
    }

    #[inline]
    pub fn process(&mut self, x: f64) -> f64 {
        if self.left > 0 {
            self.left -= 1;
            for i in 0..4 {
                self.c[i] += self.st[i];
            }
        }
        let [a1, a2, a3, m1] = self.c;
        let v3 = x - self.ic2;
        let v1 = a1 * self.ic1 + a2 * v3;
        let v2 = self.ic2 + a2 * self.ic1 + a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        x + m1 * v1
    }
}

/// The note shaper's state (README §2.6): per band the reduction r_b (dB) and its hold timer, the
/// re-arm ramp, and the band gains ramped between law ticks.
#[derive(Clone, Copy, Debug, Default)]
pub struct Shaper {
    pub r: [f64; 4],
    /// the gains' targets at the last tick (the ramps end exactly there)
    gt: [f64; 4],
    timer: [u32; 4],
    ret_from: [f64; 4],
    ret_pos: u32,
    ret_len: u32,
    g: [f64; 4],
    gs: [f64; 4],
}

impl Shaper {
    pub fn reset(&mut self) {
        *self = Self { g: [1.0; 4], gt: [1.0; 4], ..Self::default() };
    }

    pub fn gains_db(&self) -> [f64; 4] {
        [-self.r[0], -self.r[1], -self.r[2], -self.r[3]]
    }

    /// One law tick (every [`LAW_N`] samples). `rho` dB / s per band, `hold_n` samples, `floor` dBFS.
    #[allow(clippy::too_many_arguments)]
    pub fn tick(&mut self, ev: Option<Kind>, e_db: &[f32; 4], delta: &[f32; 4], rho: &[f64; 4], hold_n: u32, floor: f32, fs: f64) {
        let n = LAW_N as u32;
        let dt = LAW_N as f64 / fs;
        if let Some(k) = ev {
            let len = if k == Kind::Pick { PICK_RETURN_S } else { LEGATO_RETURN_S };
            self.ret_len = ((len * fs) as u32).max(n);
            self.ret_pos = 0;
            self.ret_from = self.r;
            self.timer = [hold_n; 4];
        }
        let returning = self.ret_len > 0;
        let floor = floor as f64;
        for b in 0..4 {
            // the band rule: new energy re-opens the band in proportion (2 – 6 dB)
            let d = delta[b];
            if d > BAND_DEAD_DB {
                let f = ((d - BAND_DEAD_DB) / (BAND_FULL_DB - BAND_DEAD_DB)).clamp(0.0, 1.0) as f64;
                self.r[b] *= 1.0 - f;
                self.ret_from[b] *= 1.0 - f;
                if d >= BAND_FULL_DB {
                    self.timer[b] = hold_n;
                }
            }
            let e = e_db[b] as f64;
            if returning {
                let u = ((self.ret_pos + n) as f64 / self.ret_len as f64).min(1.0);
                let rc = 0.5 - 0.5 * (PI * u).cos();
                self.r[b] = self.ret_from[b] * (1.0 - rc);
            } else if self.timer[b] > 0 {
                self.timer[b] = self.timer[b].saturating_sub(n);
            } else if rho[b] > 0.0 {
                if e >= floor + HOLD_MARGIN_DB {
                    self.r[b] = (self.r[b] + rho[b] * dt).min(DEPTH_CAP_DB);
                }
            } else if rho[b] < 0.0 {
                self.r[b] = (self.r[b] + rho[b] * dt).max(-LENGTHEN_CAP_DB);
            }
            // a lengthening never lifts the band closer than 12 dB to the floor
            if self.r[b] < 0.0 {
                let room = (e - floor - LENGTHEN_MARGIN_DB).max(0.0);
                self.r[b] = self.r[b].max(-room);
            }
            let target = db(-self.r[b]);
            self.g[b] = self.gt[b];
            self.gt[b] = target;
            self.gs[b] = (target - self.g[b]) / n as f64;
        }
        if returning {
            self.ret_pos += n;
            if self.ret_pos >= self.ret_len {
                self.ret_len = 0;
            }
        }
    }

    #[inline]
    pub fn apply(&mut self, bands: &[f64; 4]) -> f64 {
        let mut y = 0.0;
        for b in 0..4 {
            self.g[b] += self.gs[b];
            y += self.g[b] * bands[b];
        }
        y
    }

}

/// One voicing's running stages.
#[derive(Clone, Debug)]
pub struct Voice {
    pub model: usize,
    pub pickup: usize,
    pub pos: usize,
    pub src: Source,
    att_lo: OnePoleTpt,
    att_hi: OnePoleTpt,
    g_lo: OnePoleCoef,
    att_gain: [f64; 2],
    att_target: [f64; 2],
    att_step: [f64; 2],
    pub growl: Growl,
    pub tree: Tree,
    bands: [f64; 4],
    pub sh: Shaper,
    pub body: Body,
    rad: Svf,
    top: Svf,
    pz_bell: Svf,
}

/// The two attack shelves' fixed coefficients.
#[derive(Clone, Copy, Debug, Default)]
struct OnePoleCoef {
    lo: f64,
    hi: f64,
}

impl Default for Voice {
    fn default() -> Self {
        Self {
            model: 0,
            pickup: 0,
            pos: 0,
            src: Source::default(),
            att_lo: OnePoleTpt::default(),
            att_hi: OnePoleTpt::default(),
            g_lo: OnePoleCoef::default(),
            att_gain: [1.0; 2],
            att_target: [1.0; 2],
            att_step: [0.0; 2],
            growl: Growl::default(),
            tree: Tree::new(Order::Lr8, 4),
            bands: [0.0; 4],
            sh: Shaper { g: [1.0; 4], gt: [1.0; 4], ..Shaper::default() },
            body: Body::default(),
            rad: Svf::new(),
            top: Svf::new(),
            pz_bell: Svf::new(),
        }
    }
}

impl Voice {
    pub fn prepare(&mut self, fs: f32, taps: usize, channels: usize) {
        self.tree.prepare(fs, 0.0);
        for (k, f) in XOVER.iter().enumerate() {
            self.tree.set_freq_now(k, *f);
        }
        self.g_lo = OnePoleCoef { lo: OnePoleTpt::coef(ATT_LO_HZ, fs as f64), hi: OnePoleTpt::coef(ATT_HI_HZ, fs as f64) };
        self.body.prepare(fs as f64, taps, channels);
        self.rad.set(SvfMode::HighPass, 50.0, 0.7, 0.0, fs);
        self.pz_bell.set(SvfMode::Bell, 2000.0, 1.2, 4.0, fs);
    }

    pub fn voicing(&self) -> &'static Voicing {
        &VOICINGS[self.model]
    }

    /// Sets the structure (model, pickup, position): the source rebuilt; the body is loaded by the caller.
    pub fn configure(&mut self, model: usize, pickup: usize, pos: usize, fs: f64) {
        self.model = model;
        self.pickup = pickup;
        self.pos = pos;
        self.src = Source::new(model, pickup, pos, fs);
        self.rad.reset();
        self.pz_bell.reset();
    }

    pub fn reset(&mut self) {
        self.att_lo.reset();
        self.att_hi.reset();
        self.att_gain = [1.0; 2];
        self.att_target = [1.0; 2];
        self.att_step = [0.0; 2];
        self.src.reset();
        self.growl.reset();
        self.tree.reset();
        self.sh.reset();
        self.body.reset();
        self.rad.reset();
        self.top.reset();
        self.pz_bell.reset();
    }

    /// The running states of `o` (an incoming voice starts warm: tree, growl, attack, shaper).
    pub fn copy_state_from(&mut self, o: &Voice) {
        self.tree.clone_from(&o.tree);
        self.growl = o.growl;
        self.att_lo = o.att_lo;
        self.att_hi = o.att_hi;
        self.att_gain = o.att_gain;
        self.att_target = o.att_target;
        self.att_step = o.att_step;
        self.sh = o.sh;
        self.top.clone_from(&o.top);
    }

    /// The attack shelves' gains (dB) for the next `n` samples.
    pub fn set_attack(&mut self, hi_db: f64, lo_db: f64, n: u32) {
        let t = [db(hi_db), db(lo_db)];
        for i in 0..2 {
            self.att_gain[i] = self.att_target[i];
            self.att_target[i] = t[i];
            self.att_step[i] = (t[i] - self.att_gain[i]) / n as f64;
        }
    }

    pub fn set_top(&mut self, db_gain: f32, fs: f32) {
        self.top.set(SvfMode::HighShelf, 2500.0, std::f32::consts::FRAC_1_SQRT_2, db_gain, fs);
    }

    /// Source, `top`, attack, growl: the string before the shaper.
    #[inline]
    pub fn string(&mut self, x: f64, growl_u: f64, top_on: bool) -> f64 {
        let mut f = self.src.process(x);
        if top_on {
            f = self.top.process(f as f32) as f64;
        }
        // attack shelves: y = x + (g_hi − 1)·hp + (g_lo − 1)·lp (TPT one-poles, gains ramped)
        self.att_gain[0] += self.att_step[0];
        self.att_gain[1] += self.att_step[1];
        let (gh, gl) = (self.att_gain[0], self.att_gain[1]);
        if gh != 1.0 || gl != 1.0 || self.att_step[0] != 0.0 || self.att_step[1] != 0.0 {
            let lp_hi = self.att_hi.low(f, self.g_lo.hi);
            let lp_lo = self.att_lo.low(f, self.g_lo.lo);
            f = f + (gh - 1.0) * (f - lp_hi) + (gl - 1.0) * lp_lo;
        } else {
            // keep the one-poles warm, so a later attack starts from the signal's state
            self.att_hi.low(f, self.g_lo.hi);
            self.att_lo.low(f, self.g_lo.lo);
        }
        if growl_u > 0.0 {
            let y = self.growl.process(f);
            f = if growl_u >= 1.0 { y } else { f + (y - f) * growl_u };
        }
        f
    }

    /// The note shaper: the tree's bands through the gains, crossfaded with the unsplit string by `u`
    /// (the 20 ms on / off fade of `decay`).
    #[inline]
    pub fn shape(&mut self, f: f64, u: f64) -> f64 {
        if u <= 0.0 {
            return f;
        }
        self.tree.process(f, &mut self.bands);
        let y = self.sh.apply(&self.bands);
        if u >= 1.0 {
            y
        } else {
            f + (y - f) * u
        }
    }

    /// The body (acoustic models): modal × gain + FIR per channel, the radiation high-pass (upright
    /// table), the piezo voice blended in. Returns the two channels.
    #[inline]
    pub fn radiate(&mut self, f: f64, body_g: f64, piezo: f64, nch: usize) -> [f64; 2] {
        let v = &VOICINGS[self.model];
        if v.body == BodyKind::None {
            return [f, f];
        }
        let (m, h) = self.body.process(f);
        let mut y = [m[0] * body_g + h[0], m[1] * body_g + h[1]];
        if v.body == BodyKind::Upright {
            // one high-pass on the mono sum when the channels share the modes: both channels carry it
            let d = y[1] - y[0];
            let a = self.rad.process(y[0] as f32) as f64;
            y = [a, a + if nch == 2 { d } else { 0.0 }];
        }
        if piezo > 0.0 {
            let pz = self.pz_bell.process(f as f32) as f64 * crate::PIEZO_MATCH;
            let norm = 1.0 / (1.0 + piezo * piezo).sqrt();
            y = [(y[0] + piezo * pz) * norm, (y[1] + piezo * pz) * norm];
        } else {
            self.pz_bell.process(f as f32);
        }
        if nch == 1 {
            y[1] = y[0];
        }
        y
    }
}
