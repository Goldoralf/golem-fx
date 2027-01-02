// SPDX-License-Identifier: GPL-3.0-or-later
//! gfx-upright — golem's bass transformer (design: README.md): a fretted electric bass's clean DI in,
//! an upright (steel or gut), a fretless with its mwah, an acoustic bass guitar or a foam-muted bass
//! out. Block `bass-sim`.
//!
//! - **Control** (control.rs, §2.2): levels, picks, legato (Flux, YIN through `PitchJump`), the held f0,
//!   events and their strength, the attack share, the band detectors, the slap burst. Once per sample.
//! - **Voice** (voice.rs), per model, twice during a 30 ms model / pickup crossfade: source (EMF inverse,
//!   position shelf, pluck shelf, string tilt; acoustic models), `top`, attack shelves (§2.4), growl
//!   (§2.5: a pitch-relative moving peak), the **note shaper** (§2.6: a 4-band LR8 tree (README As coded) whose gains
//!   follow the time since the note began, re-armed by picks, legato events and the band rule), the
//!   slap (§2.8), the body (§2.7: gfx-dsp `body` with the Upright table or gfx-acoustic's Jumbo at
//!   125 %, the radiation high-pass, the piezo voice).
//! - **Output** (§2.9): `low_cut`, the one-knob compressor (gfx-comp, gfx-acoustic's law), × K(model)
//!   × `level`, `mix` (linear crossfade with the DI through the tree's all-pass twin while the shaper
//!   runs), bypass 10 ms.
//!
//! Zero latency. Control ticks run on the sample clock (8, 16 and 32 samples), so any block size
//! renders the same. Stereo 2 / 2: the mean of the channels runs once; the body's high band is
//! decorrelated by `width`.

#![allow(clippy::needless_range_loop)]

pub mod bodies;
pub mod control;
pub mod voice;

#[cfg(feature = "plugin")]
pub mod plugin;

#[cfg(test)]
mod tests;

use control::{Control, LAW_N};
use gfx_acoustic::comp_settings;
use gfx_comp::Comp;
use gfx_dsp::body::{Kernels, CTL, FIR_LEN};
use gfx_dsp::exp_smooth::ExpSmoother;
use gfx_dsp::smooth::OnePole;
use gfx_dsp::svf::{Svf, SvfMode};
use gfx_dsp::{Effect, ParamInfo};
use voice::Voice;

/// Parameter indices (PARAMS order).
pub mod p {
    pub const MODEL: usize = 0;
    pub const GROWL: usize = 1;
    pub const DECAY: usize = 2;
    pub const BODY: usize = 3;
    pub const ATTACK: usize = 4;
    pub const MIX: usize = 5;
    pub const PICKUP: usize = 6;
    pub const PICKUP_POS: usize = 7;
    pub const LOW_NOTE: usize = 8;
    pub const SENS: usize = 9;
    pub const LEGATO: usize = 10;
    pub const FLOOR: usize = 11;
    pub const GROWL_PITCH: usize = 12;
    pub const GROWL_SPEED: usize = 13;
    pub const TOP: usize = 14;
    pub const SIZE: usize = 15;
    pub const PIEZO: usize = 16;
    pub const SLAP: usize = 17;
    pub const LOW_CUT: usize = 18;
    pub const COMP: usize = 19;
    pub const WIDTH: usize = 20;
    pub const LEVEL: usize = 21;
    pub const BYPASS: usize = 22;
}

pub const NP: usize = 23;

pub static PARAMS: [ParamInfo; NP] = [
    ParamInfo::enumeration("model", "Model", 6, 0),
    ParamInfo::float("growl", "Growl", 0.0, 100.0, 50.0).with_exp(),
    ParamInfo::float("decay", "Decay", 0.0, 100.0, 50.0).with_exp(),
    ParamInfo::float("body", "Body", 0.0, 100.0, 50.0).with_exp(),
    ParamInfo::float("attack", "Attack", 0.0, 100.0, 50.0).with_exp(),
    ParamInfo::float("mix", "Mix", 0.0, 100.0, 100.0).with_exp(),
    ParamInfo::enumeration("pickup", "Pickup", 5, 0),
    ParamInfo::enumeration("pickup_pos", "Pickup Position", 6, 0),
    ParamInfo::float("low_note", "Lowest Note", 20.0, 100.0, 41.2),
    ParamInfo::float("sens", "Sensitivity", 0.0, 100.0, 50.0),
    ParamInfo::float("legato", "Legato", 0.0, 100.0, 50.0),
    ParamInfo::float("floor", "Floor", -90.0, -40.0, -70.0),
    ParamInfo::float("growl_pitch", "Growl Pitch", 0.0, 100.0, 50.0).with_exp(),
    ParamInfo::float("growl_speed", "Growl Speed", 0.0, 100.0, 50.0),
    ParamInfo::float("top", "Top", 0.0, 100.0, 50.0).with_exp(),
    ParamInfo::float("size", "Size", 70.0, 140.0, 100.0).with_exp(),
    ParamInfo::float("piezo", "Piezo Blend", 0.0, 100.0, 0.0).with_exp(),
    ParamInfo::float("slap", "Slap", 0.0, 100.0, 0.0),
    ParamInfo::float("low_cut", "Low Cut", 20.0, 300.0, 20.0),
    ParamInfo::float("comp", "Comp", 0.0, 100.0, 0.0),
    ParamInfo::float("width", "Width", 0.0, 100.0, 40.0),
    ParamInfo::float("level", "Level", -24.0, 12.0, 0.0).with_exp(),
    ParamInfo::boolean("bypass", "Bypass", false),
];

