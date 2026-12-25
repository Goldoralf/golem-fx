// SPDX-License-Identifier: GPL-3.0-or-later
//! gfx-talkbox — golem's talk box with no tube in the mouth (design: README.md, its review applied).
//!
//! The whole talk box, in the physical order (README §2.1):
//! - **drive** (`drive`): gfx-dsp `shapers` `Curve::Tube` with first-order ADAA on its own antiderivative,
//!   gfx-grit's Amount law (+48 dB at 100 %), the sine-referenced make-up; 2× oversampled at 44.1 / 48 kHz.
//!   From 0 to 5 % a crossfade from the oversampler's identity path; settled at 0 the stage is out (20 ms).
//! - **driver and hose** (`tube`, `length`): a Butterworth high-pass at 20 Hz · 16^tube, a low-pass at 20 kHz ·
//!   4^−tube (Q 0.707 → 0.9), a feedback comb with no direct-path delay (the hose's minimum-phase part:
//!   g = −0.25 · tube, a 3 kHz loss in the loop, D = 2 · `length` / c). Settled at `tube` 0 the three are out.
//! - **mouth**: gfx-dsp `vowel` — Klatt's cascade of five resonators (TPT, bandwidth-compensated, f64), the
//!   lip radiation shelf; the targets from `path` (seven named paths or Custom `v1` … `v4`), `mouth` (men's,
//!   women's, children's Peterson & Barney sets), `formant`, `q` (Throat). Exact coefficients on a grid of
//!   8 / 16 / 32 samples at 48 / 96 / 192 kHz (0.17 ms) on the sample clock, p extrapolated quadratically to the
//!   next point, ramped every sample between.
//! - **position** p = `talk` + `depth` · (m − ½), m from `source`: Pedal (½), Envelope (gfx-autowah's
//!   level-independent law), LFO (free or synced), Pick (one shape per picked note); `hold` freezes it.
//! - **consonants** (`consonant`): at each pick the tract moves to a consonant position in 2 ms and glides to
//!   the vowel (W, Y, L, R, B, D, G). Coded and tested, **not offered in v1**: gate (e)'s detection row failed,
//!   so `PARAMS` leaves `consonant` and `cons_time` out (README As coded); `set_param` still reaches them.
//! - **level**: the `even` law (the tract's power on a reference spectrum refitted on golem's driven DIs,
//!   −12 dB / oct above 800 Hz, gate (d)'s fallback; one residue per formant), the
//!   Closed target's −24 dB after it; `mix` (linear), `bass_keep` (LR4 lows dry), a soft ceiling (a knee at
//!   −6 dBFS through ADAA), `level`.
//!
//! Latency 0. Mono 1 / 1, stereo 2 / 2 with shared control (picks detected on the mid).

#![allow(clippy::needless_range_loop, clippy::too_many_arguments)]

use gfx_dsp::adaa::{Adaa1Fn, Antiderivative, KneeResidual};
use gfx_dsp::delay::{DelayLine, Interp};
use gfx_dsp::effect::ParamKind;
use gfx_dsp::exp_smooth::ExpSmoother;
use gfx_dsp::onset::{Level, Pick, PickSettings};
use gfx_dsp::oversample::Oversampler2x;
use gfx_dsp::shapers::{comp_table, drive_gain, Comp, Curve, COMP_POINTS};
use gfx_dsp::smooth::{LinearRamp, OnePole};
use gfx_dsp::stepclock::rc;
use gfx_dsp::svf::{OnePoleTpt, Svf, SvfMode};
use gfx_dsp::transport::{Sync, TransportInfo};
use gfx_dsp::util::one_pole_coef;
use gfx_dsp::vowel::{self, CascadeTract, DriverBand, Radiation, Ramped, Target, Tpt, TractLane};
use gfx_dsp::{Effect, ParamInfo};
use std::sync::OnceLock;

#[cfg(feature = "plugin")]
pub mod plugin;

const MAX_CH: usize = 2;

const fn int(id: &'static str, name: &'static str, min: f32, max: f32, default: f32) -> ParamInfo {
    ParamInfo { id, name, min, max, default, kind: ParamKind::Int, exp: false }
}

/// `consonant`'s options as designed: Off · W · Y · L · R · B · D · G (the enum order kept, so they can be
/// offered later in that order).
pub const CONSONANT_OPTIONS: u32 = 8;

