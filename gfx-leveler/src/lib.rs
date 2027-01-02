// SPDX-License-Identifier: GPL-3.0-or-later
//! gfx-leveler — golem's leveler (design: README.md): a zero-latency gain rider that holds a voice at
//! a target loudness while it sings, and holds the gain in the gaps.
//!
//! - **Detector** (§2.2): K-weighting (gfx-dsp `loudness`, f64) then `hpf` (gfx-dsp
//!   `sidechain::ScFilter`) on the measurement only; stereo reads the **mean** of the channels' mean
//!   squares, so dual mono reads as mono.
//! - **Levels** (§2.3), at a control tick of round(fs / 1,500) samples: the fast level L_f (one-pole
//!   20 ms) for the voice detector; the voice loudness V, a mean square whose clock runs only while the
//!   voice is active (`integ`, ÷ k in the phrase catch).
//! - **Voice activity** (§2.4): L_f > `floor`, L_f > V − `window`, voiced (YIN, gfx-dsp `detect`,
//!   70 – 1,000 Hz, hop 64 decimated samples: `clarity()` > 1 − c_v and `period_hz()` in range;
//!   `detect` Level skips it), all held 40 ms. A 150 ms hangover for the meter and to finish the step.
//! - **Ride** (§2.5 – 2.6): g* = clamp(`amount` · (target_eff − V), −`cut`, +`boost`); g moves toward
//!   it at τ = `time` (÷ `cut_rate` when cutting, ÷ k in the 0.8 s ride catch, never under 50 ms by
//!   the catch) only while active; `pause` Hold or Return (to 0 dB at 2 dB / s after 4 s); `freeze`
//!   holds g and V.
//! - **Key** (§2.8): the key's K-weighted short-term loudness M (τ 1.5 s, gated at −60 LUFS) moves the
//!   target by `music` toward M + `above`. Inert until a key has been heard for 3 s.
//! - **Audio path** (§2.1): one multiply by G = 10^((g + output) / 20), G interpolated linearly across
//!   each tick. Zero latency. A gain of exactly 0 dB with `output` 0 skips the multiply (bit-exact).
//!   `bypass` crossfades 10 ms while the detector and the ride keep running; settled, the audio path is
//!   idle (the input bit for bit), the analysis runs on by design (README §2.7, "Dormant bypass").
//!
//! Real-time safe, deterministic, block-size independent.

#![allow(clippy::needless_range_loop)]

#[cfg(feature = "plugin")]
pub mod plugin;

pub mod sung;

#[cfg(test)]
mod tests;

use gfx_dsp::detect::PitchDetector;
use gfx_dsp::exp_smooth::ExpSmoother;
use gfx_dsp::loudness::{lufs, ms_of_lufs, KWeighting, MeanSquare};
use gfx_dsp::sidechain::ScFilter;
use gfx_dsp::smooth::LinearRamp;
use gfx_dsp::{Effect, ParamInfo};

pub const NP: usize = 19;

pub static PARAMS: [ParamInfo; NP] = [
    ParamInfo::float("target", "Target", -40.0, -6.0, -18.0),
    ParamInfo::float("time", "Ride Time", 100.0, 5000.0, 700.0),
    ParamInfo::float("boost", "Max Boost", 0.0, 24.0, 6.0),
    ParamInfo::float("cut", "Max Cut", 0.0, 24.0, 12.0),
    ParamInfo::enumeration("detect", "Detect", 2, 0),
    ParamInfo::boolean("freeze", "Freeze", false),
    ParamInfo::float("amount", "Amount", 0.0, 100.0, 100.0),
    ParamInfo::float("cut_rate", "Cut Speed", 100.0, 400.0, 200.0),
    ParamInfo::float("catch", "Phrase Catch", 0.0, 100.0, 60.0),
    ParamInfo::enumeration("pause", "In Pauses", 2, 0),
    ParamInfo::float("integ", "Loudness Time", 100.0, 3000.0, 400.0),
    ParamInfo::float("window", "Voice Window", 6.0, 40.0, 18.0),
    ParamInfo::float("floor", "Floor", -80.0, -20.0, -50.0),
    ParamInfo::float("voicing", "Voicing", 0.0, 100.0, 50.0),
    ParamInfo::float("hpf", "Detector Low Cut", 0.0, 500.0, 100.0),
    ParamInfo::float("music", "Music Follow", 0.0, 100.0, 0.0),
    ParamInfo::float("above", "Over the Band", -12.0, 12.0, 3.0),
    ParamInfo::float("output", "Output", -12.0, 12.0, 0.0).with_exp(),
    ParamInfo::boolean("bypass", "Bypass", false),
];