/// `model` option labels (enum order, final: append only).
pub const MODELS: [&str; 6] = ["Upright", "Gut Upright", "Fretless", "Fretless Flat", "Acoustic Bass", "Muted"];
/// gfx-acoustic's list (README §2.3): J = Single Coil, P / MM = Humbucker.
pub const PICKUPS: [&str; 5] = gfx_acoustic::PICKUPS;
/// gfx-acoustic's list with `Neck + Bridge` appended here only.
pub const POSITIONS: [&str; 6] = ["Neck", "Middle", "Bridge", "Neck + Middle", "Middle + Bridge", "Neck + Bridge"];
/// x_p from the bridge (m) per `pickup_pos` [U]: a parallel pair is the mean of the two (README §2.3).
pub const POSITION_X: [f64; 6] = [0.140, 0.095, 0.042, 0.1175, 0.0685, 0.091];

/// The body a model runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Body {
    None,
    Upright,
    Jumbo,
}

/// A model's growl (README §2.5): h_start → h_end, τ_h (s), τ_b (s), G_m (dB), Q.
#[derive(Clone, Copy, Debug)]
pub struct GrowlV {
    pub h_start: f64,
    pub h_end: f64,
    pub tau_h: f64,
    pub tau_b: f64,
    pub g_m: f64,
    pub q: f64,
}

/// A model's voicing (README §2.3 – 2.7) [U: voicings for the ear], and its level constant K.
#[derive(Clone, Copy, Debug)]
pub struct Voicing {
    /// attack shelves at 50 %: HF (1.2 kHz) and thump (180 Hz), dB
    pub att_hi: f64,
    pub att_lo: f64,
    pub growl: Option<GrowlV>,
    /// the shaper's hold (s) and output T60 targets per band (s): < 150 Hz, 150 – 500, 500 – 1.6 k, > 1.6 k
    pub hold: f64,
    pub t60: [f64; 4],
    pub pluck: bool,
    /// string tilt: high shelf at 1.2 kHz (dB)
    pub tilt_db: f64,
    pub body: Body,
    /// the Jumbo's size scale (1.25), 1 otherwise
    pub size_scale: f32,
    /// K (dB): `level` 0 = the bypass loudness at the defaults on golem's bass DIs (gfx-bench upright)
    pub k_db: f64,
}

/// golem's bass DI, measured (README §1.5): T60 per band (s).
pub const T60_DI: [f64; 4] = [14.0, 10.0, 4.5, 6.0];

pub const VOICINGS: [Voicing; 6] = [
    // Upright (steel, jazz)
    Voicing {
        att_hi: -6.0,
        att_lo: 3.0,
        growl: Some(GrowlV { h_start: 6.0, h_end: 3.0, tau_h: 0.150, tau_b: 0.005, g_m: 6.0, q: 2.0 }),
        hold: 0.040,
        t60: [2.5, 1.2, 0.5, 0.25],
        pluck: true,
        tilt_db: 0.0,
        body: Body::Upright,
        size_scale: 1.0,
        k_db: -3.9,
    },
    // Gut Upright
    Voicing {
        att_hi: -3.0,
        att_lo: 4.0,
        growl: Some(GrowlV { h_start: 5.0, h_end: 2.5, tau_h: 0.100, tau_b: 0.005, g_m: 4.0, q: 2.0 }),
        hold: 0.030,
        t60: [1.2, 0.6, 0.25, 0.12],
        pluck: true,
        tilt_db: -4.0,
        body: Body::Upright,
        size_scale: 1.0,
        k_db: -2.8,
    },
    // Fretless
    Voicing {
        att_hi: -9.0,
        att_lo: 0.0,
        growl: Some(GrowlV { h_start: 12.0, h_end: 5.0, tau_h: 0.300, tau_b: 0.080, g_m: 8.0, q: 2.5 }),
        hold: 0.060,
        t60: [10.0, 10.0, 7.0, 6.0],
        pluck: false,
        tilt_db: 0.0,
        body: Body::None,
        size_scale: 1.0,
        k_db: -0.5,
    },
    // Fretless Flat
    Voicing {
        att_hi: -10.0,
        att_lo: 0.0,
        growl: Some(GrowlV { h_start: 8.0, h_end: 4.0, tau_h: 0.350, tau_b: 0.100, g_m: 4.0, q: 2.5 }),
        hold: 0.060,
        t60: [10.0, 8.0, 6.0, 3.0],
        pluck: false,
        tilt_db: 0.0,
        body: Body::None,
        size_scale: 1.0,
        k_db: -0.1,
    },
    // Acoustic Bass (gfx-acoustic's Jumbo at 125 %)
    Voicing {
        att_hi: -2.0,
        att_lo: 1.0,
        growl: None,
        hold: 0.030,
        t60: [4.0, 2.0, 1.0, 0.5],
        pluck: false,
        tilt_db: 0.0,
        body: Body::Jumbo,
        size_scale: 1.25,
        k_db: -3.2,
    },
    // Muted
    Voicing {
        att_hi: -8.0,
        att_lo: 3.0,
        growl: None,
        hold: 0.015,
        t60: [0.6, 0.3, 0.15, 0.08],
        pluck: false,
        tilt_db: 0.0,
        body: Body::None,
        size_scale: 1.0,
        k_db: 3.2,
    },
];