/// Every setting the processor honours, in [`Settings`]' order. `consonant` and `cons_time` (22, 23) are not
/// offered in v1: gate (e)'s detection row failed (README As coded), so the host-facing table [`PARAMS`]
/// leaves them out. `set_param` still reaches them (the bench's reading renders, the tests); they stay at
/// Off / 50 ms in the plugin.
pub static TABLE: [ParamInfo; 34] = [
    ParamInfo::float("talk", "Talk", 0.0, 100.0, 50.0).with_exp(),
    ParamInfo::float("q", "Throat", 25.0, 400.0, 100.0).with_exp(),
    ParamInfo::float("tube", "Tube", 0.0, 100.0, 100.0).with_exp(),
    ParamInfo::float("drive", "Drive", 0.0, 100.0, 0.0).with_exp(),
    ParamInfo::enumeration("path", "Path", 8, 0),
    ParamInfo::enumeration("source", "Source", 4, 0),
    ParamInfo::enumeration("mouth", "Mouth", 3, 0),
    ParamInfo::float("formant", "Mouth Size", -12.0, 12.0, 0.0).with_exp(),
    int("points", "Points", 2.0, 4.0, 3.0),
    ParamInfo::enumeration("v1", "Vowel 1", 12, vowel::OO as u32),
    ParamInfo::enumeration("v2", "Vowel 2", 12, vowel::AH as u32),
    ParamInfo::enumeration("v3", "Vowel 3", 12, vowel::EE as u32),
    ParamInfo::enumeration("v4", "Vowel 4", 12, vowel::EE as u32),
    ParamInfo::float("depth", "Depth", -100.0, 100.0, 100.0),
    ParamInfo::float("env_sens", "Sensitivity", 0.0, 100.0, 50.0),
    ParamInfo::float("env_att", "Attack", 1.0, 100.0, 10.0),
    ParamInfo::float("env_rel", "Release", 20.0, 2000.0, 150.0),
    ParamInfo::float("rate", "Rate", 0.05, 10.0, 1.0),
    ParamInfo::enumeration("sync", "Sync", 17, 0),
    ParamInfo::float("sens", "Pick Sensitivity", 0.0, 100.0, 50.0),
    ParamInfo::enumeration("pick_shape", "Pick Shape", 3, 1),
    ParamInfo::float("glide", "Glide", 20.0, 2000.0, 200.0),
    ParamInfo::enumeration("consonant", "Consonant", CONSONANT_OPTIONS, 0),
    ParamInfo::float("cons_time", "Consonant Time", 10.0, 200.0, 50.0),
    ParamInfo::float("length", "Hose Length", 1.0, 3.0, 2.0),
    ParamInfo::float("even", "Even", 0.0, 100.0, 75.0),
    ParamInfo::boolean("auto_engage", "Auto Engage", false),
    ParamInfo::float("engage_pos", "Engage Position", 0.0, 20.0, 3.0),
    ParamInfo::float("engage_wait", "Engage Wait", 0.0, 1000.0, 300.0),
    ParamInfo::float("mix", "Mix", 0.0, 100.0, 100.0).with_exp(),
    ParamInfo::float("bass_keep", "Bass Keep", 0.0, 300.0, 0.0),
    ParamInfo::float("level", "Level", -20.0, 12.0, 0.0),
    ParamInfo::boolean("bypass", "Bypass", false),
    ParamInfo::boolean("hold", "Hold", false),
];

/// The parameters offered in v1 (the host's, the manifest's): [`TABLE`] without `consonant` and `cons_time`.
pub static PARAMS: [ParamInfo; 32] = offered();

const fn offered() -> [ParamInfo; 32] {
    let mut out = [TABLE[0]; 32];
    let (mut i, mut j) = (0, 0);
    while i < TABLE.len() {
        if i != p::CONSONANT && i != p::CONS_TIME {
            out[j] = TABLE[i];
            j += 1;
        }
        i += 1;
    }
    out
}

pub mod p {
    pub const TALK: usize = 0;
    pub const Q: usize = 1;
    pub const TUBE: usize = 2;
    pub const DRIVE: usize = 3;
    pub const PATH: usize = 4;
    pub const SOURCE: usize = 5;
    pub const MOUTH: usize = 6;
    pub const FORMANT: usize = 7;
    pub const POINTS: usize = 8;
    pub const V1: usize = 9;
    pub const DEPTH: usize = 13;
    pub const ENV_SENS: usize = 14;
    pub const ENV_ATT: usize = 15;
    pub const ENV_REL: usize = 16;
    pub const RATE: usize = 17;
    pub const SYNC: usize = 18;
    pub const SENS: usize = 19;
    pub const PICK_SHAPE: usize = 20;
    pub const GLIDE: usize = 21;
    pub const CONSONANT: usize = 22;
    pub const CONS_TIME: usize = 23;
    pub const LENGTH: usize = 24;
    pub const EVEN: usize = 25;
    pub const AUTO_ENGAGE: usize = 26;
    pub const ENGAGE_POS: usize = 27;
    pub const ENGAGE_WAIT: usize = 28;
    pub const MIX: usize = 29;
    pub const BASS_KEEP: usize = 30;
    pub const LEVEL: usize = 31;
    pub const BYPASS: usize = 32;
    pub const HOLD: usize = 33;
    pub const N: usize = 34;
}

/// `source` options.
pub mod src {
    pub const PEDAL: usize = 0;
    pub const ENVELOPE: usize = 1;
    pub const LFO: usize = 2;
    pub const PICK: usize = 3;
}

/// The parameters whose change crossfades the tract (20 ms glide of its targets).
const STRUCTURAL: [usize; 8] = [p::PATH, p::SOURCE, p::MOUTH, p::POINTS, p::V1, p::V1 + 1, p::V1 + 2, p::V1 + 3];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub v: [f32; p::N],
}

impl Default for Settings {
    fn default() -> Self {
        Self { v: core::array::from_fn(|i| TABLE[i].default) }
    }
}

impl Settings {
    pub fn with(mut self, i: usize, value: f32) -> Self {
        self.v[i] = value;
        self
    }
}

#[inline]
fn idx(v: f32, n: usize) -> usize {
    (v.round().max(0.0) as usize).min(n - 1)
}

/// Speed of sound (m/s).
pub const C: f64 = 343.0;
/// The structural crossfade, the stage switches (ms).
pub const XF_MS: f32 = 20.0;
/// A consonant reaches its start position in this long (ms); a stop's closure falls in 1.5 ms and rises in 6.
pub const CONS_APPROACH_MS: f64 = 2.0;
pub const STOP_FALL_MS: f64 = 1.5;
pub const STOP_RISE_MS: f64 = 6.0;
pub const SONORANT_DB: f64 = -10.0;
pub const STOP_DB: f64 = -40.0;
/// Pick source: the quick moves before a Rise or a Fall (ms; README As coded).
pub const SHAPE_PREP_MS: f64 = 5.0;
/// The coefficient grid at 44.1 / 48 kHz (×2 at 88.2 / 96, ×4 at 176.4 / 192): 0.17 ms. The design's 16 differed
/// from a grid of one sample by −57 dB on a 15 ms sweep, 8 by −71 dB (README As coded).
pub const GRID: u32 = 8;
/// The soft ceiling's knee (−6 dBFS).
pub const KNEE: f64 = 0.5;

/// The make-up table of the drive (`shapers::comp_table(Comp::Tube)`, 65 points over 0 – 100 %), built once.
fn makeup_table() -> &'static [f64; COMP_POINTS] {
    static T: OnceLock<[f64; COMP_POINTS]> = OnceLock::new();
    T.get_or_init(|| comp_table(Comp::Tube))
}