pub mod p {
    pub const TARGET: usize = 0;
    pub const TIME: usize = 1;
    pub const BOOST: usize = 2;
    pub const CUT: usize = 3;
    pub const DETECT: usize = 4;
    pub const FREEZE: usize = 5;
    pub const AMOUNT: usize = 6;
    pub const CUT_RATE: usize = 7;
    pub const CATCH: usize = 8;
    pub const PAUSE: usize = 9;
    pub const INTEG: usize = 10;
    pub const WINDOW: usize = 11;
    pub const FLOOR: usize = 12;
    pub const VOICING: usize = 13;
    pub const HPF: usize = 14;
    pub const MUSIC: usize = 15;
    pub const ABOVE: usize = 16;
    pub const OUTPUT: usize = 17;
    pub const BYPASS: usize = 18;
}

/// `detect` option labels (enum order, final: append only).
pub const DETECTS: [&str; 2] = ["Voice", "Level"];
/// `pause` option labels (enum order, final).
pub const PAUSES: [&str; 2] = ["Hold", "Return"];

const MAX_CH: usize = 2;
/// Control ticks per second (§2.1): 32 samples at 48 kHz.
const TICK_HZ: f32 = 1500.0;
/// The fast level's time constant (s).
const FAST_TAU: f64 = 0.020;
/// Confirmation (s): the three tests must hold this long before a tick counts.
const CONFIRM_S: f64 = 0.040;
/// Hangover (s): the meter's, and the time the ride may finish its step.
const HANG_S: f64 = 0.150;
/// Inactivity (s) after which the next phrase is caught.
const CATCH_GAP_S: f64 = 0.600;
/// The catch's length (s, active time): the loudness's, then the ride's.
const CATCH_V_S: f64 = 0.400;
const CATCH_RIDE_S: f64 = 0.800;
/// The catch never brings a time constant under this (s).
const TAU_FLOOR: f64 = 0.050;
/// Return: delay (s) and rate (dB / s).
const RETURN_AFTER_S: f64 = 4.0;
const RETURN_DB_S: f64 = 2.0;
/// YIN's range (Hz) and hop (decimated samples).
const F_LO: f32 = 70.0;
const F_HI: f32 = 1000.0;
const YIN_HOP: usize = 64;
/// The key: short-term τ (s), its gate (LUFS), the time it must be heard before music follow acts (s).
const KEY_TAU: f64 = 1.5;
const KEY_GATE: f64 = -60.0;
const KEY_SEEN_S: f64 = 3.0;
/// target_eff's clamp (LUFS).
const TARGET_LO: f64 = -40.0;
const TARGET_HI: f64 = -6.0;
/// Below this peak the input and the key count as silence (−50 dBFS): the floor of what sits before the
/// pedal (a NAM model's hiss) before a patch's signal arrives (gfx-fuzz's `QUIET`).
const QUIET: f32 = 3.16e-3;

#[inline]
fn idx(v: f32, n: usize) -> usize {
    (v.round().max(0.0) as usize).min(n - 1)
}

pub struct Leveler {
    v: [f32; NP],
    sr: f32,
    nch: usize,
    ctl: u32,
    dt: f64,
    clock: u64,
    // detector
    kw: [KWeighting; MAX_CH],
    sc: [ScFilter; MAX_CH],
    hpf_set: f32,
    pitch: PitchDetector,
    floor_set: f32,
    acc: f64,
    n_acc: u32,
    // key
    kkw: [KWeighting; MAX_CH],
    kacc: f64,
    key_fast: f64,
    key_m: MeanSquare,
    key_heard: f64,
    // levels
    fast: f64,
    voice: MeanSquare,
    // VAD
    on_t: f64,
    active: bool,
    hang: f64,
    inactive: f64,
    active_t: f64,
    // ride
    g: f64,
    g_star: f64,
    target_eff: f64,
    // audio gain: linear ride gain interpolated across the tick
    gl: f64,
    gl_step: f64,
    gl_left: u32,
    out_db: ExpSmoother,
    out_lin: f64,
    bypass_g: LinearRamp,
    // meters (published per block)
    m_ride: f32,
    m_loud: f32,
    m_state: bool,
    /// active ticks since reset (test witness)
    active_ticks: u64,
    /// the last tick's fast level (LUFS; test witness)
    last_lf: f64,
    /// Something other than silence came in (main or key) since reset: until then what a patch sets
    /// lands at once (`output` without its glide, `target` as V's starting point).
    heard: bool,
    /// Only silence came in since reset: the bypass switches at once too.
    virgin: bool,
    dirty: bool,
}