/// Model `m`'s ρ_b (dB / s) at `decay` 50 %: 60 / T60_target − 60 / T60_DI (README §2.6).
pub fn model_rho(m: usize) -> [f64; 4] {
    let t = VOICINGS[m].t60;
    std::array::from_fn(|b| 60.0 / t[b] - 60.0 / T60_DI[b])
}

/// The piezo voice's level match re the miked body (linear): its power came out 0.6 dB under the
/// body's on golem's three bass DIs, mean over Upright, Gut Upright and Acoustic Bass (`gfx-bench upright
/// --levels`).
pub const PIEZO_MATCH: f64 = 1.072;

const MAX_CH: usize = 2;
const CHUNK: usize = 64;
const FADE_S: f64 = 0.030;
const STAGE_FADE_S: f64 = 0.020;
/// The growl's coefficient period (samples).
const GROWL_N: u64 = 16;

static UPRIGHT_FIR: &[u8] = include_bytes!("../data/upright.f32");

/// The Upright table's kernel for slot `k` at 48 kHz.
pub fn upright_kernel_48k(k: usize) -> Vec<f32> {
    let off = k * FIR_LEN * 4;
    UPRIGHT_FIR[off..off + FIR_LEN * 4].as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect()
}

#[inline]
fn idx(v: f32, n: usize) -> usize {
    (v.round().max(0.0) as usize).min(n - 1)
}

#[inline]
fn db(x: f64) -> f64 {
    10f64.powf(x / 20.0)
}

/// A 20 ms linear on / off fade of a stage (bit-exact off once it reaches 0).
#[derive(Clone, Copy, Debug, Default)]
struct StageFade {
    u: f64,
    step: f64,
    on: bool,
}

impl StageFade {
    #[inline]
    fn next(&mut self) -> f64 {
        if self.on {
            if self.u < 1.0 {
                self.u = (self.u + self.step).min(1.0);
            }
        } else if self.u > 0.0 {
            self.u = (self.u - self.step).max(0.0);
        }
        self.u
    }
}

struct Smooth {
    growl: ExpSmoother,
    decay: ExpSmoother,
    body: ExpSmoother,
    attack: ExpSmoother,
    top: ExpSmoother,
    growl_pitch: ExpSmoother,
    size: ExpSmoother,
    growl_speed: OnePole,
    low_cut: OnePole,
    comp: OnePole,
    width: OnePole,
}

/// Below this peak the input counts as silence (−50 dBFS): the floor of what sits before the pedal (a
/// NAM model's hiss) before a patch's signal arrives (gfx-fuzz's `QUIET`).
const QUIET: f32 = 3.16e-3;
/// Leaving the dormant bypass: the bass runs unheard this long (the bypass held at 1), its input faded
/// in over the first half, before the bypass glides off (`tests::wake_hold_survey`: on a held note the
/// thump below 20 Hz 0.038 → 0.016; 15 and 20 ms do no better, the figure follows the note's phase).
const WAKE_MS: f32 = 10.0;
/// Leaving the dormant bypass, the restarted detectors' events are swallowed this long: what they
/// take for an onset is the note already sounding (no slap, no attack shelves, no growl sweep).
const WAKE_MUTE_MS: f32 = 60.0;

pub struct Upright {
    v: [f32; NP],
    fs: f32,
    channels: usize,
    clock: u64,
    tick: u64,
    ctl: Control,
    voices: [Voice; 2],
    fading: bool,
    fade: f64,
    fade_step: f64,
    k_up: Kernels,
    k_jumbo: Kernels,
    sm: Smooth,
    mix: ExpSmoother,
    level: ExpSmoother,
    piezo: ExpSmoother,
    // per CTL tick values
    growl_amt: f32,
    attack_amt: f32,
    decay_amt: f32,
    growl_pitch: f32,
    growl_speed: f32,
    top_db: f32,
    top_on: bool,
    body_g: f64,
    body_step: f64,
    sh_fade: StageFade,
    growl_fade: StageFade,
    low_cut: [Svf; MAX_CH],
    low_cut_on: bool,
    comp: Comp,
    comp_on: bool,
    comp_set: Option<f32>,
    applied: [f32; 4],
    wet: [Vec<f32>; MAX_CH],
    dry: Vec<f32>,
    bypass: f64,
    bypass_step: f64,
    state: f32,
    growl_last: (f64, f64),
    /// Bypassed and settled: nothing runs, the buffers are left as they are (output = input bit for
    /// bit). Left when the bypass is switched off: the bass restarts from rest on the settings.
    dormant: bool,
    /// Something other than silence came in since the last rest: until then what a patch sets lands
    /// at once (no glide, no voice crossfade).
    heard: bool,
    /// Only silence came in since reset: the bypass switches at once too.
    virgin: bool,
    dirty: bool,
    wake_hold: u32,
    /// The wake's input fade-in: samples into it, its length (0: none)
    wake_at: u32,
    wake_len: u32,
    /// Tests: the wake hold (ms).
    #[doc(hidden)]
    pub wake_ms: f32,
}