fn makeup_lin(a: f64) -> f64 {
    let t = makeup_table();
    let x = (a.clamp(0.0, 100.0) / 100.0) * (COMP_POINTS - 1) as f64;
    let i = (x.floor() as usize).min(COMP_POINTS - 2);
    let db = t[i] + (t[i + 1] - t[i]) * (x - i as f64);
    10f64.powf(db / 20.0)
}

/// The drive curve with its gain, for `Adaa1Fn`.
#[derive(Clone, Copy, Debug)]
struct TubeAd(f64);

impl Antiderivative for TubeAd {
    #[inline]
    fn f(&self, x: f64) -> f64 {
        Curve::Tube(self.0).f(x)
    }
    #[inline]
    fn antiderivative(&self, x: f64) -> f64 {
        Curve::Tube(self.0).af(x)
    }
}

/// The voicing values the gate (f) listens to (README §2.3, §2.4): not parameters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Voicing {
    /// The hose's wall loss as the physical one: g = −0.30 · tube · (2 m / length)^½, loss 1.2 kHz; else
    /// g = −0.25 · tube, loss 3 kHz.
    pub physical_hose: bool,
    /// The radiation shelf's zero (Hz).
    pub rad_zero_hz: f64,
    /// The hose's reflections × this (1; 0 in the bench's test build: the driver band alone).
    pub hose: f64,
    /// The `even` law's reference spectrum.
    pub reference: vowel::RefSpectrum,
}

impl Default for Voicing {
    fn default() -> Self {
        Self { physical_hose: false, rad_zero_hz: vowel::RAD_ZERO_HZ, hose: 1.0, reference: vowel::GUITAR_REF }
    }
}

/// The pick detector of the Pick source and the consonants (README §2.8): gfx-dsp `onset::Pick` on its own
/// 1.5 kHz envelope, `rise_db` by gfx-swell's law (12 → 3 dB), refractory 30 ms, above `onset::Level`'s floor
/// relative to the phrase (gfx-swell's window, 18 + 30 · sens dB; −60 dBFS absolute).
#[derive(Clone, Debug, Default)]
pub struct Onsets {
    pick: Pick,
    level: Level,
    sens: f32,
}

impl Onsets {
    pub const THRESH_DB: f32 = -60.0;

    pub fn settings(sens: f32) -> PickSettings {
        PickSettings { rise_db: Pick::rise_for(sens * 0.01), refractory_ms: 30.0, ..PickSettings::default() }
    }

    pub fn prepare(&mut self, sample_rate: f32) {
        self.pick.prepare(sample_rate);
        self.level.prepare(sample_rate);
        self.pick.set(Self::settings(self.sens));
    }

    pub fn set_sens(&mut self, sens: f32) {
        if sens != self.sens {
            self.sens = sens;
            self.pick.set(Self::settings(sens));
        }
    }

    pub fn reset(&mut self) {
        self.pick.reset();
        self.level.reset();
    }

    /// One sample of the detection signal; true at a pick.
    #[inline]
    pub fn next(&mut self, x: f32) -> bool {
        let e = self.level.next(x, Self::THRESH_DB);
        let floor = self.level.floor_db(18.0 + 30.0 * self.sens.clamp(0.0, 100.0) * 0.01, Self::THRESH_DB);
        self.pick.next(x, e > floor)
    }
}

/// A stage switched in and out by a 20 ms crossfade (drive, driver and hose): bit-exact when out.
#[derive(Clone, Debug)]
struct Switch {
    on: bool,
    fade: LinearRamp,
    cleared: bool,
}

impl Switch {
    fn new(on: bool) -> Self {
        Self { on, fade: LinearRamp::new(XF_MS, if on { 1.0 } else { 0.0 }), cleared: !on }
    }

    fn want(&mut self, on: bool) {
        if on != self.on {
            self.on = on;
            self.fade.set_target(if on { 1.0 } else { 0.0 });
            if on {
                self.cleared = false;
            }
        }
    }

    fn set_now(&mut self, on: bool) {
        self.on = on;
        self.fade.set_immediate(if on { 1.0 } else { 0.0 });
        self.cleared = !on;
    }

    fn is_out(&self) -> bool {
        !self.on && self.fade.is_settled()
    }
}

/// One channel's audio state.
#[derive(Clone, Debug, Default)]
struct Lane {
    os: Oversampler2x,
    drive_ad: Adaa1Fn,
    dc: f64,
    hp: Tpt,
    lp: Tpt,
    comb: DelayLine,
    comb_lp: OnePoleTpt,
    tract: TractLane,
    ceil: Adaa1Fn,
    split: [Tpt; 2],
}

impl Lane {
    fn clear_drive(&mut self) {
        self.os.reset();
        self.drive_ad.reset();
        self.dc = 0.0;
    }

    fn clear_tube(&mut self) {
        self.hp.reset();
        self.lp.reset();
        self.comb.reset();
        self.comb_lp.reset();
    }

    fn reset(&mut self) {
        self.clear_drive();
        self.clear_tube();
        self.tract.reset();
        self.ceil.reset();
        self.split.iter_mut().for_each(Tpt::reset);
    }
}

/// The Pick source's move: up to two raised-cosine segments.
#[derive(Clone, Copy, Debug)]
struct Shape {
    m: f64,
    seg: [(f64, f64, u32); 2],
    at: usize,
    t: u32,
}

impl Default for Shape {
    fn default() -> Self {
        Self { m: 0.5, seg: [(0.5, 0.5, 0); 2], at: 2, t: 0 }
    }
}

impl Shape {
    fn start(&mut self, shape: usize, glide: u32, prep: u32) {
        let m = self.m;
        self.seg = match shape {
            0 => [(m, 0.0, prep), (0.0, 1.0, glide)],
            2 => [(m, 1.0, prep), (1.0, 0.0, glide)],
            _ => [(m, 1.0, (glide / 2).max(1)), (1.0, 0.0, (glide - glide / 2).max(1))],
        };
        self.at = 0;
        self.t = 0;
    }

