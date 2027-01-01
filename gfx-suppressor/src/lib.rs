// SPDX-License-Identifier: GPL-3.0-or-later
//! gfx-suppressor — golem's automatic feedback (larsen) suppressor, displayed "GoleM FX Anti-Feedback"
//! (design: README.md, block `feedback-suppressor`).
//!
//! - **Audio path** (§2.1, §2.5): polarity, then up to 13 TPT SVF Bell sections in cascade (Simper's
//!   structure, gfx-dsp `svf`'s Bell arithmetic, f64 state), then the optional frequency shift (gfx-dsp
//!   `ssb`, whole band). The sections are a pool: six for the Fixed bank, six Live slots and a hidden
//!   trial slot take them as they need them, so a ring-out slot handed to the Fixed bank keeps its
//!   section and its state. Width → Q with the bilinear warp term, deeper is narrower (√(6 / cut),
//!   never under width / 2). Every change ramps over 20 ms. An idle section is skipped: with no notch
//!   the path is bit-transparent. Zero latency.
//! - **Analysis path** (§2.2): the input before any notch, (L + R) / 2, decimated by 1, 2 or 4 to the
//!   44.1 / 48 kHz family (`oversample`'s half-bands), the main grid there, the low grid after two more
//!   half-bands; gfx-dsp `onset::Flux` and `Level` mark broadband onsets. See [`detect`].
//! - **Policy** (§2.4): see [`policy`]. Its clock stops while bypassed.
//! - **Bypass**: a 20 ms crossfade to the input; at rest the output is the input, bit for bit, and
//!   nothing runs but the gestures (dormant; the notches and the policy are kept, README As coded).
//!
//! Real-time safe (allocates in `prepare` only), deterministic, block-size independent.

#![allow(clippy::needless_range_loop)]

#[cfg(feature = "plugin")]
pub mod plugin;

pub mod detect;
pub mod policy;

#[cfg(test)]
mod tests;

use detect::{Decim, Grid, GridCfg, Thresh};
use gfx_dsp::onset::{Flux, Level};
use gfx_dsp::ssb::{HilbertDesign, Phasor, SsbShifter};
use gfx_dsp::{Effect, ParamInfo, ParamKind};
use policy::{Kind, PolCfg, Policy, SLOTS};

pub const NP: usize = 32;

const fn int(id: &'static str, name: &'static str, min: f32, max: f32, default: f32) -> ParamInfo {
    ParamInfo { id, name, min, max, default, kind: ParamKind::Int, exp: false }
}

pub static PARAMS: [ParamInfo; NP] = [
    ParamInfo::float("sens", "Sensitivity", 0.0, 100.0, 50.0),
    ParamInfo::float("depth", "Max Cut", 3.0, 30.0, 18.0),
    ParamInfo::float("width", "Width", 10.0, 240.0, 60.0),
    ParamInfo::float("lift", "Lift After", 0.0, 600.0, 60.0),
    ParamInfo::enumeration("content", "Content", 2, 0),
    ParamInfo::boolean("learn", "Ring-Out", false),
    int("live_count", "Live Notches", 0.0, 6.0, 0.0),
    ParamInfo::float("lowest", "Lowest", 60.0, 500.0, 100.0),
    ParamInfo::float("highest", "Highest", 2000.0, 16000.0, 12000.0),
    ParamInfo::float("floor", "Floor", -90.0, -30.0, -70.0),
    ParamInfo::float("shift", "Freq Shift", 0.0, 10.0, 0.0),
    ParamInfo::boolean("polarity", "Polarity", false),
    ParamInfo::boolean("clear", "Clear Live", false),
    ParamInfo::float("fix1_hz", "Fixed 1 Freq", 0.0, 20000.0, 0.0),
    ParamInfo::float("fix1_cut", "Fixed 1 Cut", 0.0, 30.0, 0.0),
    ParamInfo::float("fix1_w", "Fixed 1 Width", 10.0, 240.0, 60.0),
    ParamInfo::float("fix2_hz", "Fixed 2 Freq", 0.0, 20000.0, 0.0),
    ParamInfo::float("fix2_cut", "Fixed 2 Cut", 0.0, 30.0, 0.0),
    ParamInfo::float("fix2_w", "Fixed 2 Width", 10.0, 240.0, 60.0),
    ParamInfo::float("fix3_hz", "Fixed 3 Freq", 0.0, 20000.0, 0.0),
    ParamInfo::float("fix3_cut", "Fixed 3 Cut", 0.0, 30.0, 0.0),
    ParamInfo::float("fix3_w", "Fixed 3 Width", 10.0, 240.0, 60.0),
    ParamInfo::float("fix4_hz", "Fixed 4 Freq", 0.0, 20000.0, 0.0),
    ParamInfo::float("fix4_cut", "Fixed 4 Cut", 0.0, 30.0, 0.0),
    ParamInfo::float("fix4_w", "Fixed 4 Width", 10.0, 240.0, 60.0),
    ParamInfo::float("fix5_hz", "Fixed 5 Freq", 0.0, 20000.0, 0.0),
    ParamInfo::float("fix5_cut", "Fixed 5 Cut", 0.0, 30.0, 0.0),
    ParamInfo::float("fix5_w", "Fixed 5 Width", 10.0, 240.0, 60.0),
    ParamInfo::float("fix6_hz", "Fixed 6 Freq", 0.0, 20000.0, 0.0),
    ParamInfo::float("fix6_cut", "Fixed 6 Cut", 0.0, 30.0, 0.0),
    ParamInfo::float("fix6_w", "Fixed 6 Width", 10.0, 240.0, 60.0),
    ParamInfo::boolean("bypass", "Bypass", false),
];