impl Default for Upright {
    fn default() -> Self {
        Self::new()
    }
}

impl Upright {
    pub fn new() -> Self {
        let v: [f32; NP] = std::array::from_fn(|i| PARAMS[i].default);
        let es = |i: usize| ExpSmoother::new(PARAMS[i].min, PARAMS[i].max, PARAMS[i].default);
        let op = |i: usize, ms: f32| OnePole::new(ms, PARAMS[i].default, 1e-4);
        Self {
            v,
            fs: 48000.0,
            channels: 1,
            clock: 0,
            tick: 0,
            ctl: Control::default(),
            voices: [Voice::default(), Voice::default()],
            fading: false,
            fade: 0.0,
            fade_step: 0.0,
            k_up: Kernels::default(),
            k_jumbo: Kernels::default(),
            sm: Smooth {
                growl: es(p::GROWL),
                decay: es(p::DECAY),
                body: es(p::BODY),
                attack: es(p::ATTACK),
                top: es(p::TOP),
                growl_pitch: es(p::GROWL_PITCH),
                size: es(p::SIZE),
                growl_speed: op(p::GROWL_SPEED, 30.0),
                low_cut: op(p::LOW_CUT, 30.0),
                comp: op(p::COMP, 20.0),
                width: op(p::WIDTH, 20.0),
            },
            mix: es(p::MIX),
            level: es(p::LEVEL),
            piezo: es(p::PIEZO),
            growl_amt: 50.0,
            attack_amt: 50.0,
            decay_amt: 50.0,
            growl_pitch: 50.0,
            growl_speed: 50.0,
            top_db: 0.0,
            top_on: false,
            body_g: 1.0,
            body_step: 0.0,
            sh_fade: StageFade::default(),
            growl_fade: StageFade::default(),
            low_cut: [Svf::new(), Svf::new()],
            low_cut_on: false,
            comp: Comp::new(),
            comp_on: false,
            comp_set: None,
            applied: [f32::NAN; 4],
            wet: [vec![0.0; CHUNK], vec![0.0; CHUNK]],
            dry: vec![0.0; CHUNK],
            bypass: 0.0,
            bypass_step: 0.0,
            state: 0.0,
            growl_last: (0.0, 0.0),
            dormant: false,
            heard: false,
            virgin: false,
            dirty: false,
            wake_hold: 0,
            wake_at: 0,
            wake_len: 0,
            wake_ms: WAKE_MS,
        }
    }

    pub fn values(&self) -> [f32; NP] {
        self.v
    }

    fn model(&self) -> usize {
        idx(self.v[p::MODEL], MODELS.len())
    }

    /// The compressor's gain reduction (dB), the `gr` meter.
    pub fn gain_reduction_db(&self) -> f32 {
        if self.comp_on {
            self.comp.gain_reduction_db()
        } else {
            0.0
        }
    }

    /// The `state` meter: 0 silent · 1 attack / hold · 2 decay · 3 lengthened.
    pub fn state(&self) -> f32 {
        self.state
    }

    /// The control side chain (tests, the bench).
    pub fn control(&self) -> &Control {
        &self.ctl
    }

    /// The control side chain, mutable (the bench's gate runner: Flux on / off).
    pub fn control_mut(&mut self) -> &mut Control {
        &mut self.ctl
    }

    /// The running voice's band gains (dB, low → high) (tests, the bench).
    pub fn band_gains_db(&self) -> [f64; 4] {
        self.voices[0].sh.gains_db()
    }

    /// The running voice's growl centre and gain at the last growl tick (tests).
    pub fn growl_reading(&self) -> (f64, f64) {
        self.growl_last
    }

    fn body_gain(body: f32) -> f64 {
        db((body as f64 - 50.0) * 0.24)
    }

    fn mic_positions(&self, kind: Body, width: f32) -> [f32; 2] {
        if self.channels < 2 {
            return [0.5, 0.5];
        }
        let w = width / 100.0;
        match kind {
            Body::Jumbo => [0.5, (0.5 + 0.3 * w).min(1.0)],
            _ => [0.5, (0.5 + 0.5 * w).min(1.0)],
        }
    }

    fn body_size(&self, model: usize, size: f32) -> f32 {
        size * VOICINGS[model].size_scale
    }

    fn load_body(&mut self, slot: usize, width: f32, size: f32) {
        let m = self.voices[slot].model;
        let kind = VOICINGS[m].body;
        let mic = self.mic_positions(kind, width);
        let sz = self.body_size(m, size);
        match kind {
            Body::Upright => self.voices[slot].body.load(&bodies::UPRIGHT, &self.k_up.k[0], mic, sz),
            Body::Jumbo => self.voices[slot].body.load(&gfx_acoustic::bodies::BODIES[1], &self.k_jumbo.k[0], mic, sz),
            Body::None => {}
        }
        self.voices[slot].body.model = m;
    }

    /// Settles every smoother and structure on the current values (prepare, reset).
    fn settle_all(&mut self) {
        self.restart();
        self.bypass = if self.v[p::BYPASS] > 0.5 { 1.0 } else { 0.0 };
        self.clock = 0;
        self.tick = 0;
        self.virgin = true;
    }