    #[inline]
    fn next(&mut self) -> f64 {
        while self.at < 2 {
            let (a, b, n) = self.seg[self.at];
            if self.t < n {
                self.t += 1;
                self.m = a + (b - a) * rc(self.t as f64 / n as f64);
                return self.m;
            }
            self.at += 1;
            self.t = 0;
        }
        self.m
    }
}

/// A consonant under way (samples since the pick).
#[derive(Clone, Copy, Debug)]
struct Cons {
    c: usize,
    t: u32,
    from: Target,
}

pub struct Talkbox {
    s: Settings,
    sr: f32,
    nch: usize,
    clock: u64,
    grid: u32,
    // EXP-capable
    talk: ExpSmoother,
    q: ExpSmoother,
    tube: ExpSmoother,
    drive: ExpSmoother,
    formant: ExpSmoother,
    mix: ExpSmoother,
    // 20 ms (length 50 ms)
    depth: OnePole,
    env_sens: OnePole,
    rate: OnePole,
    length: OnePole,
    bass_keep: OnePole,
    level: OnePole,
    even: OnePole,
    // the even law's gain, ramped between grid points with the tract (README As coded)
    eg: f64,
    eg_step: f64,
    // the tract, the driver band, the bass split
    tract: CascadeTract,
    driver: Ramped<2>,
    split: Ramped<1>,
    split_on: bool,
    rad: Radiation,
    voicing: Voicing,
    lanes: [Lane; MAX_CH],
    // the drive's gain and make-up, ramped between grid points
    dg: f64,
    dg_step: f64,
    mk: f64,
    mk_step: f64,
    dw: f64,
    dw_step: f64,
    os: bool,
    // the comb
    comb_d: f64,
    comb_d_step: f64,
    comb_g: f64,
    comb_g_step: f64,
    comb_lp_g: f64,
    // the wet gain (Closed, consonants), ramped
    wg: f64,
    wg_step: f64,
    drive_sw: Switch,
    tube_sw: Switch,
    // the position
    env_hp: Svf,
    env: f32,
    slow_db: f32,
    lfo_phase: f64,
    onsets: Onsets,
    shape: Shape,
    p_now: f64,
    p_grid: [f64; 2],
    m_now: f64,
    held: bool,
    frozen_p: f64,
    hold_g: LinearRamp,
    // targets
    last_vowel: Target,
    /// the target at the last grid point after the consonant (raw), for the tests
    last_target: Target,
    xf_from: Target,
    xf_t: u32,
    xf_n: u32,
    cons: Option<Cons>,
    override_target: Option<Target>,
    // engage, bypass
    engaged: bool,
    below: u32,
    engage_fade: LinearRamp,
    bypass_g: LinearRamp,
    was_bypassed: bool,
    bypass_cleared: bool,
    transport: TransportInfo,
    // meters and counters
    talk_pos: f32,
    state: f32,
    picks: u64,
}

impl Default for Talkbox {
    fn default() -> Self {
        Self::new()
    }
}

impl Talkbox {
    pub fn new() -> Self {
        let d = Settings::default();
        let e = |i: usize| ExpSmoother::new(TABLE[i].min, TABLE[i].max, TABLE[i].default);
        Self {
            s: d,
            sr: 48000.0,
            nch: 1,
            clock: 0,
            grid: GRID,
            talk: e(p::TALK),
            q: e(p::Q),
            tube: e(p::TUBE),
            drive: e(p::DRIVE),
            formant: e(p::FORMANT),
            mix: e(p::MIX),
            depth: OnePole::new(20.0, d.v[p::DEPTH], 1e-4),
            env_sens: OnePole::new(20.0, d.v[p::ENV_SENS], 1e-4),
            rate: OnePole::new(20.0, d.v[p::RATE], 1e-6),
            length: OnePole::new(50.0, d.v[p::LENGTH], 1e-7),
            bass_keep: OnePole::new(20.0, d.v[p::BASS_KEEP], 1e-3),
            level: OnePole::new(20.0, d.v[p::LEVEL], 1e-5),
            even: OnePole::new(20.0, d.v[p::EVEN], 1e-4),
            eg: 1.0,
            eg_step: 0.0,
            tract: CascadeTract::default(),
            driver: Ramped::default(),
            split: Ramped::default(),
            split_on: false,
            rad: Radiation::default(),
            voicing: Voicing::default(),
            lanes: Default::default(),
            dg: 1.0,
            dg_step: 0.0,
            mk: 1.0,
            mk_step: 0.0,
            dw: 0.0,
            dw_step: 0.0,
            os: true,
            comb_d: 100.0,
            comb_d_step: 0.0,
            comb_g: 0.0,
            comb_g_step: 0.0,
            comb_lp_g: 0.1,
            wg: 1.0,
            wg_step: 0.0,
            drive_sw: Switch::new(false),
            tube_sw: Switch::new(true),
            env_hp: Svf::new(),
            env: 0.0,
            slow_db: -70.0,
            lfo_phase: 0.0,
            onsets: Onsets::default(),
            shape: Shape::default(),
            p_now: 0.5,
            p_grid: [0.5; 2],
            m_now: 0.5,
            held: false,
            frozen_p: 0.5,
            hold_g: LinearRamp::new(30.0, 1.0),
            last_vowel: vowel::target(0, vowel::AH),
            last_target: vowel::target(0, vowel::AH),
            xf_from: vowel::target(0, vowel::AH),
            xf_t: 0,
            xf_n: 1,
            cons: None,
            override_target: None,
            engaged: true,
            below: 0,
            engage_fade: LinearRamp::new(15.0, 1.0),
            bypass_g: LinearRamp::new(10.0, 1.0),
            was_bypassed: false,
            bypass_cleared: false,
            transport: TransportInfo::default(),
            talk_pos: 50.0,
            state: 1.0,
            picks: 0,
        }
    }