impl Default for Leveler {
    fn default() -> Self {
        Self::new()
    }
}

impl Leveler {
    pub fn new() -> Self {
        let v: [f32; NP] = core::array::from_fn(|i| PARAMS[i].default);
        let mut s = Self {
            v,
            sr: 48000.0,
            nch: 1,
            ctl: 32,
            dt: 32.0 / 48000.0,
            clock: 0,
            kw: Default::default(),
            sc: Default::default(),
            hpf_set: f32::NAN,
            pitch: PitchDetector::default(),
            floor_set: f32::NAN,
            acc: 0.0,
            n_acc: 0,
            kkw: Default::default(),
            kacc: 0.0,
            key_fast: 1e-20,
            key_m: MeanSquare::default(),
            key_heard: 0.0,
            fast: 1e-20,
            voice: MeanSquare::default(),
            on_t: 0.0,
            active: false,
            hang: 0.0,
            inactive: 1e9,
            active_t: 0.0,
            g: 0.0,
            g_star: 0.0,
            target_eff: -18.0,
            gl: 1.0,
            gl_step: 0.0,
            gl_left: 0,
            out_db: ExpSmoother::new(-12.0, 12.0, 0.0),
            out_lin: 1.0,
            bypass_g: LinearRamp::new(10.0, 1.0),
            m_ride: 0.0,
            m_loud: -18.0,
            m_state: false,
            active_ticks: 0,
            last_lf: -200.0,
            heard: false,
            virgin: true,
            dirty: false,
        };
        s.prepare_inner(48000.0, 1);
        s.reset_inner();
        s
    }

    // ---- witnesses and meters ----

    /// `ride` meter: the gain applied now (dB), without `output`.
    pub fn ride_db(&self) -> f32 {
        self.m_ride
    }

    /// `loud` meter: V, the voice loudness being levelled (LUFS, held in pauses).
    pub fn loud_lufs(&self) -> f32 {
        self.m_loud
    }

    /// `state` meter: voice active (with the 150 ms hangover).
    pub fn voice_state(&self) -> bool {
        self.m_state
    }

    /// Whether the last tick counted (no hangover; test witness).
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// The last tick's detector readings: fast level (LUFS), YIN clarity and frequency (test witness).
    pub fn detector(&self) -> (f64, f32, f32) {
        (self.last_lf, self.pitch.clarity(), self.pitch.candidates()[0].0)
    }

    /// Active ticks since reset (test witness).
    pub fn active_ticks(&self) -> u64 {
        self.active_ticks
    }

    /// The target in use (LUFS): `target`, moved by the key's music follow.
    pub fn target_eff(&self) -> f64 {
        self.target_eff
    }

    /// The key's short-term loudness (LUFS), once heard (test witness).
    pub fn key_lufs(&self) -> Option<f64> {
        (self.key_heard >= KEY_SEEN_S).then(|| self.key_m.lufs())
    }

    /// Bypassed and settled: the audio path is idle (output = input bit for bit). The detector, VAD
    /// and ride run on by design (README §2.7: the gain is right the moment the pedal is engaged, and
    /// golem's learn reads `loud`).
    pub fn is_dormant(&self) -> bool {
        self.bypass_g.target() == 0.0 && self.bypass_g.is_settled()
    }

    /// A patch landing before any signal: `output` at once, V and the target in use on `target` (what
    /// reset gives; nothing was learned yet).
    fn land(&mut self) {
        let o = self.out_db.target();
        self.out_db.settle(o);
        self.out_db.reset();
        self.out_lin = 10f64.powf(self.out_db.value() as f64 / 20.0);
        let target = self.v[p::TARGET].clamp(-40.0, -6.0) as f64;
        self.voice.set(ms_of_lufs(target));
        self.target_eff = target;
        self.m_loud = target as f32;
        self.dirty = false;
    }