    /// Bypassed and settled (tests, golem-rack's load figures).
    pub fn is_dormant(&self) -> bool {
        self.dormant
    }

    /// Every smoother, detector and structure from rest on the current values, the bypass and the clock
    /// kept (`settle_all`, leaving the dormant bypass, a patch landing before any signal).
    fn restart(&mut self) {
        self.dormant = false;
        self.heard = false;
        self.dirty = false;
        self.wake_hold = 0;
        self.wake_len = 0;
        for v in self.voices.iter_mut() {
            v.reset();
        }
        let v = self.v;
        let fs = self.fs;
        self.sm.growl.settle(v[p::GROWL]);
        self.sm.decay.settle(v[p::DECAY]);
        self.sm.body.settle(v[p::BODY]);
        self.sm.attack.settle(v[p::ATTACK]);
        self.sm.top.settle(v[p::TOP]);
        self.sm.growl_pitch.settle(v[p::GROWL_PITCH]);
        self.sm.size.settle(v[p::SIZE]);
        for (s, i) in [(&mut self.sm.growl_speed, p::GROWL_SPEED), (&mut self.sm.low_cut, p::LOW_CUT), (&mut self.sm.comp, p::COMP), (&mut self.sm.width, p::WIDTH)] {
            s.set_immediate(v[i]);
        }
        self.mix.settle(v[p::MIX]);
        self.level.settle(v[p::LEVEL]);
        self.piezo.settle(v[p::PIEZO]);
        self.growl_amt = v[p::GROWL];
        self.attack_amt = v[p::ATTACK];
        self.decay_amt = v[p::DECAY];
        self.growl_pitch = v[p::GROWL_PITCH];
        self.growl_speed = v[p::GROWL_SPEED];
        self.sh_fade = StageFade { u: if v[p::DECAY] > 0.0 { 1.0 } else { 0.0 }, step: self.sh_fade.step, on: v[p::DECAY] > 0.0 };
        let gm = VOICINGS[self.model()].growl.is_some();
        self.growl_fade = StageFade { u: if v[p::GROWL] > 0.0 && gm { 1.0 } else { 0.0 }, step: self.growl_fade.step, on: v[p::GROWL] > 0.0 && gm };
        // the control side chain
        self.ctl.floor = v[p::FLOOR];
        self.ctl.sens = v[p::SENS];
        self.ctl.legato = v[p::LEGATO];
        self.ctl.low_note = v[p::LOW_NOTE];
        self.ctl.slap_amount = v[p::SLAP];
        self.ctl.apply_settings();
        self.applied = [v[p::LOW_NOTE], v[p::FLOOR], v[p::SENS], v[p::LEGATO]];
        self.ctl.reset();
        // the voice
        let (m, pk, pos) = (self.model(), idx(v[p::PICKUP], PICKUPS.len()), idx(v[p::PICKUP_POS], POSITIONS.len()));
        self.voices[0].configure(m, pk, pos, fs as f64);
        self.voices[0].reset();
        self.load_body(0, v[p::WIDTH], v[p::SIZE]);
        self.fading = false;
        self.fade = 0.0;
        self.top_db = (v[p::TOP] - 50.0) * 0.2;
        self.top_on = self.top_db != 0.0;
        self.voices[0].set_top(self.top_db, fs);
        self.body_g = Self::body_gain(v[p::BODY]);
        self.body_step = 0.0;
        for f in self.low_cut.iter_mut() {
            f.set(SvfMode::HighPass, v[p::LOW_CUT], std::f32::consts::FRAC_1_SQRT_2, 0.0, fs);
            f.reset();
        }
        self.low_cut_on = v[p::LOW_CUT] > 20.0;
        let c = v[p::COMP];
        self.comp.set(comp_settings(c / 100.0));
        self.comp.reset();
        self.comp_on = c > 0.0;
        self.comp_set = Some(c);
        self.state = 0.0;
        self.growl_last = (0.0, 0.0);
    }