pub mod p {
    pub const SENS: usize = 0;
    pub const DEPTH: usize = 1;
    pub const WIDTH: usize = 2;
    pub const LIFT: usize = 3;
    pub const CONTENT: usize = 4;
    pub const LEARN: usize = 5;
    pub const LIVE_COUNT: usize = 6;
    pub const LOWEST: usize = 7;
    pub const HIGHEST: usize = 8;
    pub const FLOOR: usize = 9;
    pub const SHIFT: usize = 10;
    pub const POLARITY: usize = 11;
    pub const CLEAR: usize = 12;
    /// fixN_hz = FIX + 3 (N − 1), _cut + 1, _w + 2
    pub const FIX: usize = 13;
    pub const BYPASS: usize = 31;
}

/// `content` option labels (enum order, final: append only).
pub const CONTENTS: [&str; 2] = ["Music", "Speech"];

/// The read-only meters (README §3.4), in this order.
pub const METERS: [&str; 27] = [
    "state", "gr", "count", "live1_hz", "live1_cut", "live1_w", "live1_kind", "live2_hz", "live2_cut", "live2_w", "live2_kind", "live3_hz", "live3_cut", "live3_w", "live3_kind", "live4_hz", "live4_cut", "live4_w", "live4_kind", "live5_hz", "live5_cut", "live5_w", "live5_kind", "live6_hz", "live6_cut", "live6_w",
    "live6_kind",
];

const MAX_CH: usize = 2;
const POOL: usize = 16;
/// Ramps and fades (s).
const RAMP_S: f32 = 0.020;
/// Below this peak the input counts as silence (−50 dBFS): the floor of what sits before the pedal (a
/// NAM model's hiss) before a patch's signal arrives (gfx-fuzz's `QUIET`).
const QUIET: f32 = 3.16e-3;

/// Width (¢ between half-depth points, at −6 dB) → Q of the RBJ / TPT bell, with the bilinear warp term
/// (README §2.5), deeper is narrower.
pub fn bell_q(hz: f64, cut: f64, w_cents: f64, sr: f64) -> f64 {
    let we = if cut > 6.0 { (w_cents * (6.0 / cut).sqrt()).max(w_cents * 0.5) } else { w_cents };
    let w0 = 2.0 * std::f64::consts::PI * hz.min(0.49 * sr) / sr;
    let warp = if w0 > 1e-9 { w0 / w0.sin() } else { 1.0 };
    1.0 / (2.0 * ((std::f64::consts::LN_2 / 2.0) * (we / 1200.0) * warp).sinh())
}