    pub fn settings(&self) -> Settings {
        self.s
    }

    /// Picks detected since reset (the bench's gate (e)).
    pub fn picks(&self) -> u64 {
        self.picks
    }

    /// The gate (f)'s voicings (not parameters).
    pub fn set_voicing(&mut self, v: Voicing) {
        self.voicing = v;
        self.rad = Radiation::new(v.rad_zero_hz, vowel::RAD_POLE_HZ, self.sr as f64);
    }

    /// Bench only (gate (b)): play this target instead of the path's.
    pub fn set_override(&mut self, t: Option<Target>) {
        self.override_target = t;
    }

    /// (talk_pos 0 – 100 %, state 0 / 1).
    pub fn meters(&self) -> (f32, f32) {
        (self.talk_pos, self.state)
    }

    pub fn set(&mut self, s: Settings) {
        let old = self.s;
        let now = self.clock;
        let v = &s.v;
        for (i, e) in [(p::TALK, &mut self.talk), (p::Q, &mut self.q), (p::TUBE, &mut self.tube), (p::DRIVE, &mut self.drive), (p::FORMANT, &mut self.formant), (p::MIX, &mut self.mix)] {
            if v[i] != old.v[i] {
                e.set_target(v[i].clamp(TABLE[i].min, TABLE[i].max), now);
            }
        }
        self.depth.set_target(v[p::DEPTH].clamp(-100.0, 100.0));
        self.env_sens.set_target(v[p::ENV_SENS].clamp(0.0, 100.0));
        self.rate.set_target(v[p::RATE].clamp(0.05, 10.0));
        self.length.set_target(v[p::LENGTH].clamp(1.0, 3.0));
        self.bass_keep.set_target(v[p::BASS_KEEP].clamp(0.0, 300.0));
        self.level.set_target(v[p::LEVEL].clamp(-20.0, 12.0));
        self.onsets.set_sens(v[p::SENS].clamp(0.0, 100.0));
        self.even.set_target(v[p::EVEN].clamp(0.0, 100.0));
        if STRUCTURAL.iter().any(|&i| v[i] != old.v[i]) {
            self.xf_from = self.last_vowel;
            self.xf_t = 0;
        }
        self.s = s;
    }

    fn mouth(&self) -> usize {
        idx(self.s.v[p::MOUTH], vowel::MOUTHS)
    }

    /// The path's targets (raw: before `formant`, `q` and the clamps).
    fn vowel_at(&self, pos: f64) -> Target {
        if let Some(t) = self.override_target {
            return t;
        }
        let v = &self.s.v;
        let m = self.mouth();
        let path = idx(v[p::PATH], vowel::PATH_NAMES.len());
        let mut buf = [vowel::target(m, 0); 4];
        let n = if path == vowel::CUSTOM {
            let n = idx(v[p::POINTS] - 2.0, 3) + 2;
            for i in 0..n {
                buf[i] = vowel::target(m, idx(v[p::V1 + i], vowel::N_VOWELS));
            }
            n
        } else {
            let ids = vowel::PATHS[path];
            for (i, &id) in ids.iter().enumerate() {
                buf[i] = vowel::target(m, id);
            }
            ids.len()
        };
        vowel::path_at(&buf[..n], pos)
    }