    /// Every [`CTL`] samples: smoothed values, structure, body, top, low cut, comp, detectors.
    fn ctl_tick(&mut self) {
        let fs = self.fs;
        let s = &mut self.sm;
        let (growl, decay, body, attack, top, gp, size) = (s.growl.next(), s.decay.next(), s.body.next(), s.attack.next(), s.top.next(), s.growl_pitch.next(), s.size.next());
        let (gspeed, low_cut, comp, width) = (s.growl_speed.next(), s.low_cut.next(), s.comp.next(), s.width.next());
        self.growl_amt = growl;
        self.decay_amt = decay;
        self.attack_amt = attack;
        self.growl_pitch = gp;
        self.growl_speed = gspeed;
        // detectors
        let want = [self.v[p::LOW_NOTE], self.v[p::FLOOR], self.v[p::SENS], self.v[p::LEGATO]];
        if want != self.applied {
            self.applied = want;
            self.ctl.low_note = want[0];
            self.ctl.floor = want[1];
            self.ctl.sens = want[2];
            self.ctl.legato = want[3];
            self.ctl.apply_settings();
        }
        self.ctl.slap_amount = self.v[p::SLAP];
        // structure: model, pickup, position crossfade a second voice in (30 ms)
        let want = (self.model(), idx(self.v[p::PICKUP], PICKUPS.len()), idx(self.v[p::PICKUP_POS], POSITIONS.len()));
        let have = (self.voices[0].model, self.voices[0].pickup, self.voices[0].pos);
        if !self.fading && want != have {
            let (a, b) = self.voices.split_at_mut(1);
            b[0].copy_state_from(&a[0]);
            b[0].configure(want.0, want.1, want.2, fs as f64);
            self.load_body(1, width, size);
            let (a, b) = self.voices.split_at_mut(1);
            b[0].body.warm_from(&a[0].body);
            b[0].set_top(self.top_db, fs);
            self.fade = 0.0;
            self.fading = true;
        }
        // stage fades
        self.sh_fade.on = decay > 0.0;
        let gm = VOICINGS[self.voices[0].model].growl.is_some() || (self.fading && VOICINGS[self.voices[1].model].growl.is_some());
        self.growl_fade.on = growl > 0.0 && gm;
        // top
        let t = (top - 50.0) * 0.2;
        if t != self.top_db {
            self.top_db = t;
            for v in self.voices.iter_mut() {
                v.set_top(t, fs);
            }
        }
        self.top_on = self.top_db != 0.0;
        // body
        for k in 0..if self.fading { 2 } else { 1 } {
            let m = self.voices[k].model;
            let kind = VOICINGS[m].body;
            if kind == Body::None {
                continue;
            }
            let mic = self.mic_positions(kind, width);
            let sz = self.body_size(m, size);
            let kern = if kind == Body::Upright { &self.k_up.k[0] } else { &self.k_jumbo.k[0] };
            self.voices[k].body.control(mic, sz, kern);
        }
        let g = Self::body_gain(body);
        self.body_step = (g - self.body_g) / CTL as f64;
        // low cut
        if low_cut > 20.0 {
            if !self.low_cut_on {
                for f in self.low_cut.iter_mut() {
                    f.reset();
                }
                self.low_cut_on = true;
            }
            for f in self.low_cut.iter_mut() {
                f.set(SvfMode::HighPass, low_cut, std::f32::consts::FRAC_1_SQRT_2, 0.0, fs);
            }
        } else {
            self.low_cut_on = false;
        }
        // comp: off (not run, bit-transparent) once it has settled on 0
        if comp == 0.0 {
            if self.comp_on {
                self.comp.set(comp_settings(0.0));
                self.comp.reset();
                self.comp_on = false;
            }
            self.comp_set = Some(0.0);
        } else {
            self.comp_on = true;
            if self.comp_set != Some(comp) {
                self.comp.set(comp_settings(comp / 100.0));
                self.comp_set = Some(comp);
            }
        }
        self.tick += 1;
    }

    /// Every 16 samples: each voice's growl centre and gain (README §2.5).
    fn growl_tick(&mut self) {
        let fs = self.fs as f64;
        let f0 = self.ctl.f0_tick();
        let t = if self.ctl.since == u64::MAX { f64::INFINITY } else { self.ctl.since as f64 / fs };
        let s = self.ctl.s as f64;
        let v = ((self.ctl.note_db - self.ctl.phrase_db + 30.0) / 24.0).clamp(0.0, 1.0) as f64;
        let pitch = 2f64.powf((self.growl_pitch as f64 - 50.0) / 50.0);
        let speed = 4f64.powf((50.0 - self.growl_speed as f64) / 50.0);
        let hi = 6000f64.min(0.4 * fs);
        for k in 0..if self.fading { 2 } else { 1 } {
            let Some(g) = VOICINGS[self.voices[k].model].growl else { continue };
            let th = g.tau_h * speed;
            let h = if t.is_finite() { g.h_end + (g.h_start - g.h_end) * (-t / th).exp() } else { g.h_end };
            let fc = (h * f0 * pitch).clamp(200.0, hi);
            let b = if t.is_finite() { 1.0 - (-t / g.tau_b).exp() } else { 0.0 };
            let gain = g.g_m * (self.growl_amt as f64 / 50.0) * s * b * v;
            self.voices[k].growl.set(fc, g.q, gain, fs, GROWL_N as u32, true);
            if k == 0 {
                self.growl_last = (fc, gain);
            }
        }
    }

    /// Every [`LAW_N`] samples: the shaper's law and the attack shelves (README §2.4, §2.6).
    fn law_tick(&mut self) {
        let fs = self.fs as f64;
        let ev = self.ctl.law_tick();
        let a = self.ctl.att_share;
        let att = self.attack_amt as f64 / 50.0;
        let dscale = self.decay_amt as f64 / 50.0;
        let mut state = 0.0f32;
        for k in 0..if self.fading { 2 } else { 1 } {
            let m = self.voices[k].model;
            let vo = &VOICINGS[m];
            let r = model_rho(m);
            let rho = [r[0] * dscale, r[1] * dscale, r[2] * dscale, r[3] * dscale];
            let hold_n = (vo.hold * fs) as u32;
            let (e, d) = (self.ctl.e_db, self.ctl.delta_db);
            self.voices[k].sh.tick(ev, &e, &d, &rho, hold_n, self.ctl.floor, fs);
            let hi = (a * (vo.att_hi * att).clamp(-18.0, 18.0)).clamp(-18.0, 18.0);
            let lo = (a * (vo.att_lo * att).clamp(-18.0, 18.0)).clamp(-18.0, 18.0);
            self.voices[k].set_attack(hi, lo, LAW_N as u32);
            if k == 0 {
                let r = self.voices[0].sh.r;
                state = if self.ctl.note_db < self.ctl.floor {
                    0.0
                } else if r.iter().any(|v| *v < -0.5) && self.sh_fade.u > 0.0 {
                    3.0
                } else if r.iter().any(|v| *v > 0.5) && self.sh_fade.u > 0.0 {
                    2.0
                } else {
                    1.0
                };
            }
        }
        self.state = state;
    }