/// The digital magnitude (dB) of a notch at `f`: the analog prototype at the prewarped frequency.
pub fn bell_db(f: f64, hz: f64, cut: f64, w: f64, sr: f64) -> f64 {
    if cut <= 0.0 {
        return 0.0;
    }
    let hz = hz.clamp(1.0, 0.49 * sr);
    let q = bell_q(hz, cut, w, sr);
    let a = 10f64.powf(-cut / 40.0);
    let om = (std::f64::consts::PI * f.min(0.4999 * sr) / sr).tan() / (std::f64::consts::PI * hz / sr).tan();
    let re = 1.0 - om * om;
    let num = re * re + (om * a / q).powi(2);
    let den = re * re + (om / (q * a)).powi(2);
    10.0 * (num / den).log10()
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Coef {
    a1: f64,
    a2: f64,
    a3: f64,
    m1: f64,
}

fn design(hz: f32, cut: f32, w: f32, sr: f32) -> Coef {
    let srd = sr as f64;
    let f = (hz as f64).clamp(10.0, 0.49 * srd);
    let q = bell_q(f, cut as f64, w as f64, srd);
    let a = 10f64.powf(-(cut as f64) / 40.0);
    let g = (std::f64::consts::PI * f / srd).tan();
    let k = 1.0 / (q * a);
    let a1 = 1.0 / (1.0 + g * (g + k));
    let a2 = g * a1;
    Coef { a1, a2, a3: g * a2, m1: if cut > 0.0 { k * (a * a - 1.0) } else { 0.0 } }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum Owner {
    #[default]
    Free,
    Fixed(u8),
    Live(u32),
    Fading,
}

#[derive(Clone, Copy, Debug, Default)]
struct Section {
    owner: Owner,
    c: Coef,
    step: Coef,
    tgt: Coef,
    left: u32,
    s: [[f64; 2]; MAX_CH],
    /// the target (hz, cut, width)
    hz: f32,
    cut: f32,
    w: f32,
    idle: bool,
}

impl Section {
    fn retarget(&mut self, hz: f32, cut: f32, w: f32, sr: f32, n: u32) {
        if self.hz == hz && self.cut == cut && self.w == w && !self.idle {
            return;
        }
        if self.idle {
            if cut <= 0.0 {
                self.hz = hz;
                self.w = w;
                self.cut = 0.0;
                return;
            }
            self.c = design(hz, 0.0, w, sr);
            self.s = [[0.0; 2]; MAX_CH];
        }
        self.hz = hz;
        self.cut = cut;
        self.w = w;
        self.tgt = design(hz, cut, w, sr);
        let k = 1.0 / n.max(1) as f64;
        self.step = Coef { a1: (self.tgt.a1 - self.c.a1) * k, a2: (self.tgt.a2 - self.c.a2) * k, a3: (self.tgt.a3 - self.c.a3) * k, m1: (self.tgt.m1 - self.c.m1) * k };
        self.left = n.max(1);
        self.idle = false;
    }
    /// At once on (hz, cut, w): a notch of cut 0 goes idle (and a fading section free).
    fn retarget_now(&mut self, hz: f32, cut: f32, w: f32, sr: f32) {
        self.hz = hz;
        self.cut = cut;
        self.w = w;
        self.tgt = design(hz, cut, w, sr);
        self.c = self.tgt;
        self.left = 0;
        if cut <= 0.0 {
            self.idle = true;
            self.s = [[0.0; 2]; MAX_CH];
            if self.owner == Owner::Fading {
                self.owner = Owner::Free;
            }
        } else {
            self.idle = false;
        }
    }
    /// One sample of the coefficient ramp; true when the section has just gone idle.
    #[inline]
    fn advance(&mut self) -> bool {
        if self.left > 0 {
            self.left -= 1;
            if self.left == 0 {
                self.c = self.tgt;
                if self.cut <= 0.0 {
                    self.idle = true;
                    self.s = [[0.0; 2]; MAX_CH];
                    if self.owner == Owner::Fading {
                        self.owner = Owner::Free;
                    }
                    return true;
                }
            } else {
                self.c.a1 += self.step.a1;
                self.c.a2 += self.step.a2;
                self.c.a3 += self.step.a3;
                self.c.m1 += self.step.m1;
            }
        }
        false
    }
    #[inline]
    fn tick(&mut self, ch: usize, v0: f64) -> f64 {
        let c = &self.c;
        let s = &mut self.s[ch];
        let v3 = v0 - s[1];
        let v1 = c.a1 * s[0] + c.a2 * v3;
        let v2 = s[1] + c.a2 * s[0] + c.a3 * v3;
        s[0] = 2.0 * v1 - s[0];
        s[1] = 2.0 * v2 - s[1];
        v0 + c.m1 * v1
    }
}

pub struct Suppressor {
    v: [f32; NP],
    sr: f32,
    nch: usize,
    ramp_n: u32,
    // analysis
    decim: Decim,
    decim_low: Decim,
    fa: f32,
    grids: [Grid; 2],
    level: Level,
    flux: Flux,
    onset_t: f64,
    /// analysis samples since reset
    a_count: u64,
    /// time the policy clock has been stopped (s)
    held_s: f64,
    pol: Policy,
    // audio
    sec: [Section; POOL],
    active: [u8; POOL],
    n_active: usize,
    dirty: bool,
    bypass_g: f32,
    bypass_step: f32,
    /// the polarity gain (+1 / −1), ramped through 0 over 20 ms
    pol_g: f32,
    pol_step: f32,
    shift_mix: f32,
    shift_step: f32,
    ssb: [SsbShifter; MAX_CH],
    osc: Phasor,
    clear_was: bool,
    learn_was: bool,
    fixed_prev: [[f32; 3]; SLOTS],
    meters: [f32; 27],
    /// Bypassed and faded out: nothing runs but the gestures (learn, clear) and the bank's bookkeeping;
    /// the output is the input, bit for bit. The policy's clock is stopped while bypassed anyway.
    dormant: bool,
    /// Something other than silence came in since reset: until then what a patch sets lands at once.
    heard: bool,
    /// Only silence came in since reset: the bypass switches at once too.
    virgin: bool,
    /// A parameter changed (the arrival's landing).
    moved: bool,
}

impl Default for Suppressor {
    fn default() -> Self {
        Self::new()
    }
}

#[inline]
fn idx(v: f32, n: usize) -> usize {
    (v.round().max(0.0) as usize).min(n - 1)
}

impl Suppressor {
    pub fn new() -> Self {
        let v: [f32; NP] = core::array::from_fn(|i| PARAMS[i].default);
        let mut s = Self {
            v,
            sr: 48000.0,
            nch: 1,
            ramp_n: 960,
            decim: Decim::default(),
            decim_low: Decim::default(),
            fa: 48000.0,
            grids: [Grid::new(GridCfg::main(48000.0)), Grid::new(GridCfg::low(48000.0))],
            level: Level::default(),
            flux: Flux::default(),
            onset_t: f64::NEG_INFINITY,
            a_count: 0,
            held_s: 0.0,
            pol: Policy::new(),
            sec: [Section { idle: true, ..Section::default() }; POOL],
            active: [0; POOL],
            n_active: 0,
            dirty: true,
            bypass_g: 1.0,
            bypass_step: 0.0,
            pol_g: 1.0,
            pol_step: 0.0,
            shift_mix: 0.0,
            shift_step: 0.0,
            ssb: [SsbShifter::default(); MAX_CH],
            osc: Phasor::default(),
            clear_was: false,
            learn_was: false,
            fixed_prev: [[0.0; 3]; SLOTS],
            meters: [0.0; 27],
            dormant: false,
            heard: false,
            virgin: true,
            moved: false,
        };
        s.prepare(48000.0, 512, 1);
        s
    }

    /// The analysis rate (the 44.1 / 48 kHz family) and the decimation that reaches it.
    fn analysis_rate(sr: f32) -> (f32, usize) {
        if sr > 130_000.0 {
            (sr / 4.0, 2)
        } else if sr > 65_000.0 {
            (sr / 2.0, 1)
        } else {
            (sr, 0)
        }
    }

    pub fn policy(&self) -> &Policy {
        &self.pol
    }
    pub fn policy_mut(&mut self) -> &mut Policy {
        &mut self.pol
    }
    pub fn stats(&self) -> policy::Stats {
        self.pol.stats
    }
    pub fn grid(&self, g: usize) -> &Grid {
        &self.grids[g]
    }
    /// Turns the event log on (gfx-bench): up to 8,192 events, read with [`Suppressor::take_events`].
    pub fn set_log(&mut self, on: bool) {
        self.pol.log_on = on;
    }
    pub fn take_events(&mut self, out: &mut Vec<policy::Event>) {
        out.extend_from_slice(&self.pol.log);
        self.pol.log.clear();
    }
    /// The detector's time (s since reset).
    pub fn time(&self) -> f64 {
        self.a_count as f64 / self.fa as f64
    }
    fn ptime(&self) -> f64 {
        self.time() - self.held_s
    }

    /// Every notch the path applies or is moving to, as (hz, cut dB, width ¢ at −6 dB).
    pub fn notches(&self) -> Vec<(f32, f32, f32)> {
        self.sec.iter().filter(|s| s.cut > 0.0 && !matches!(s.owner, Owner::Free | Owner::Fading)).map(|s| (s.hz, s.cut, s.w)).collect()
    }

    /// The path's magnitude at `f` (dB) with its notches at their targets (bypass and shift ignored).
    pub fn response_db(&self, f: f64) -> f64 {
        self.sec
            .iter()
            .filter(|s| s.cut > 0.0 && !matches!(s.owner, Owner::Free | Owner::Fading))
            .map(|s| bell_db(f, s.hz as f64, s.cut as f64, s.w as f64, self.sr as f64))
            .sum()
    }

    /// Sticky slots for the persisted state (README §2.4): (hz, cut, width), hz 0 = none.
    pub fn sticky(&self) -> [[f32; 3]; SLOTS] {
        self.pol.sticky()
    }
    /// Brings persisted sticky slots back (after a reset or a session reload).
    pub fn restore_sticky(&mut self, v: &[[f32; 3]; SLOTS]) {
        self.pol.restore_sticky(v);
        self.sync_sections();
    }

    pub fn meters(&self) -> &[f32; 27] {
        &self.meters
    }

    /// Bypassed and faded out: nothing runs (test witness).
    pub fn is_dormant(&self) -> bool {
        self.dormant
    }

    /// Every ramp lands at once: the notches' coefficients, polarity, the shift's mix.
    fn land(&mut self) {
        for sec in self.sec.iter_mut() {
            if !sec.idle {
                let (hz, cut, w) = (sec.hz, sec.cut, sec.w);
                sec.retarget_now(hz, cut, w, self.sr);
            }
        }
        self.dirty = true;
        self.pol_g = if self.v[p::POLARITY] >= 0.5 { -1.0 } else { 1.0 };
        self.pol_step = 0.0;
        self.shift_mix = if self.v[p::SHIFT] > 0.01 { 1.0 } else { 0.0 };
        self.shift_step = 0.0;
        self.moved = false;
    }

    /// Dormant: the main grid's window goes on (the mono input through the decimator), no frame.
    fn feed_window(&mut self, buffers: &[&mut [f32]], nch: usize, from: usize) {
        let n = buffers.first().map_or(0, |b| b.len());
        if nch == 2 {
            for i in from..n {
                if let Some(a) = self.decim.push(0.5 * (buffers[0][i] + buffers[1][i])) {
                    self.grids[0].feed(a);
                }
            }
        } else {
            for &x in &buffers[0][from..n] {
                if let Some(a) = self.decim.push(x) {
                    self.grids[0].feed(a);
                }
            }
        }
    }

    /// The wake: the notches (Fixed bank, Live and sticky slots: the policy is kept, learned notches
    /// survive) land at once on their targets from rest; the analysis restarts on the stream: the main
    /// grid from the window fed while dormant (tracks and spectra forgotten, a frame at once), the low
    /// grid and the onset readers from rest; the policy's clock where it stopped.
    fn wake(&mut self) {
        self.land();
        for sec in self.sec.iter_mut() {
            sec.s = [[0.0; 2]; MAX_CH];
        }
        for s in self.ssb.iter_mut() {
            s.reset();
        }
        // the main grid's window was fed while dormant: its first frame reads it at once (a ring
        // starting at the wake is caught as on a pedal never bypassed); the low grid starts again
        self.grids[0].rewake();
        self.decim_low.reset();
        let stats = self.grids[1].stats;
        self.grids[1].reset();
        self.grids[1].stats = stats;
        self.level.reset();
        self.flux.reset();
        self.dormant = false;
    }

    fn thresh(&self) -> Thresh {
        let v = &self.v;
        let learn = v[p::LEARN] >= 0.5;
        let music = idx(v[p::CONTENT], 2) == 0;
        Thresh::new(v[p::SENS], v[p::FLOOR], v[p::LOWEST], v[p::HIGHEST], music && !learn)
    }

    fn pol_cfg(&self) -> PolCfg {
        let v = &self.v;
        PolCfg {
            speech: idx(v[p::CONTENT], 2) == 1,
            learn: v[p::LEARN] >= 0.5,
            depth: v[p::DEPTH],
            width: v[p::WIDTH],
            lift: v[p::LIFT],
            live_count: idx(v[p::LIVE_COUNT], 7),
        }
    }

    fn alloc_section(&mut self, owner: Owner) -> Option<usize> {
        let i = self.sec.iter().position(|s| s.owner == Owner::Free)?;
        self.sec[i].owner = owner;
        Some(i)
    }

    fn fixed_of(&self, i: usize) -> (f32, f32, f32) {
        let b = p::FIX + 3 * i;
        (self.v[b], self.v[b + 1], self.v[b + 2])
    }

    /// The sections follow the Fixed bank and the policy's slots.
    fn sync_sections(&mut self) {
        let engaged = self.v[p::BYPASS] < 0.5;
        let _ = engaged;
        let n = self.ramp_n;
        let sr = self.sr;
        // Fixed bank: active when hz ≥ 20 and cut > 0; a sticky slot equal to it hands its section over
        for i in 0..SLOTS {
            let (hz, cut, w) = self.fixed_of(i);
            let on = hz >= 20.0 && cut > 0.0;
            let si = self.sec.iter().position(|s| s.owner == Owner::Fixed(i as u8));
            match (on, si) {
                (true, Some(si)) => self.sec[si].retarget(hz, cut, w, sr, n),
                (true, None) => {
                    let sticky = (0..SLOTS).find(|&k| {
                        let s = &self.pol.slots[k];
                        s.kind == Kind::Sticky && (s.hz / hz - 1.0).abs() <= 0.02 && (s.cut - cut).abs() <= 1.0
                    });
                    let adopted = sticky.and_then(|k| {
                        let uid = self.pol.slots[k].uid;
                        let si = self.sec.iter().position(|s| s.owner == Owner::Live(uid))?;
                        self.pol.slots[k] = policy::Slot::default();
                        self.sec[si].owner = Owner::Fixed(i as u8);
                        Some(si)
                    });
                    let si = adopted.or_else(|| self.alloc_section(Owner::Fixed(i as u8)));
                    if let Some(si) = si {
                        self.sec[si].retarget(hz, cut, w, sr, n);
                    }
                }
                (false, Some(si)) => {
                    self.sec[si].owner = Owner::Fading;
                    let (h, w) = (self.sec[si].hz, self.sec[si].w);
                    self.sec[si].retarget(h, 0.0, w, sr, n);
                }
                (false, None) => {}
            }
        }
        // Live: each busy slot's notch
        for si in 0..POOL {
            if let Owner::Live(uid) = self.sec[si].owner {
                if !self.pol.slots.iter().any(|s| s.busy() && s.uid == uid) {
                    self.sec[si].owner = Owner::Fading;
                    let (h, w) = (self.sec[si].hz, self.sec[si].w);
                    self.sec[si].retarget(h, 0.0, w, sr, n);
                }
            }
        }
        for k in 0..policy::ALL {
            let s = self.pol.slots[k];
            if !s.busy() {
                continue;
            }
            let si = self.sec.iter().position(|x| x.owner == Owner::Live(s.uid)).or_else(|| self.alloc_section(Owner::Live(s.uid)));
            if let Some(si) = si {
                self.sec[si].retarget(s.hz, s.cut, s.w, sr, n);
            }
        }
        self.dirty = true;
    }

    fn rebuild_active(&mut self) {
        self.n_active = 0;
        for i in 0..POOL {
            if !self.sec[i].idle {
                self.active[self.n_active] = i as u8;
                self.n_active += 1;
            }
        }
        self.dirty = false;
    }

    fn publish(&mut self) {
        let t = self.ptime();
        let learn = self.v[p::LEARN] >= 0.5;
        let mut gr = 0.0f32;
        let mut count = 0;
        for s in self.sec.iter() {
            if s.cut > 0.0 && !matches!(s.owner, Owner::Free | Owner::Fading) {
                gr = gr.max(s.cut);
                count += 1;
            }
        }
        self.meters[0] = self.pol.state(t, learn);
        self.meters[1] = gr;
        self.meters[2] = count as f32;
        for i in 0..SLOTS {
            let s = &self.pol.slots[i];
            let b = 3 + 4 * i;
            if s.busy() {
                self.meters[b] = s.hz;
                self.meters[b + 1] = s.cut;
                self.meters[b + 2] = s.w;
                self.meters[b + 3] = if s.learning { 4.0 } else { s.kind as u8 as f32 };
            } else {
                self.meters[b..b + 4].copy_from_slice(&[0.0; 4]);
            }
        }
    }

    fn analysis_frame(&mut self, g: usize) {
        let th = self.thresh();
        let cfg = self.pol_cfg();
        let t = self.time();
        let pt = self.ptime();
        let engaged = self.v[p::BYPASS] < 0.5;
        self.grids[g].frame(t, self.onset_t, &th);
        let dt = self.grids[g].cfg.dt();
        // the suspects leave the grid for the policy (no allocation: a fixed-capacity copy)
        let mut sus = [detect::Suspect::default(); detect::MAX_TRACKS];
        let ns = self.grids[g].suspects.len();
        sus[..ns].copy_from_slice(&self.grids[g].suspects);
        self.pol.t_offset = t - pt;
        self.pol.frame(g, &mut self.grids[g], pt, dt, &cfg, &sus[..ns], engaged);
        self.sync_sections();
        self.publish();
    }
}

impl Effect for Suppressor {
    fn params(&self) -> &'static [ParamInfo] {
        &PARAMS
    }

    fn prepare(&mut self, sample_rate: f32, _max_block: usize, channels: usize) {
        self.sr = sample_rate;
        self.nch = channels.clamp(1, MAX_CH);
        self.ramp_n = ((RAMP_S * sample_rate).round() as u32).max(1);
        let (fa, st) = Self::analysis_rate(sample_rate);
        self.fa = fa;
        self.decim.set_stages(st);
        self.decim_low.set_stages(2);
        if (self.grids[0].cfg.fs - fa).abs() > 0.5 {
            self.grids = [Grid::new(GridCfg::main(fa)), Grid::new(GridCfg::low(fa))];
        }
        self.level.prepare(fa);
        self.flux.prepare(fa);
        let d = HilbertDesign::for_rate(sample_rate as f64);
        self.ssb = [SsbShifter::new(&d); MAX_CH];
        self.reset();
    }

    fn reset(&mut self) {
        self.decim.reset();
        self.decim_low.reset();
        for g in self.grids.iter_mut() {
            g.reset();
        }
        self.level.reset();
        self.flux.reset();
        self.onset_t = f64::NEG_INFINITY;
        self.a_count = 0;
        self.held_s = 0.0;
        let log_on = self.pol.log_on;
        self.pol.reset();
        self.pol.log_on = log_on;
        self.pol.set_learn(self.v[p::LEARN] >= 0.5);
        self.learn_was = self.v[p::LEARN] >= 0.5;
        self.clear_was = self.v[p::CLEAR] >= 0.5;
        self.sec = [Section { idle: true, ..Section::default() }; POOL];
        // the Fixed bank starts settled
        for i in 0..SLOTS {
            let (hz, cut, w) = self.fixed_of(i);
            if hz >= 20.0 && cut > 0.0 {
                self.sec[i].owner = Owner::Fixed(i as u8);
                self.sec[i].retarget(hz, cut, w, self.sr, 1);
                self.sec[i].advance();
            }
            self.fixed_prev[i] = [hz, cut, w];
        }
        self.bypass_g = if self.v[p::BYPASS] >= 0.5 { 0.0 } else { 1.0 };
        self.bypass_step = 0.0;
        self.pol_g = if self.v[p::POLARITY] >= 0.5 { -1.0 } else { 1.0 };
        self.pol_step = 0.0;
        self.shift_mix = if self.v[p::SHIFT] > 0.01 { 1.0 } else { 0.0 };
        self.shift_step = 0.0;
        for s in self.ssb.iter_mut() {
            s.reset();
        }
        self.osc.reset();
        self.meters = [0.0; 27];
        self.rebuild_active();
        self.dormant = false;
        self.heard = false;
        self.virgin = true;
        self.moved = false;
    }

    fn set_param(&mut self, id: &str, value: f32) {
        if let Some(i) = PARAMS.iter().position(|q| q.id == id) {
            let pi = &PARAMS[i];
            let value = match pi.kind {
                ParamKind::Int | ParamKind::Enum(_) => value.round(),
                ParamKind::Bool => {
                    if value >= 0.5 {
                        1.0
                    } else {
                        0.0
                    }
                }
                ParamKind::Float => value,
            };
            let v = value.clamp(pi.min, pi.max);
            if v != self.v[i] {
                self.moved = true;
            }
            self.v[i] = v;
        }
    }

    fn meter(&self, id: &str) -> Option<f32> {
        METERS.iter().position(|m| *m == id).map(|k| self.meters[k])
    }

    fn process(&mut self, buffers: &mut [&mut [f32]]) {
        let n = buffers.first().map_or(0, |b| b.len());
        let nch = buffers.len().min(self.nch).max(1);
        // gestures and block-rate settings
        let learn = self.v[p::LEARN] >= 0.5;
        if learn != self.learn_was {
            self.pol.set_learn(learn);
            self.learn_was = learn;
        }
        let clear = self.v[p::CLEAR] >= 0.5;
        if clear && !self.clear_was {
            self.pol.clear();
            for g in self.grids.iter_mut() {
                g.clear_tracks();
            }
        }
        self.clear_was = clear;
        let fixed_now: [[f32; 3]; SLOTS] = core::array::from_fn(|i| {
            let (a, b, c) = self.fixed_of(i);
            [a, b, c]
        });
        if fixed_now != self.fixed_prev || clear {
            self.fixed_prev = fixed_now;
        }
        self.sync_sections();
        let engaged = self.v[p::BYPASS] < 0.5;
        if self.dormant {
            if !engaged {
                // bypassed and faded out: the input, untouched
                if self.virgin {
                    self.virgin = buffers[..nch].iter().all(|b| b.iter().all(|v| v.abs() < QUIET));
                }
                self.feed_window(buffers, nch, 0);
                if n > 0 {
                    self.publish();
                }
                return;
            }
            // switched on: the notches land from rest, the analysis restarts; the bypass fades in
            self.wake();
        }
        if !self.heard && self.moved {
            // nothing heard yet: a patch lands at once
            self.land();
        }
        let bt = if engaged { 1.0 } else { 0.0 };
        if self.bypass_g != bt {
            // a linear ramp at one rate (20 ms from end to end) that reaches its end: recomputed from
            // what is left at each block, it only approached it
            self.bypass_step = (bt - self.bypass_g).signum() / self.ramp_n as f32;
        }
        let shift_hz = self.v[p::SHIFT] as f64;
        let st = if shift_hz > 0.01 { 1.0 } else { 0.0 };
        if self.shift_mix != st {
            self.shift_step = (st - self.shift_mix) / self.ramp_n as f32;
        }
        let pt = if self.v[p::POLARITY] >= 0.5 { -1.0 } else { 1.0 };
        if self.pol_g != pt {
            self.pol_step = (pt - self.pol_g) / self.ramp_n as f32;
        }
        let a_dt = 1.0 / self.fa as f64;
        let srd = self.sr as f64;
        for i in 0..n {
            if !self.heard || self.virgin {
                let mut pk = 0.0f32;
                for c in 0..nch {
                    pk = pk.max(buffers[c][i].abs());
                }
                self.heard = self.heard || pk >= QUIET;
                self.virgin = self.virgin && pk < QUIET;
                if self.virgin && self.bypass_step != 0.0 {
                    // only silence so far: the bypass switches at once
                    self.bypass_g = bt;
                    self.bypass_step = 0.0;
                }
            }
            if !engaged && self.bypass_g == 0.0 && self.bypass_step == 0.0 {
                // faded out: from here on the input, untouched, and nothing runs
                self.dormant = true;
                self.feed_window(buffers, nch, i);
                break;
            }
            // analysis: the input before any notch
            let mono = if nch == 2 { 0.5 * (buffers[0][i] + buffers[1][i]) } else { buffers[0][i] };
            if let Some(a) = self.decim.push(mono) {
                self.a_count += 1;
                if !engaged {
                    self.held_s += a_dt;
                }
                self.level.next(a, -70.0);
                if self.flux.next(a, self.level.phrase_db(), Flux::delta_for(0.5)) {
                    self.onset_t = self.time();
                }
                if self.grids[0].push(a) {
                    self.analysis_frame(0);
                }
                if let Some(b) = self.decim_low.push(a) {
                    if self.grids[1].push(b) {
                        self.analysis_frame(1);
                    }
                }
            }
            if self.dirty {
                self.rebuild_active();
            }
            // audio
            let mut x = [0.0f64; MAX_CH];
            for c in 0..nch {
                x[c] = buffers[c][i] as f64;
            }
            let mut y = x;
            if self.pol_step != 0.0 {
                self.pol_g += self.pol_step;
                if (self.pol_step > 0.0 && self.pol_g >= 1.0) || (self.pol_step < 0.0 && self.pol_g <= -1.0) {
                    self.pol_g = self.pol_g.clamp(-1.0, 1.0);
                    self.pol_step = 0.0;
                }
            }
            if self.pol_g != 1.0 {
                let g = self.pol_g as f64;
                for c in 0..nch {
                    y[c] *= g;
                }
            }
            let mut went_idle = false;
            for a in 0..self.n_active {
                let s = &mut self.sec[self.active[a] as usize];
                went_idle |= s.advance();
                for c in 0..nch {
                    y[c] = s.tick(c, y[c]);
                }
            }
            if went_idle {
                self.dirty = true;
            }
            if self.shift_step != 0.0 {
                self.shift_mix += self.shift_step;
                if (self.shift_step > 0.0 && self.shift_mix >= 1.0) || (self.shift_step < 0.0 && self.shift_mix <= 0.0) {
                    self.shift_mix = self.shift_mix.clamp(0.0, 1.0);
                    self.shift_step = 0.0;
                    if self.shift_mix == 0.0 {
                        for s in self.ssb.iter_mut() {
                            s.reset();
                        }
                    }
                }
            }
            if self.shift_mix > 0.0 {
                self.osc.advance(shift_hz, srd);
                let (cs, sn) = self.osc.cos_sin();
                let m = self.shift_mix as f64;
                for c in 0..nch {
                    let w = self.ssb[c].shift(y[c], cs, sn, 1.0);
                    y[c] += m * (w.0 - y[c]);
                }
            }
            if self.bypass_step != 0.0 {
                self.bypass_g += self.bypass_step;
                if (self.bypass_step > 0.0 && self.bypass_g >= 1.0) || (self.bypass_step < 0.0 && self.bypass_g <= 0.0) {
                    self.bypass_g = self.bypass_g.clamp(0.0, 1.0);
                    self.bypass_step = 0.0;
                }
            }
            if self.bypass_g >= 1.0 {
                for c in 0..nch {
                    buffers[c][i] = y[c] as f32;
                }
            } else if self.bypass_g > 0.0 {
                let g = self.bypass_g as f64;
                for c in 0..nch {
                    buffers[c][i] = (x[c] + g * (y[c] - x[c])) as f32;
                }
            }
            // bypass_g == 0: the input, untouched
        }
        if n > 0 {
            self.publish();
        }
    }
}