    /// The control tick (samples).
    pub fn tick_samples(&self) -> u32 {
        self.ctl
    }

    fn prepare_inner(&mut self, sample_rate: f32, channels: usize) {
        self.sr = sample_rate;
        self.nch = channels.clamp(1, MAX_CH);
        self.ctl = (sample_rate / TICK_HZ).round().max(1.0) as u32;
        self.dt = self.ctl as f64 / sample_rate as f64;
        for k in self.kw.iter_mut().chain(self.kkw.iter_mut()) {
            k.prepare(sample_rate);
        }
        self.pitch.prepare_range(sample_rate, F_LO, F_HI, false);
        self.pitch.set_hop(YIN_HOP);
        self.out_db.prepare(sample_rate);
        self.bypass_g.prepare(sample_rate);
        self.hpf_set = f32::NAN;
        self.floor_set = f32::NAN;
        self.update_detector_settings();
    }

    fn update_detector_settings(&mut self) {
        let hpf = self.v[p::HPF].clamp(0.0, 500.0);
        if hpf != self.hpf_set {
            self.hpf_set = hpf;
            for s in self.sc.iter_mut() {
                s.set(hpf, ScFilter::LP_OFF_HZ, self.sr);
            }
        }
        let floor = self.v[p::FLOOR].clamp(-80.0, -20.0);
        if floor != self.floor_set {
            self.floor_set = floor;
            self.pitch.set_floor(floor - 10.0);
        }
    }

    fn reset_inner(&mut self) {
        for k in self.kw.iter_mut().chain(self.kkw.iter_mut()) {
            k.reset();
        }
        for s in self.sc.iter_mut() {
            s.reset();
        }
        self.pitch.reset();
        self.acc = 0.0;
        self.n_acc = 0;
        self.kacc = 0.0;
        self.key_fast = 1e-20;
        self.key_m = MeanSquare::default();
        self.key_heard = 0.0;
        self.fast = 1e-20;
        let target = self.v[p::TARGET].clamp(-40.0, -6.0) as f64;
        self.voice.set(ms_of_lufs(target));
        self.on_t = 0.0;
        self.active = false;
        self.hang = 0.0;
        self.inactive = 1e9;
        self.active_t = 0.0;
        self.g = 0.0;
        self.g_star = 0.0;
        self.target_eff = target;
        self.gl = 1.0;
        self.gl_step = 0.0;
        self.gl_left = 0;
        self.out_db.settle(self.v[p::OUTPUT].clamp(-12.0, 12.0));
        self.out_db.reset();
        self.out_lin = 10f64.powf(self.out_db.value() as f64 / 20.0);
        self.bypass_g.set_immediate(if self.v[p::BYPASS] >= 0.5 { 0.0 } else { 1.0 });
        self.clock = 0;
        self.m_ride = 0.0;
        self.m_loud = target as f32;
        self.m_state = false;
        self.active_ticks = 0;
        self.heard = false;
        self.virgin = true;
        self.dirty = false;
    }