    fn render(&mut self, buffers: &mut [&mut [f32]]) {
        let n = buffers[0].len();
        let nch = buffers.len().min(self.channels).max(1);
        let fs = self.fs;
        let bypassed = self.v[p::BYPASS] > 0.5;
        // on the way to bypass the knobs hold and no crossfade starts (what moves lands on wake)
        let hold = bypassed;
        let mut at = 0;
        while at < n {
            if self.dormant {
                // ---- dormant bypass: nothing runs, the buffers are left as they are
                if bypassed {
                    self.virgin = self.virgin && buffers[..nch].iter().all(|c| c[at..].iter().all(|v| v.abs() < QUIET));
                    self.clock += (n - at) as u64;
                    return;
                }
                // switched on: what changed meanwhile lands at once, the bass starts from rest; the
                // bypass glides 1 → 0 (10 ms)
                self.restart();
                self.wake_hold = (self.wake_ms * 0.001 * fs) as u32;
                self.wake_len = self.wake_hold / 2;
                self.wake_at = 0;
                self.ctl.mute = (WAKE_MUTE_MS * 0.001 * fs) as u32;
            }
            if !self.heard && self.dirty {
                // nothing heard yet: a patch's knobs, model and pickup land at once
                self.restart();
            }
            let len = (n - at).min(CHUNK);
            for k in 0..len {
                let pk = (0..nch).map(|c| buffers[c][at + k].abs()).fold(0.0f32, f32::max);
                self.heard = self.heard || pk >= QUIET;
                if self.clock.is_multiple_of(CTL as u64) && !hold {
                    self.ctl_tick();
                }
                if self.clock.is_multiple_of(GROWL_N) {
                    self.growl_tick();
                }
                if self.clock.is_multiple_of(LAW_N) {
                    self.law_tick();
                }
                self.clock += 1;
                let mut x = if nch == 2 { 0.5 * (buffers[0][at + k] + buffers[1][at + k]) } else { buffers[0][at + k] };
                if self.wake_len > 0 {
                    // the wake, unheard: the input fades in (raised cosine) over the first half of the
                    // hold, so the filters restarted from rest do not ring on a held note's step
                    let r = self.wake_at as f32 / self.wake_len as f32;
                    x *= 0.5 - 0.5 * (std::f32::consts::PI * r).cos();
                    self.wake_at += 1;
                    if self.wake_at >= self.wake_len {
                        self.wake_len = 0;
                    }
                }
                let (twin, slap) = self.ctl.sample(x);
                let su = self.sh_fade.next();
                let gu = self.growl_fade.next();
                let xd = x as f64;
                self.dry[k] = if su > 0.0 { (xd + (twin - xd) * su) as f32 } else { x };
                self.body_g += self.body_step;
                let pz = if hold { self.piezo.value() } else { self.piezo.next() } as f64 / 100.0;
                let mut y = [0.0f64; 2];
                for vi in 0..if self.fading { 2 } else { 1 } {
                    let vo = &mut self.voices[vi];
                    let f = vo.string(xd, gu, self.top_on);
                    let mut f = vo.shape(f, su);
                    f += slap;
                    let r = vo.radiate(f, self.body_g, pz, nch);
                    let kk = db(VOICINGS[vo.model].k_db);
                    if vi == 0 {
                        y = [r[0] * kk, r[1] * kk];
                    } else {
                        self.fade = (self.fade + self.fade_step).min(1.0);
                        let u = self.fade;
                        y = [y[0] + (r[0] * kk - y[0]) * u, y[1] + (r[1] * kk - y[1]) * u];
                    }
                }
                if self.fading && self.fade >= 1.0 {
                    self.voices.swap(0, 1);
                    self.fading = false;
                }
                for c in 0..nch {
                    let mut v = y[c] as f32;
                    if self.low_cut_on {
                        v = self.low_cut[c].process(v);
                    }
                    self.wet[c][k] = v;
                }
            }
            if self.comp_on {
                let (a, b) = self.wet.split_at_mut(1);
                if nch == 2 {
                    self.comp.process_block(&mut [&mut a[0][..len], &mut b[0][..len]]);
                } else {
                    self.comp.process_block(&mut [&mut a[0][..len]]);
                }
            }
            for k in 0..len {
                let g = db(if hold { self.level.value() } else { self.level.next() } as f64) as f32;
                let mix = if hold { self.mix.value() } else { self.mix.next() } / 100.0;
                let target = if bypassed { 1.0 } else { 0.0 };
                let pk = (0..nch).map(|c| buffers[c][at + k].abs()).fold(0.0f32, f32::max);
                if self.virgin {
                    self.bypass = target;
                }
                self.virgin = self.virgin && pk < QUIET;
                if self.wake_hold > 0 {
                    self.wake_hold -= 1;
                } else if self.bypass != target {
                    self.bypass = if target > self.bypass { (self.bypass + self.bypass_step).min(1.0) } else { (self.bypass - self.bypass_step).max(0.0) };
                }
                let bp = self.bypass as f32;
                let d = self.dry[k];
                for c in 0..nch {
                    let w = self.wet[c][k] * g;
                    let mut o = if mix >= 1.0 {
                        w
                    } else if mix <= 0.0 {
                        d
                    } else {
                        d + (w - d) * mix
                    };
                    if bp > 0.0 {
                        let xin = buffers[c][at + k];
                        o = if bp >= 1.0 { xin } else { o + (xin - o) * bp };
                    }
                    buffers[c][at + k] = o;
                }
                // ---- the bypass at 1: dormant from the next sample on (block-size independent; the
                // chunk's first loop ran ahead on its remaining samples, unheard, the clock counts them)
                if target == 1.0 && self.bypass == 1.0 {
                    self.dormant = true;
                    self.virgin = self.virgin && buffers[..nch].iter().all(|c| c[at + k + 1..at + len].iter().all(|v| v.abs() < QUIET));
                    break;
                }
            }
            at += len;
        }
        let _ = fs;
    }
}