    /// The coefficient grid (README §2.4): exact values for `ahead` samples from now, ramped to.
    fn update_grid(&mut self, ahead: u32, now: bool) {
        let sr = self.sr as f64;
        let v = self.s.v;
        // the vowel at p, the structural glide
        // p a grid ahead (quadratic extrapolation of the smoothed position over the last three grid points): the ramp then lands on the exact
        // values where p will be, not one grid late
        let p_ahead = if now { self.p_now } else { (3.0 * (self.p_now - self.p_grid[0]) + self.p_grid[1]).clamp(0.0, 1.0) };
        self.p_grid = [self.p_now, self.p_grid[0]];
        let mut t = self.vowel_at(p_ahead);
        if self.xf_t < self.xf_n {
            let x = ((self.xf_t + ahead).min(self.xf_n)) as f64 / self.xf_n as f64;
            t = vowel::lerp(&self.xf_from, &t, rc(x));
            self.xf_t = self.xf_t.saturating_add(ahead);
        }
        self.last_vowel = t;
        // the consonant
        let mut cons_db = 0.0;
        if let Some(c) = self.cons {
            let ms = |x: f64| x * 0.001 * sr;
            let te = (c.t + ahead) as f64;
            let n_app = ms(CONS_APPROACH_MS);
            let stop = vowel::is_stop(c.c);
            let base = ms(v[p::CONS_TIME].clamp(10.0, 200.0) as f64) * if stop { 1.0 } else { 1.6 };
            let pos = vowel::consonant(self.mouth(), c.c);
            let start = vowel::consonant_start(&pos, c.c, &t);
            if te < n_app {
                t = vowel::lerp(&c.from, &start, rc(te / n_app));
            } else if te < n_app + base {
                t = vowel::lerp(&start, &t, rc((te - n_app) / base));
            } else {
                self.cons = None;
            }
            cons_db = if stop {
                let (f, r) = (ms(STOP_FALL_MS), ms(STOP_RISE_MS));
                if te < f {
                    STOP_DB * te / f
                } else if te < f + r {
                    STOP_DB * (1.0 - (te - f) / r)
                } else {
                    0.0
                }
            } else if te < n_app {
                SONORANT_DB * rc(te / n_app)
            } else if te < n_app + base {
                SONORANT_DB * (1.0 - (te - n_app) / base)
            } else {
                0.0
            };
            if let Some(c) = self.cons.as_mut() {
                c.t += ahead;
            }
        }
        self.last_target = t;
        // as played
        let q = self.q.value() as f64;
        let sh = vowel::shape(&t, self.formant.value() as f64, q, sr);
        let (mut g, mut k) = ([0.0; 5], [0.0; 5]);
        for i in 0..5 {
            (g[i], k[i]) = vowel::section_coefs(sh.f[i], sh.b[i], sr);
        }
        // the driver band and the hose
        let tube = (self.tube.value() as f64 * 0.01).clamp(0.0, 1.0);
        let band = DriverBand::at(tube, sr);
        let pi = std::f64::consts::PI;
        let gh = (pi * band.hp_hz / sr).tan();
        let gl = (pi * band.lp_hz / sr).tan();
        let (dgk, dkk) = ([gh, gl], [std::f64::consts::SQRT_2, 1.0 / band.lp_q]);
        let len = self.length.value() as f64;
        let d_target = (2.0 * len / C * sr).max(4.0);
        let (g_target, lp_hz) = if self.voicing.physical_hose { (-0.30 * tube * (2.0 / len).sqrt(), 1200.0) } else { (-0.25 * tube, 3000.0) };
        let g_target = g_target * self.voicing.hose;
        self.comb_lp_g = OnePoleTpt::coef(lp_hz, sr);
        // the level
        // the hose's mean power gain 1 / (1 − g²) (+0.28 dB at tube 100 %) on top of the tract's
        let pw = (vowel::tract_power_on(&sh, &band, self.voicing.rad_zero_hz, &self.voicing.reference) / (1.0 - g_target * g_target)).max(1e-9);
        let even = (self.even.value().clamp(0.0, 100.0) as f64) * 0.01;
        let eg_target = pw.powf(-0.5 * even);
        let wg_target = 10f64.powf((sh.gain_db + cons_db) / 20.0);
        // the drive
        let a = self.drive.value() as f64;
        let (dg_t, mk_t, dw_t) = (drive_gain(a), makeup_lin(a), (a / 5.0).min(1.0));
        // the bass split
        let bk = self.bass_keep.value() as f64;
        self.split_on = bk > 0.5;
        let sg = (pi * bk.max(1.0).min(0.45 * sr) / sr).tan();
        if now {
            self.tract.set_now(&g, &k);
            self.driver.set_now(&dgk, &dkk);
            self.split.set_now(&[sg], &[std::f64::consts::SQRT_2]);
            self.comb_d = d_target;
            self.comb_g = g_target;
            self.wg = wg_target;
            (self.dg, self.mk, self.dw) = (dg_t, mk_t, dw_t);
            (self.comb_d_step, self.comb_g_step, self.wg_step, self.dg_step, self.mk_step, self.dw_step) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
            self.eg = eg_target;
            self.eg_step = 0.0;
        } else {
            let inv = 1.0 / ahead as f64;
            self.tract.set_target(&g, &k, ahead);
            self.driver.set_target(&dgk, &dkk, ahead);
            self.split.set_target(&[sg], &[std::f64::consts::SQRT_2], ahead);
            self.comb_d_step = (d_target - self.comb_d) * inv;
            self.comb_g_step = (g_target - self.comb_g) * inv;
            self.wg_step = (wg_target - self.wg) * inv;
            self.dg_step = (dg_t - self.dg) * inv;
            self.mk_step = (mk_t - self.mk) * inv;
            self.dw_step = (dw_t - self.dw) * inv;
            self.eg_step = (eg_target - self.eg) * inv;
        }
    }