    /// One control tick (§2.3 – 2.8): `p` = the detector's mean square over the tick, `kp` the key's
    /// (None without a key).
    fn control(&mut self, p: f64, kp: Option<f64>) {
        let v = &self.v;
        let dt = self.dt;
        let target = v[p::TARGET].clamp(-40.0, -6.0) as f64;
        let time = v[p::TIME].clamp(100.0, 5000.0) as f64 * 1e-3;
        let boost = v[p::BOOST].clamp(0.0, 24.0) as f64;
        let cut = v[p::CUT].clamp(0.0, 24.0) as f64;
        let voice_mode = idx(v[p::DETECT], 2) == 0;
        let freeze = v[p::FREEZE] >= 0.5;
        let amount = v[p::AMOUNT].clamp(0.0, 100.0) as f64 * 0.01;
        let cut_rate = v[p::CUT_RATE].clamp(100.0, 400.0) as f64 * 0.01;
        let k = 1.0 + 5.0 * v[p::CATCH].clamp(0.0, 100.0) as f64 * 0.01;
        let ret = idx(v[p::PAUSE], 2) == 1;
        let integ = v[p::INTEG].clamp(100.0, 3000.0) as f64 * 1e-3;
        let window = v[p::WINDOW].clamp(6.0, 40.0) as f64;
        let floor = v[p::FLOOR].clamp(-80.0, -20.0) as f64;
        let c_v = 0.15 + 0.40 * v[p::VOICING].clamp(0.0, 100.0) as f64 * 0.01;
        let music = v[p::MUSIC].clamp(0.0, 100.0) as f64 * 0.01;
        let above = v[p::ABOVE].clamp(-12.0, 12.0) as f64;

        // key: fast level gates the short-term loudness; music follow inert until heard 3 s
        if let Some(kp) = kp {
            self.key_fast += MeanSquare::step(dt, FAST_TAU) * (kp - self.key_fast);
            if lufs(self.key_fast) > KEY_GATE {
                if self.key_heard == 0.0 {
                    self.key_m.set(self.key_fast);
                }
                self.key_m.update(kp, MeanSquare::step(dt, KEY_TAU), true);
                self.key_heard += dt;
            }
        }
        self.target_eff = if self.key_heard >= KEY_SEEN_S && music > 0.0 {
            (target + music * (self.key_m.lufs() + above - target)).clamp(TARGET_LO, TARGET_HI)
        } else {
            target
        };

        // the fast level and the voice detector
        self.fast += MeanSquare::step(dt, FAST_TAU) * (p - self.fast);
        let lf = lufs(self.fast);
        self.last_lf = lf;
        let lv = self.voice.lufs();
        // the chosen lag's frequency, refined, from the same analysis as `clarity()`: a minimum on the
        // longest lag reads at or under F_LO and is refused (a rumble, a kick's tail); `period_hz()`
        // keeps its last interior value there, so it is not used
        let voiced = !voice_mode || {
            let hz = self.pitch.candidates()[0].0;
            self.pitch.clarity() as f64 > 1.0 - c_v && hz > F_LO && hz <= F_HI
        };
        let a0 = lf > floor && lf > lv - window && voiced;
        self.on_t = if a0 { self.on_t + dt } else { 0.0 };
        let a = a0 && self.on_t >= CONFIRM_S - 1e-9;
        self.active = a;

        if !freeze {
            if a {
                self.active_ticks += 1;
                self.hang = HANG_S;
                if self.inactive >= CATCH_GAP_S {
                    self.active_t = 0.0;
                }
                self.inactive = 0.0;
                self.active_t += dt;
                let tau_v = if self.active_t <= CATCH_V_S { (integ / k).max(TAU_FLOOR).min(integ) } else { integ };
                self.voice.update(p, MeanSquare::step(dt, tau_v), true);
            } else {
                self.inactive += dt;
            }
            let lv = self.voice.lufs();
            self.g_star = (amount * (self.target_eff - lv)).clamp(-cut, boost);
            if a || self.hang > 0.0 {
                let mut tau = time;
                if self.g_star < self.g {
                    tau /= cut_rate;
                }
                if a && self.active_t <= CATCH_RIDE_S {
                    tau = (tau / k).max(TAU_FLOOR).min(tau);
                }
                self.g += MeanSquare::step(dt, tau) * (self.g_star - self.g);
            } else if ret && self.inactive >= RETURN_AFTER_S {
                let s = RETURN_DB_S * dt;
                self.g = if self.g > s {
                    self.g - s
                } else if self.g < -s {
                    self.g + s
                } else {
                    0.0
                };
            }
            if !a && self.hang > 0.0 {
                self.hang -= dt;
            }
        }
        self.m_ride = self.g as f32;
        self.m_loud = self.voice.lufs().max(-200.0) as f32;
        self.m_state = a || (self.hang > 0.0 && !freeze);
        // the audio gain's ramp across the next tick
        let gt = if self.g == 0.0 { 1.0 } else { 10f64.powf(self.g / 20.0) };
        self.gl_left = self.ctl;
        self.gl_step = (gt - self.gl) / self.ctl as f64;
        if self.gl_step == 0.0 {
            self.gl_left = 0;
            self.gl = gt;
        }
    }