impl Effect for Upright {
    fn params(&self) -> &'static [ParamInfo] {
        &PARAMS
    }

    fn prepare(&mut self, sample_rate: f32, max_block: usize, channels: usize) {
        let _ = max_block;
        self.fs = sample_rate;
        self.channels = channels.clamp(1, MAX_CH);
        let fs = sample_rate as f64;
        let tick_rate = sample_rate / CTL as f32;
        for e in [&mut self.sm.growl, &mut self.sm.decay, &mut self.sm.body, &mut self.sm.attack, &mut self.sm.top, &mut self.sm.growl_pitch, &mut self.sm.size] {
            e.prepare(tick_rate);
        }
        for o in [&mut self.sm.growl_speed, &mut self.sm.low_cut, &mut self.sm.comp, &mut self.sm.width] {
            o.prepare(tick_rate);
        }
        for e in [&mut self.mix, &mut self.level, &mut self.piezo] {
            e.prepare(sample_rate);
        }
        self.bypass_step = 1.0 / (0.010 * fs);
        self.fade_step = 1.0 / (FADE_S * fs);
        self.sh_fade.step = 1.0 / (STAGE_FADE_S * fs);
        self.growl_fade.step = 1.0 / (STAGE_FADE_S * fs);
        self.ctl.prepare(sample_rate);
        self.k_up = Kernels::build(fs, &[std::array::from_fn(upright_kernel_48k)]);
        self.k_jumbo = Kernels::build(fs, &[std::array::from_fn(|i| gfx_acoustic::body::kernel_48k(1, i))]);
        let taps = self.k_up.taps.max(self.k_jumbo.taps);
        for v in self.voices.iter_mut() {
            v.prepare(sample_rate, taps, self.channels);
        }
        self.comp.set_colour(false);
        self.comp.prepare(sample_rate, CHUNK, self.channels);
        for c in 0..MAX_CH {
            self.wet[c] = vec![0.0; CHUNK];
        }
        self.dry = vec![0.0; CHUNK];
        self.settle_all();
    }

    fn reset(&mut self) {
        self.sm.growl.reset();
        self.sm.decay.reset();
        self.sm.body.reset();
        self.sm.attack.reset();
        self.sm.top.reset();
        self.sm.growl_pitch.reset();
        self.sm.size.reset();
        self.mix.reset();
        self.level.reset();
        self.piezo.reset();
        for v in self.voices.iter_mut() {
            v.reset();
        }
        self.settle_all();
    }

    fn set_param(&mut self, id: &str, value: f32) {
        let Some(i) = PARAMS.iter().position(|p| p.id == id) else {
            return;
        };
        let pi = &PARAMS[i];
        let v = value.clamp(pi.min, pi.max);
        self.v[i] = v;
        self.dirty = true;
        let now = self.clock;
        let tick = self.tick;
        match i {
            p::GROWL => self.sm.growl.set_target(v, tick),
            p::DECAY => self.sm.decay.set_target(v, tick),
            p::BODY => self.sm.body.set_target(v, tick),
            p::ATTACK => self.sm.attack.set_target(v, tick),
            p::TOP => self.sm.top.set_target(v, tick),
            p::GROWL_PITCH => self.sm.growl_pitch.set_target(v, tick),
            p::SIZE => self.sm.size.set_target(v, tick),
            p::GROWL_SPEED => self.sm.growl_speed.set_target(v),
            p::LOW_CUT => self.sm.low_cut.set_target(v),
            p::COMP => self.sm.comp.set_target(v),
            p::WIDTH => self.sm.width.set_target(v),
            p::MIX => self.mix.set_target(v, now),
            p::LEVEL => self.level.set_target(v, now),
            p::PIEZO => self.piezo.set_target(v, now),
            _ => {}
        }
    }

    fn meter(&self, id: &str) -> Option<f32> {
        match id {
            "gr" => Some(self.gain_reduction_db()),
            "state" => Some(self.state),
            _ => None,
        }
    }

    fn process(&mut self, buffers: &mut [&mut [f32]]) {
        if buffers.is_empty() || buffers[0].is_empty() {
            return;
        }
        self.render(buffers);
    }
}