    pub fn process_block(&mut self, buffers: &mut [&mut [f32]]) {
        let nch = buffers.len().min(MAX_CH);
        let n = buffers.first().map_or(0, |b| b.len());
        let v = self.s.v;
        let sr = self.sr;
        let bypassed = v[p::BYPASS] >= 0.5;
        if bypassed != self.was_bypassed {
            self.bypass_g.set_target(if bypassed { 0.0 } else { 1.0 });
            self.was_bypassed = bypassed;
            self.bypass_cleared = false;
        }
        if bypassed && self.bypass_g.is_settled() {
            // bypassed: the input passes; the hose and the tract are cleared once (gfx-delay's rule)
            if !self.bypass_cleared {
                self.lanes.iter_mut().for_each(Lane::reset);
                self.cons = None;
                self.bypass_cleared = true;
            }
            return;
        }
        let source = idx(v[p::SOURCE], 4);
        let consonant = idx(v[p::CONSONANT], 8);
        let need_pick = source == src::PICK || consonant > 0;
        let hold = v[p::HOLD] >= 0.5;
        let att = one_pole_coef(v[p::ENV_ATT].clamp(1.0, 100.0) as f64 * 0.001 * sr as f64) as f32;
        let rel = one_pole_coef(v[p::ENV_REL].clamp(20.0, 2000.0) as f64 * 0.001 * sr as f64) as f32;
        let slow = one_pole_coef(1.5 * sr as f64) as f32;
        let sync_beats = Sync::from_index(idx(v[p::SYNC], 17)).beats();
        let pick_shape = idx(v[p::PICK_SHAPE], 3);
        let glide_n = (v[p::GLIDE].clamp(20.0, 2000.0) as f64 * 0.001 * sr as f64).round().max(2.0) as u32;
        let prep_n = (SHAPE_PREP_MS * 0.001 * sr as f64).round() as u32;
        let wait = (v[p::ENGAGE_WAIT].clamp(0.0, 1000.0) * 0.001 * sr) as u32;
        let engage_pos = v[p::ENGAGE_POS].clamp(0.0, 20.0) * 0.01;
        let auto_engage = v[p::AUTO_ENGAGE] >= 0.5;
        let knee = KneeResidual { t: KNEE };
        let grid = self.grid as u64;
        let msc = 1.0 / nch.max(1) as f32;
        let dc_k = std::f64::consts::TAU * 10.0 / sr as f64;
        for i in 0..n {
            self.clock += 1;
            // EXP-capable parameters
            let talk = self.talk.next() as f64 * 0.01;
            self.q.next();
            let tube = self.tube.next();
            let drive = self.drive.next();
            self.formant.next();
            let mix = self.mix.next() as f64 * 0.01;
            let depth = self.depth.next() as f64 * 0.01;
            let env_sens = self.env_sens.next() * 0.01;
            let rate = self.rate.next();
            self.length.next();
            self.even.next();
            self.bass_keep.next();
            let lvl = {
                let l = self.level.next();
                if l == 0.0 {
                    1.0
                } else {
                    10f64.powf(l as f64 / 20.0)
                }
            };
            // auto-engage on the pedal (gfx-wah's rule)
            if auto_engage {
                let raw = talk as f32;
                if raw <= engage_pos {
                    self.below = self.below.saturating_add(1);
                    if self.below >= wait && self.engaged {
                        self.engaged = false;
                        self.engage_fade.set_target(0.0);
                    }
                } else if raw > engage_pos + 0.02 {
                    self.below = 0;
                    if !self.engaged {
                        self.engaged = true;
                        self.engage_fade.set_target(1.0);
                    }
                }
            } else if !self.engaged {
                self.engaged = true;
                self.engage_fade.set_target(1.0);
            }
            let ef = self.engage_fade.next() as f64;
            let byp = self.bypass_g.next() as f64;
            // the detection signal (the mid)
            let xm = (0..nch).map(|c| buffers[c][i]).sum::<f32>() * msc;
            let picked = need_pick && self.onsets.next(xm);
            if picked {
                self.picks += 1;
            }
            // m by source
            let m = match source {
                src::ENVELOPE => {
                    let d = self.env_hp.process(xm).abs();
                    let k = if d > self.env { att } else { rel };
                    self.env = d + (self.env - d) * k;
                    let env_db = 20.0 * self.env.max(1e-6).log10();
                    if env_db > -70.0 {
                        self.slow_db = env_db + (self.slow_db - env_db) * slow;
                    }
                    let floor = self.slow_db + 4.0 - 8.0 * env_sens;
                    (((env_db - floor) / 30.0).clamp(0.0, 1.0)) as f64
                }
                src::LFO => {
                    match sync_beats {
                        Some(b) => match self.transport.phase_at(i, b, 0.0, sr) {
                            Some(ph) => self.lfo_phase = ph,
                            None => self.lfo_phase = (self.lfo_phase + self.transport.bpm() / 60.0 / b / sr as f64).fract(),
                        },
                        None => self.lfo_phase = (self.lfo_phase + rate as f64 / sr as f64).fract(),
                    }
                    0.5 + 0.5 * (std::f64::consts::TAU * self.lfo_phase).sin()
                }
                src::PICK => {
                    if picked && !hold {
                        self.shape.start(pick_shape, glide_n, prep_n);
                    }
                    self.shape.next()
                }
                _ => 0.5,
            };
            // hold: p and m freeze; released, p glides back over 30 ms
            if hold != self.held {
                self.held = hold;
                if hold {
                    self.frozen_p = self.p_now;
                    self.hold_g.set_immediate(0.0);
                } else {
                    self.hold_g.set_immediate(0.0);
                    self.hold_g.set_target(1.0);
                }
            }
            if !hold {
                self.m_now = m;
            }
            let live = (talk + depth * (self.m_now - 0.5)).clamp(0.0, 1.0);
            self.p_now = if hold {
                self.frozen_p
            } else {
                let w = self.hold_g.next() as f64;
                if w >= 1.0 {
                    live
                } else {
                    self.frozen_p + (live - self.frozen_p) * w
                }
            };
            // a consonant at each pick
            if picked && consonant > 0 && !hold {
                self.cons = Some(Cons { c: consonant - 1, t: 0, from: self.last_vowel });
            }
            // the stage switches
            self.drive_sw.want(!(self.drive.is_settled() && drive == 0.0));
            self.tube_sw.want(!(self.tube.is_settled() && tube == 0.0));
            // the grid
            if (self.clock - 1) % grid == 0 {
                self.update_grid(self.grid, false);
                self.talk_pos = (self.p_now * 100.0) as f32;
                self.state = if self.engaged { 1.0 } else { 0.0 };
            }
            // per-sample ramps
            self.tract.tick();
            self.driver.tick();
            self.split.tick();
            self.comb_d += self.comb_d_step;
            self.comb_g += self.comb_g_step;
            self.wg += self.wg_step;
            self.dg += self.dg_step;
            self.mk += self.mk_step;
            self.dw += self.dw_step;
            self.eg += self.eg_step;
            let even_g = self.eg;
            let dfade = self.drive_sw.fade.next() as f64;
            let tfade = self.tube_sw.fade.next() as f64;
            let drive_out = self.drive_sw.is_out();
            let tube_out = self.tube_sw.is_out();
            let clear_drive = drive_out && !self.drive_sw.cleared;
            let clear_tube = tube_out && !self.tube_sw.cleared;
            if clear_drive {
                self.drive_sw.cleared = true;
            }
            if clear_tube {
                self.tube_sw.cleared = true;
            }
            let ad = TubeAd(self.dg);
            let (mk, dw, os) = (self.mk, self.dw.clamp(0.0, 1.0), self.os);
            let (cd, cg, clg) = (self.comb_d, self.comb_g, self.comb_lp_g);
            let wet_g = even_g * self.wg;
            for c in 0..nch {
                let lane = &mut self.lanes[c];
                if clear_drive {
                    lane.clear_drive();
                }
                if clear_tube {
                    lane.clear_tube();
                }
                let x = buffers[c][i] as f64;
                // bass_keep: the lows stay dry (LR4 low band; high = x − low, the sum exact)
                let low = if self.split_on {
                    let a = lane.split[0].low(x, &self.split.c[0]);
                    lane.split[1].low(a, &self.split.c[0])
                } else {
                    0.0
                };
                let hx = x - low;
                // drive
                let mut y = hx;
                if !drive_out {
                    let d = if os {
                        let u = lane.os.up64(hx);
                        let w0 = u[0] + (lane.drive_ad.process(&ad, u[0]) * mk - u[0]) * dw;
                        let w1 = u[1] + (lane.drive_ad.process(&ad, u[1]) * mk - u[1]) * dw;
                        lane.os.down64([w0, w1])
                    } else {
                        hx + (lane.drive_ad.process(&ad, hx) * mk - hx) * dw
                    };
                    // the curve's bias leaves DC: a 10 Hz one-pole inside the stage
                    lane.dc += (d - lane.dc) * dc_k;
                    let d = d - lane.dc;
                    y = if dfade >= 1.0 { d } else { hx + (d - hx) * dfade };
                }
                // driver and hose
                if !tube_out {
                    let h = lane.hp.process(y, &self.driver.c[0]).2;
                    let l = lane.lp.low(h, &self.driver.c[1]);
                    let fb = lane.comb.read(cd - 1.0, Interp::Hermite) as f64;
                    let t = l + cg * lane.comb_lp.low(fb, clg);
                    lane.comb.push(t as f32);
                    y = if tfade >= 1.0 { t } else { y + (t - y) * tfade };
                }
                // the mouth
                let wet = lane.tract.process(y, &self.tract, &self.rad) * wet_g;
                let o = low + hx + (wet - hx) * mix;
                let ceiled = (o + lane.ceil.process(&knee, o)).clamp(-1.0, 1.0);
                let mut out = ceiled * lvl;
                if ef < 1.0 {
                    out = x + (out - x) * ef;
                }
                if byp < 1.0 {
                    out = x + (out - x) * byp;
                }
                buffers[c][i] = out as f32;
            }
        }
    }
}