    fn process_inner(&mut self, buffers: &mut [&mut [f32]], key: Option<&[&[f32]]>) {
        let nch = buffers.len().min(self.nch);
        if nch == 0 {
            return;
        }
        let n = buffers[..nch].iter().map(|b| b.len()).min().unwrap_or(0);
        self.update_detector_settings();
        let voice_mode = idx(self.v[p::DETECT], 2) == 0;
        let key = key.filter(|k| !k.is_empty() && k.iter().all(|c| c.len() >= n));
        let knch = key.map_or(0, |k| k.len().min(MAX_CH));
        let inv_ch = 1.0 / nch as f64;
        let inv_kch = 1.0 / knch.max(1) as f64;
        if !self.heard && self.dirty {
            // nothing heard yet: a patch lands at once
            self.land();
        }
        for i in 0..n {
            if !self.heard || self.virgin {
                let mut pk = 0.0f32;
                for c in 0..nch {
                    pk = pk.max(buffers[c][i].abs());
                }
                if let Some(k) = key {
                    for c in k.iter() {
                        pk = pk.max(c[i].abs());
                    }
                }
                self.heard = self.heard || pk >= QUIET;
                self.virgin = self.virgin && pk < QUIET;
                if self.virgin {
                    // only silence so far: the bypass switches at once
                    self.bypass_g.settle();
                }
            }
            // detector
            let mut sq = 0.0;
            let mut mono = 0.0f32;
            for c in 0..nch {
                let x = buffers[c][i];
                mono += x;
                let y = self.kw[c].process(x as f64);
                let y = self.sc[c].process(y as f32) as f64;
                sq += y * y;
            }
            self.acc += sq * inv_ch;
            if voice_mode {
                self.pitch.push(mono * inv_ch as f32);
            }
            if let Some(k) = key {
                let mut ks = 0.0;
                for c in 0..knch {
                    let y = self.kkw[c].process(k[c][i] as f64);
                    ks += y * y;
                }
                self.kacc += ks * inv_kch;
            }
            self.n_acc += 1;
            if self.n_acc >= self.ctl {
                let pm = self.acc / self.n_acc as f64;
                let kp = key.map(|_| self.kacc / self.n_acc as f64);
                self.acc = 0.0;
                self.kacc = 0.0;
                self.n_acc = 0;
                self.control(pm, kp);
            }
            // audio: one multiply
            if self.gl_left > 0 {
                self.gl_left -= 1;
                self.gl += self.gl_step;
                if self.gl_left == 0 {
                    self.gl = if self.g == 0.0 { 1.0 } else { 10f64.powf(self.g / 20.0) };
                }
            }
            if !self.out_db.is_settled() {
                self.out_lin = 10f64.powf(self.out_db.next() as f64 / 20.0);
            }
            let b = if self.bypass_g.is_settled() { self.bypass_g.value() } else { self.bypass_g.next() };
            let gain = self.gl * self.out_lin;
            if gain == 1.0 || b == 0.0 {
                continue;
            }
            let gm = 1.0 + b as f64 * (gain - 1.0);
            for c in 0..nch {
                buffers[c][i] = (buffers[c][i] as f64 * gm) as f32;
            }
        }
        self.clock += n as u64;
    }
}

impl Effect for Leveler {
    fn params(&self) -> &'static [ParamInfo] {
        &PARAMS
    }

    fn prepare(&mut self, sample_rate: f32, _max_block: usize, channels: usize) {
        self.prepare_inner(sample_rate, channels);
    }

    fn reset(&mut self) {
        self.reset_inner();
    }

    fn set_param(&mut self, id: &str, value: f32) {
        let Some(i) = PARAMS.iter().position(|pi| pi.id == id) else {
            return;
        };
        let old = self.v[i];
        self.v[i] = value;
        if value != old {
            self.dirty = true;
        }
        match i {
            p::OUTPUT if value != old => self.out_db.set_target(value.clamp(-12.0, 12.0), self.clock),
            p::BYPASS => self.bypass_g.set_target(if value >= 0.5 { 0.0 } else { 1.0 }),
            // a switch back to Voice starts YIN from silence, not from stale analyses
            p::DETECT if idx(value, 2) == 0 && idx(old, 2) != 0 => self.pitch.reset(),
            _ => {}
        }
    }

    fn meter(&self, id: &str) -> Option<f32> {
        match id {
            "ride" => Some(self.m_ride),
            "loud" => Some(self.m_loud),
            "state" => Some(if self.m_state { 1.0 } else { 0.0 }),
            _ => None,
        }
    }

    fn process(&mut self, buffers: &mut [&mut [f32]]) {
        self.process_inner(buffers, None);
    }

    fn process_with_key(&mut self, buffers: &mut [&mut [f32]], key: Option<&[&[f32]]>) {
        self.process_inner(buffers, key);
    }
}