impl Effect for Talkbox {
    fn params(&self) -> &'static [ParamInfo] {
        &PARAMS
    }

    fn prepare(&mut self, sample_rate: f32, _max_block: usize, channels: usize) {
        self.sr = sample_rate;
        self.nch = channels.clamp(1, MAX_CH);
        self.grid = GRID * gfx_dsp::specenv::rate_scale(sample_rate) as u32;
        self.os = sample_rate < 80_000.0;
        for e in [&mut self.talk, &mut self.q, &mut self.tube, &mut self.drive, &mut self.formant, &mut self.mix] {
            e.prepare(sample_rate);
        }
        for o in [&mut self.depth, &mut self.env_sens, &mut self.rate, &mut self.length, &mut self.bass_keep, &mut self.level, &mut self.even] {
            o.prepare(sample_rate);
        }
        for r in [&mut self.hold_g, &mut self.engage_fade, &mut self.bypass_g, &mut self.drive_sw.fade, &mut self.tube_sw.fade] {
            r.prepare(sample_rate);
        }
        self.env_hp.set(SvfMode::HighPass, 120.0, std::f32::consts::FRAC_1_SQRT_2, 0.0, sample_rate);
        self.onsets.prepare(sample_rate);
        let max_d = (3.0 * 2.0 / C * sample_rate as f64).ceil() as usize + 16;
        for l in self.lanes.iter_mut() {
            l.comb.prepare(max_d);
        }
        self.xf_n = (XF_MS * 0.001 * sample_rate).round() as u32;
        let _ = makeup_table();
        let v = self.voicing;
        self.set_voicing(v);
    }

    fn reset(&mut self) {
        let v = self.s.v;
        for (i, e) in [(p::TALK, &mut self.talk), (p::Q, &mut self.q), (p::TUBE, &mut self.tube), (p::DRIVE, &mut self.drive), (p::FORMANT, &mut self.formant), (p::MIX, &mut self.mix)] {
            e.reset();
            e.settle(v[i].clamp(TABLE[i].min, TABLE[i].max));
        }
        for o in [&mut self.depth, &mut self.env_sens, &mut self.rate, &mut self.length, &mut self.bass_keep, &mut self.level, &mut self.even] {
            o.settle();
        }
        self.lanes.iter_mut().for_each(Lane::reset);
        self.clock = 0;
        self.env_hp.reset();
        self.env = 0.0;
        self.slow_db = -70.0;
        self.lfo_phase = 0.0;
        self.onsets.reset();
        self.shape = Shape::default();
        self.m_now = 0.5;
        self.held = v[p::HOLD] >= 0.5;
        self.p_now = (v[p::TALK].clamp(0.0, 100.0) as f64 * 0.01).clamp(0.0, 1.0);
        self.frozen_p = self.p_now;
        self.p_grid = [self.p_now; 2];
        self.hold_g.set_immediate(1.0);
        self.cons = None;
        self.xf_t = self.xf_n;
        self.engaged = true;
        self.below = 0;
        self.engage_fade.set_immediate(1.0);
        self.was_bypassed = v[p::BYPASS] >= 0.5;
        self.bypass_g.set_immediate(if self.was_bypassed { 0.0 } else { 1.0 });
        self.bypass_cleared = false;
        self.drive_sw.set_now(v[p::DRIVE] > 0.0);
        self.tube_sw.set_now(v[p::TUBE] > 0.0);
        self.update_grid(self.grid, true);
        self.last_vowel = self.vowel_at(self.p_now);
        self.talk_pos = (self.p_now * 100.0) as f32;
        self.state = 1.0;
        self.picks = 0;
    }

    fn set_param(&mut self, id: &str, value: f32) {
        if let Some(i) = TABLE.iter().position(|pi| pi.id == id) {
            let value = if matches!(TABLE[i].kind, ParamKind::Int | ParamKind::Enum(_)) { value.round() } else { value };
            let s = self.s.with(i, value);
            self.set(s);
        }
    }

    fn set_transport(&mut self, transport: TransportInfo) {
        self.transport = transport;
    }

    fn meter(&self, id: &str) -> Option<f32> {
        match id {
            "talk_pos" => Some(self.talk_pos),
            "state" => Some(self.state),
            _ => None,
        }
    }

    fn process(&mut self, buffers: &mut [&mut [f32]]) {
        self.process_block(buffers);
    }
}

#[cfg(test)]
mod tests;
