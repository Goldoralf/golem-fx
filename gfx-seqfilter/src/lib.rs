// SPDX-License-Identifier: GPL-3.0-or-later
//! gfx-seqfilter — golem's sequenced synth filter (design: README.md, its review applied).
//!
//! A resonant filter whose cut-off moves in time with the song (block `seq-filter`):
//!
//! - **Clock**: gfx-dsp `stepclock` (gfx-killswitch's and gfx-arp's): the host's position (`trigger` Beat
//!   with the transport playing), or a free accumulator at the host tempo or `rate`, restarted on engage,
//!   on a `restart` edge, or by the pick (`onset::Pick`, gfx-killswitch's `sens` mapping); swing pairs; six
//!   orders over 1 – 16 steps.
//! - **Sources**: Sequence (16 step values in semitones, firing / accent / slide masks, a glide floor of
//!   1 ms), LFO (one cycle = `steps` × the step length), Random (seeded sample & hold, glided as the
//!   sequence), Off. A per-step contour envelope with accents, and gfx-autowah's follower
//!   (`envelope::RelativeWindow`) on the cut-off or on the depth.
//! - **Voices**: Ladder and SVF (gfx-dsp `nlfilter`: secant ZDF, one corrector pass, self-oscillation from
//!   90 % with its tuning column) and Clean (gfx-dsp `vcf`, bit-identical, never self-oscillates); Low-pass,
//!   Band-pass, High-pass, Notch, Peak; 2 or 4 poles. All three run at the internal rate (
//!   gfx-dsp `OversamplerN`; 4× at 44.1 / 48 kHz, the design's aliasing fallback, 2× at 88.2 / 96, 1× above:
//!   an internal rate ≥ 176.4 kHz), behind the same ADAA1 drive (0 – +24 dB).
//! - **Self-oscillation**: Gated (a closed input gate caps k ≤ 3.5 / R ≥ 0.06 over 60 ms) or Free, a
//!   −120 dBFS seed so the filter can start from silence.
//! - **Zero reported latency**: the dry share and the `bass_keep` lows go through the oversampler's
//!   `identity`, so `mix` never combs.

#![allow(clippy::needless_range_loop, clippy::too_many_arguments)]

use gfx_dsp::adaa::{Adaa1, Shaper};
use gfx_dsp::crossover::{Order as LrOrder, Split};
use gfx_dsp::effect::ParamKind;
use gfx_dsp::envelope::{PeakFollower, RelativeWindow};
use gfx_dsp::exp_smooth::ExpSmoother;
use gfx_dsp::lfo::{self, Rng};
use gfx_dsp::nlfilter::{self, Ladder, NlSvf, NlType, LADDER_TUNING, SVF_TUNING};
use gfx_dsp::noise::White;
use gfx_dsp::onset::{Pick, PickSettings};
use gfx_dsp::oversample::{OversamplerN, MAX_FACTOR};
use gfx_dsp::smooth::{LinearRamp, OnePole};
use gfx_dsp::stepclock::{locate, Order, StepClock, StepOrder};
use gfx_dsp::svf::{tan_fast, Svf, SvfMode};
use gfx_dsp::transport::{Sync, TransportInfo};
use gfx_dsp::util::one_pole_coef;
use gfx_dsp::vcf::{q_of, Vcf, VcfType};
use gfx_dsp::{Effect, ParamInfo};

#[cfg(feature = "plugin")]
pub mod plugin;

const MAX_CH: usize = 2;

const fn int(id: &'static str, name: &'static str, min: f32, max: f32, default: f32) -> ParamInfo {
    ParamInfo { id, name, min, max, default, kind: ParamKind::Int, exp: false }
}

/// The default pattern (README §3.2): s1 … s16 in semitones.
pub const DEFAULT_STEPS: [f32; 16] = [24.0, 0.0, 12.0, 0.0, 19.0, 0.0, 12.0, 7.0, 24.0, 0.0, 12.0, 19.0, 0.0, 12.0, 7.0, 0.0];

const fn step(id: &'static str, name: &'static str, i: usize) -> ParamInfo {
    ParamInfo::float(id, name, -48.0, 48.0, DEFAULT_STEPS[i])
}

pub static PARAMS: [ParamInfo; 53] = [
    ParamInfo::float("cutoff", "Cutoff", 20.0, 18000.0, 400.0).with_exp(),
    ParamInfo::float("reso", "Resonance", 0.0, 100.0, 50.0).with_exp(),
    ParamInfo::float("depth", "Depth", 0.0, 100.0, 100.0).with_exp(),
    ParamInfo::float("mix", "Mix", 0.0, 100.0, 100.0).with_exp(),
    ParamInfo::enumeration("source", "Source", 4, 0),
    ParamInfo::enumeration("type", "Type", 5, 0),
    ParamInfo::enumeration("voice", "Voice", 3, 0),
    ParamInfo::enumeration("poles", "Poles", 2, 1),
    ParamInfo::float("drive", "Drive", 0.0, 100.0, 0.0).with_exp(),
    ParamInfo::enumeration("sing", "Self-Osc", 2, 0),
    ParamInfo::float("level", "Level", -20.0, 12.0, 0.0),
    ParamInfo::float("bass_keep", "Bass Keep", 0.0, 300.0, 0.0),
    ParamInfo::enumeration("sync", "Sync", 17, 13),
    ParamInfo::float("rate", "Rate", 0.1, 30.0, 8.0).with_exp(),
    int("steps", "Steps", 1.0, 16.0, 16.0),
    ParamInfo::float("swing", "Swing", 0.0, 75.0, 0.0),
    ParamInfo::enumeration("order", "Order", 6, 0),
    ParamInfo::enumeration("trigger", "Trigger", 3, 2),
    ParamInfo::float("sens", "Pick Sensitivity", 0.0, 100.0, 50.0),
    ParamInfo::boolean("restart", "Restart", false),
    step("s1", "Step 1", 0),
    step("s2", "Step 2", 1),
    step("s3", "Step 3", 2),
    step("s4", "Step 4", 3),
    step("s5", "Step 5", 4),
    step("s6", "Step 6", 5),
    step("s7", "Step 7", 6),
    step("s8", "Step 8", 7),
    step("s9", "Step 9", 8),
    step("s10", "Step 10", 9),
    step("s11", "Step 11", 10),
    step("s12", "Step 12", 11),
    step("s13", "Step 13", 12),
    step("s14", "Step 14", 13),
    step("s15", "Step 15", 14),
    step("s16", "Step 16", 15),
    int("pattern", "Fire", 1.0, 65535.0, 65535.0),
    int("accent", "Accents", 0.0, 65535.0, 0.0),
    int("slide", "Slides", 0.0, 65535.0, 0.0),
    ParamInfo::enumeration("quantize", "Quantize", 2, 0),
    ParamInfo::float("slew", "Slew", 0.0, 100.0, 0.0).with_exp(),
    ParamInfo::enumeration("lfo_shape", "LFO Shape", 5, 1),
    ParamInfo::float("contour", "Contour", 0.0, 100.0, 0.0).with_exp(),
    ParamInfo::float("decay", "Decay", 5.0, 2000.0, 200.0),
    ParamInfo::float("accent_depth", "Accent", 0.0, 100.0, 50.0),
    ParamInfo::float("env_amt", "Env Amount", -100.0, 100.0, 0.0).with_exp(),
    ParamInfo::enumeration("env_dest", "Env Target", 2, 0),
    ParamInfo::float("env_sens", "Env Sensitivity", 0.0, 100.0, 50.0),
    ParamInfo::float("env_att", "Env Attack", 1.0, 100.0, 5.0),
    ParamInfo::float("env_rel", "Env Release", 20.0, 2000.0, 200.0),
    ParamInfo::float("stereo_phase", "Stereo Phase", 0.0, 180.0, 0.0),
    ParamInfo::boolean("bypass", "Bypass", false),
    ParamInfo::boolean("hold", "Hold", false),
];

pub mod p {
    pub const CUTOFF: usize = 0;
    pub const RESO: usize = 1;
    pub const DEPTH: usize = 2;
    pub const MIX: usize = 3;
    pub const SOURCE: usize = 4;
    pub const TYPE: usize = 5;
    pub const VOICE: usize = 6;
    pub const POLES: usize = 7;
    pub const DRIVE: usize = 8;
    pub const SING: usize = 9;
    pub const LEVEL: usize = 10;
    pub const BASS_KEEP: usize = 11;
    pub const SYNC: usize = 12;
    pub const RATE: usize = 13;
    pub const STEPS: usize = 14;
    pub const SWING: usize = 15;
    pub const ORDER: usize = 16;
    pub const TRIGGER: usize = 17;
    pub const SENS: usize = 18;
    pub const RESTART: usize = 19;
    pub const S1: usize = 20;
    pub const PATTERN: usize = 36;
    pub const ACCENT: usize = 37;
    pub const SLIDE: usize = 38;
    pub const QUANTIZE: usize = 39;
    pub const SLEW: usize = 40;
    pub const LFO_SHAPE: usize = 41;
    pub const CONTOUR: usize = 42;
    pub const DECAY: usize = 43;
    pub const ACCENT_DEPTH: usize = 44;
    pub const ENV_AMT: usize = 45;
    pub const ENV_DEST: usize = 46;
    pub const ENV_SENS: usize = 47;
    pub const ENV_ATT: usize = 48;
    pub const ENV_REL: usize = 49;
    pub const STEREO_PHASE: usize = 50;
    pub const BYPASS: usize = 51;
    pub const HOLD: usize = 52;
    pub const N: usize = 53;
}

/// `source` options.
pub mod src {
    pub const SEQUENCE: usize = 0;
    pub const LFO: usize = 1;
    pub const RANDOM: usize = 2;
    pub const OFF: usize = 3;
}

/// `trigger` options (gfx-killswitch's, in its order).
pub mod trig {
    pub const ENGAGE: usize = 0;
    pub const PICK: usize = 1;
    pub const BEAT: usize = 2;
}

/// `voice` options.
pub mod voice {
    pub const LADDER: usize = 0;
    pub const SVF: usize = 1;
    pub const CLEAN: usize = 2;
}

/// The step glide's floor (ms): a step never jumps faster, so it does not click at full resonance.
pub const GLIDE_FLOOR_MS: f64 = 1.0;
/// The contour's rise (ms).
pub const CONTOUR_RISE_MS: f64 = 1.0;
/// A changed value of the sounding step moves its target over this long (ms).
pub const LIVE_EDIT_MS: f64 = 10.0;
/// `type` / `poles` crossfade (ms), and `voice`'s.
pub const TYPE_XF_MS: f32 = 10.0;
pub const VOICE_XF_MS: f32 = 20.0;
/// A source change, or a hold released on an LFO, crossfades the modulation over this long (ms).
pub const SOURCE_XF_MS: f64 = 10.0;
/// Gated: the input gate opens above this level (dBFS) and closes after `GATE_HOLD_MS` under `GATE_CLOSE_DB`.
pub const GATE_OPEN_DB: f32 = -55.0;
pub const GATE_CLOSE_DB: f32 = -60.0;
pub const GATE_HOLD_MS: f32 = 150.0;
/// While closed: reso caps (0 – 1) that give k ≤ 3.5 (Ladder) and R ≥ 0.06 (SVF), reached over 60 ms.
pub const GATE_CAP_LADDER: f64 = 3.5 / 4.0 * 0.9;
pub const GATE_CAP_SVF: f64 = 0.94 * 0.9;
pub const GATE_RAMP_MS: f64 = 60.0;
/// Notch's resonance cap (0 – 1): just under the self-oscillation threshold, so it never sings.
pub const NOTCH_CAP: f64 = 0.89;
/// The seed noise at the core's input (Ladder, SVF), so a silent filter can start to oscillate (−120 dBFS).
pub const SEED: f64 = 1e-6;
/// `reso`'s extra slew limit: 1 % per ms.
pub const RESO_SLEW_PER_MS: f64 = 0.01;
/// The cut-off is computed once per control block of this many internal samples, interpolated in Hz.
pub const CONTROL_BLOCK: usize = 8;

/// Clean's Q for a 0 – 100 % resonance (gfx-autowah's `peak` law through `vcf::q_of`).
#[inline]
pub fn clean_q(reso01: f64) -> f32 {
    q_of(reso01 as f32)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub v: [f32; p::N],
}

impl Default for Settings {
    fn default() -> Self {
        Self { v: core::array::from_fn(|i| PARAMS[i].default) }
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

/// What a step reads, latched at the left channel's step boundaries (`swing` at even plain boundaries).
#[derive(Clone, Copy, Debug)]
struct Latched {
    steps: [f64; 16],
    n: usize,
    pattern: u32,
    accent: u32,
    slide: u32,
    source: usize,
    order: Order,
    sync: usize,
    swing: f64,
}

impl Latched {
    fn from(v: &[f32; p::N]) -> Self {
        Self {
            steps: core::array::from_fn(|i| v[p::S1 + i] as f64),
            n: (v[p::STEPS].round() as usize).clamp(1, 16),
            pattern: v[p::PATTERN].round().clamp(0.0, 65535.0) as u32,
            accent: v[p::ACCENT].round().clamp(0.0, 65535.0) as u32,
            slide: v[p::SLIDE].round().clamp(0.0, 65535.0) as u32,
            source: idx(v[p::SOURCE], 4),
            order: Order::from_index(idx(v[p::ORDER], 6)),
            sync: idx(v[p::SYNC], 17),
            swing: v[p::SWING].clamp(0.0, 75.0) as f64 * 0.01,
        }
    }
}

/// One channel's modulation: its step index, glide, contour and sample & hold (the right channel reads
/// the clock `stereo_phase` later, with its own order and generator, same seeds).
#[derive(Clone, Debug)]
struct Lane {
    order: StepOrder,
    rng: Rng,
    last_abs: i64,
    /// the sounding step (0 – 15)
    cur: usize,
    /// glide: from `from` (st) to depth_eff · `raw` (st) over `len` samples, `t` samples in
    from: f64,
    raw: f64,
    t: f64,
    len: f64,
    slide_pending: bool,
    /// contour: rises from `c_from` to `c_peak` over the rise, then falls to 1 % at `c_decay` samples
    c_from: f64,
    c_peak: f64,
    c_t: f64,
    c_decay: f64,
    c: f64,
    /// the modulation (st) at the last control block
    m: f64,
    /// the frozen modulation (hold) and the source crossfade
    frozen: bool,
    frozen_m: f64,
    xf_from: f64,
    xf_t: f64,
    /// LFO Square's slew floor
    sq: f64,
}

impl Lane {
    fn new() -> Self {
        Self {
            order: StepOrder::new(),
            rng: Rng::new(SH_SEED),
            last_abs: i64::MIN,
            cur: 0,
            from: 0.0,
            raw: 0.0,
            t: 0.0,
            len: 1.0,
            slide_pending: false,
            c_from: 0.0,
            c_peak: 0.0,
            c_t: 1e12,
            c_decay: 1.0,
            c: 0.0,
            m: 0.0,
            frozen: false,
            frozen_m: 0.0,
            xf_from: 0.0,
            xf_t: 1e12,
            sq: 0.0,
        }
    }

    fn reset(&mut self) {
        *self = Self::new();
        self.order.reset(ORDER_SEED);
    }
}

const SH_SEED: u64 = 0x5e9f_11e7;
const ORDER_SEED: u64 = 0x9e37_79b9_7f4a_7c15;
const NOISE_SEED: u64 = 0x0005_eed0;

/// A filter configuration: type and slope.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Cfg {
    ty: NlType,
    four: bool,
}

/// One Clean filter: `vcf` for Low-pass / Band-pass / High-pass, an `svf` (Notch, Bell) beside it.
#[derive(Clone, Debug, Default)]
struct CleanSlot {
    vcf: Vcf,
    svf: Svf,
}

impl CleanSlot {
    fn reset(&mut self) {
        self.vcf.reset();
        self.svf.reset();
    }

    #[inline]
    fn set(&mut self, cfg: Cfg, fc: f32, reso01: f64, fi: f32) {
        let q = clean_q(reso01);
        match cfg.ty {
            NlType::Notch => self.svf.set(SvfMode::Notch, fc, q, 0.0, fi),
            NlType::Peak => self.svf.set(SvfMode::Bell, fc, q, 12.0 * reso01 as f32, fi),
            ty => self.vcf.set(fc, q, VcfType::from_index(ty as usize), cfg.four, fi),
        }
    }

    #[inline]
    fn process(&mut self, cfg: Cfg, x: f32) -> f32 {
        match cfg.ty {
            NlType::Notch | NlType::Peak => self.svf.process(x),
            _ => self.vcf.process(x, 0.0),
        }
    }
}

#[derive(Clone, Debug)]
struct Chan {
    os: OversamplerN,
    dry_os: OversamplerN,
    /// samples in a row with nothing on the dry path (its oversampler is then cleared and skipped)
    dry_quiet: u32,
    adaa: Adaa1,
    ladder: Ladder,
    svf: NlSvf,
    clean: [CleanSlot; 2],
    noise: White,
    split: Split,
}

impl Chan {
    fn new() -> Self {
        let mut adaa = Adaa1::new();
        adaa.reset(Shaper::Tanh);
        Self {
            os: OversamplerN::new(2),
            dry_os: OversamplerN::new(2),
            dry_quiet: 0,
            adaa,
            ladder: Ladder::new(),
            svf: NlSvf::new(),
            clean: Default::default(),
            noise: White::new(NOISE_SEED),
            split: Split::new(LrOrder::Lr4),
        }
    }

    fn reset_cores(&mut self) {
        self.ladder.reset();
        self.svf.reset();
        for c in self.clean.iter_mut() {
            c.reset();
        }
        self.adaa.reset(Shaper::Tanh);
    }
}

/// The per-voice resonance, tuned cut-offs (Hz) and loop gains for one control block, one channel.
#[derive(Clone, Copy, Debug, Default)]
struct Fc {
    /// the cut-off before the tuning (Hz): Clean, and the `fc` meter
    plain: f64,
    ladder: f64,
    svf: f64,
}

pub struct SeqFilter {
    s: Settings,
    sr: f32,
    nch: usize,
    /// the oversampling factor: 4 below 80 kHz, 2 below 160 kHz, else 1 (an internal rate ≥ 176.4 kHz)
    factor: usize,
    fi: f64,
    transport: TransportInfo,
    cutoff: ExpSmoother,
    reso: ExpSmoother,
    depth: ExpSmoother,
    mix: ExpSmoother,
    drive: ExpSmoother,
    rate: ExpSmoother,
    slew: ExpSmoother,
    contour: ExpSmoother,
    env_amt: ExpSmoother,
    /// `reso` after its slew limit (0 – 1)
    reso_s: f64,
    level: OnePole,
    bypass_g: LinearRamp,
    now: u64,
    clock: StepClock,
    lanes: [Lane; MAX_CH],
    latched: Latched,
    beat_was: bool,
    was_bypassed: bool,
    was_restart: bool,
    pick: Pick,
    picks: u64,
    restarts: u64,
    follower: RelativeWindow,
    env_pos: f32,
    gate_env: PeakFollower,
    gate_open: bool,
    gate_quiet: u32,
    /// 0 open … 1 closed (the caps' weight, ramped over 60 ms)
    cap_w: f64,
    ch: [Chan; MAX_CH],
    cfg: Cfg,
    cfg_prev: Cfg,
    xf: LinearRamp,
    cfg_pending: Option<Cfg>,
    clean_act: usize,
    voice: usize,
    voice_prev: usize,
    xv: LinearRamp,
    voice_pending: Option<usize>,
    src_cur: usize,
    ctl: usize,
    fc_from: [Fc; MAX_CH],
    fc_to: [Fc; MAX_CH],
    step_meter: f32,
    fc_meter: f32,
}

impl SeqFilter {
    pub fn new() -> Self {
        let s = Settings::default();
        let v = s.v;
        let cfg = Cfg { ty: NlType::from_index(idx(v[p::TYPE], 5)), four: v[p::POLES] >= 0.5 };
        let voice = idx(v[p::VOICE], 3);
        Self {
            s,
            sr: 48000.0,
            nch: 1,
            factor: 2,
            fi: 96000.0,
            transport: TransportInfo::default(),
            cutoff: ExpSmoother::new(20.0, 18000.0, v[p::CUTOFF]),
            reso: ExpSmoother::new(0.0, 100.0, v[p::RESO]),
            depth: ExpSmoother::new(0.0, 100.0, v[p::DEPTH]),
            mix: ExpSmoother::new(0.0, 100.0, v[p::MIX]),
            drive: ExpSmoother::new(0.0, 100.0, v[p::DRIVE]),
            rate: ExpSmoother::new(0.1, 30.0, v[p::RATE]),
            slew: ExpSmoother::new(0.0, 100.0, v[p::SLEW]),
            contour: ExpSmoother::new(0.0, 100.0, v[p::CONTOUR]),
            env_amt: ExpSmoother::new(-100.0, 100.0, v[p::ENV_AMT]),
            reso_s: v[p::RESO] as f64 * 0.01,
            level: OnePole::new(20.0, v[p::LEVEL], 1e-5),
            bypass_g: LinearRamp::new(5.0, 1.0),
            now: 0,
            clock: StepClock::new(),
            lanes: [Lane::new(), Lane::new()],
            latched: Latched::from(&v),
            beat_was: false,
            was_bypassed: false,
            was_restart: false,
            pick: Pick::default(),
            picks: 0,
            restarts: 0,
            follower: RelativeWindow::new(),
            env_pos: 0.0,
            gate_env: PeakFollower::new(0.0, 20.0),
            gate_open: false,
            gate_quiet: 0,
            cap_w: 1.0,
            ch: [Chan::new(), Chan::new()],
            cfg,
            cfg_prev: cfg,
            xf: LinearRamp::new(TYPE_XF_MS, 1.0),
            cfg_pending: None,
            clean_act: 0,
            voice,
            voice_prev: voice,
            xv: LinearRamp::new(VOICE_XF_MS, 1.0),
            voice_pending: None,
            src_cur: idx(v[p::SOURCE], 4),
            ctl: 0,
            fc_from: [Fc::default(); MAX_CH],
            fc_to: [Fc::default(); MAX_CH],
            step_meter: 0.0,
            fc_meter: 0.0,
        }
    }

    pub fn settings(&self) -> Settings {
        self.s
    }

    /// The meters: the left channel's sounding step (1 – 16, 0 bypassed) and its cut-off now (Hz).
    pub fn meters(&self) -> (f32, f32) {
        (self.step_meter, self.fc_meter)
    }

    /// Diagnostics: (restarts, picks detected).
    pub fn counters(&self) -> (u64, u64) {
        (self.restarts, self.picks)
    }

    /// The internal rate (Hz).
    pub fn internal_rate(&self) -> f64 {
        self.fi
    }

    fn smoothers(&mut self) -> [(usize, &mut ExpSmoother); 9] {
        [
            (p::CUTOFF, &mut self.cutoff),
            (p::RESO, &mut self.reso),
            (p::DEPTH, &mut self.depth),
            (p::MIX, &mut self.mix),
            (p::DRIVE, &mut self.drive),
            (p::RATE, &mut self.rate),
            (p::SLEW, &mut self.slew),
            (p::CONTOUR, &mut self.contour),
            (p::ENV_AMT, &mut self.env_amt),
        ]
    }

    pub fn set(&mut self, s: Settings) {
        let old = self.s.v;
        let now = self.now;
        for (i, e) in self.smoothers() {
            if s.v[i] != old[i] {
                e.set_target(s.v[i].clamp(PARAMS[i].min, PARAMS[i].max), now);
            }
        }
        self.level.set_target(s.v[p::LEVEL].clamp(-20.0, 12.0));
        if s.v[p::SENS] != old[p::SENS] {
            self.s = s;
            self.pick_settings();
        }
        let cfg = Cfg { ty: NlType::from_index(idx(s.v[p::TYPE], 5)), four: s.v[p::POLES] >= 0.5 };
        let want = self.cfg_pending.unwrap_or(self.cfg);
        if cfg != want {
            self.cfg_pending = Some(cfg);
        }
        let voice = idx(s.v[p::VOICE], 3);
        if voice != self.voice_pending.unwrap_or(self.voice) {
            self.voice_pending = Some(voice);
        }
        self.s = s;
    }

    fn pick_settings(&mut self) {
        let sens = self.s.v[p::SENS].clamp(0.0, 100.0) * 0.01;
        self.pick.set(PickSettings { rise_db: 12.0 - 10.0 * sens, slope_ms: 3.0, hold_ms: 13.4, refractory_ms: 40.0 });
    }

    /// Restarts the pattern at step 1 (the free clock and both orders' origin), latching the settings.
    pub fn restart(&mut self) {
        self.clock.restart();
        for l in self.lanes.iter_mut() {
            l.order.restart(0);
            l.last_abs = i64::MIN;
        }
        self.latched = Latched::from(&self.s.v);
        self.restarts += 1;
    }

    /// One step's length (samples) at the latched `sync`, or `rate`.
    fn step_samples(&self, rate: f32) -> f64 {
        match Sync::from_index(self.latched.sync).beats() {
            Some(b) => self.transport.note_samples(b, self.sr),
            None => self.sr as f64 / rate.max(0.1) as f64,
        }
    }

    /// A lane's step boundary: the step `abs` starts, `len` samples long.
    fn lane_boundary(&mut self, li: usize, abs: i64, len: f64, slew: f32, contour: f32, hold: bool) {
        let sr = self.sr as f64;
        let l = &self.latched;
        let (n, order, source) = (l.n, l.order, l.source);
        let lane = &mut self.lanes[li];
        let k = lane.order.advance(abs, n, order);
        if lane.frozen && hold {
            return;
        }
        if lane.frozen {
            // hold released: rejoin the clock here, crossfading from the frozen value
            lane.frozen = false;
            lane.xf_from = lane.m;
            lane.xf_t = 0.0;
        }
        lane.cur = k;
        let fire = l.pattern >> k & 1 == 1;
        if !fire {
            return;
        }
        let accent = l.accent >> k & 1 == 1;
        let mut retrigger = true;
        if matches!(source, src::SEQUENCE | src::RANDOM) {
            let slide_in = lane.slide_pending;
            let raw = if source == src::SEQUENCE { l.steps[k] } else { 24.0 * lane.rng.bipolar() as f64 };
            lane.from = lane.m;
            lane.raw = raw;
            lane.t = 0.0;
            lane.len = if slide_in { len.max(1.0) } else { (GLIDE_FLOOR_MS * 0.001 * sr).max(slew as f64 * 0.01 * len) };
            lane.slide_pending = l.slide >> k & 1 == 1;
            retrigger = !slide_in;
        }
        if retrigger {
            let ad = self.s.v[p::ACCENT_DEPTH].clamp(0.0, 100.0) as f64;
            let peak = 48.0 * contour as f64 * 0.01 + if accent { 24.0 * ad * 0.01 } else { 0.0 };
            let decay_ms = self.s.v[p::DECAY].clamp(5.0, 2000.0) as f64 * if accent { 0.5 } else { 1.0 };
            lane.c_from = lane.c;
            lane.c_peak = peak;
            lane.c_t = 0.0;
            lane.c_decay = decay_ms * 0.001 * sr;
        }
    }

    /// The modulation (st) of a lane now: source, contour (advancing nothing).
    fn lane_mod(&mut self, li: usize, depth_eff: f64, p_steps: f64, quantize: bool, shape: usize, sr: f64) -> (f64, f64) {
        let source = self.src_cur;
        let n = self.latched.n as f64;
        let lane = &mut self.lanes[li];
        let q = |v: f64| if quantize { v.round() } else { v };
        let mut m = if lane.frozen && source == src::LFO {
            lane.frozen_m
        } else {
            match source {
                src::SEQUENCE | src::RANDOM => {
                    let target = q(depth_eff * lane.raw);
                    if lane.t >= lane.len {
                        target
                    } else {
                        lane.from + (target - lane.from) * (lane.t / lane.len)
                    }
                }
                src::LFO => {
                    let ph = (p_steps / n).rem_euclid(1.0);
                    let sh = [lfo::Shape::Sine, lfo::Shape::Triangle, lfo::Shape::RampUp, lfo::Shape::RampDown, lfo::Shape::Square][shape.min(4)];
                    let v = 24.0 * depth_eff * lfo::shape_value(sh, ph);
                    if sh == lfo::Shape::Square {
                        // the 1 ms floor: never faster than the full swing in 1 ms
                        let lim = (48.0 * depth_eff).max(1e-9) / (GLIDE_FLOOR_MS * 0.001 * sr) * (CONTROL_BLOCK as f64 / self.factor as f64);
                        lane.sq += (v - lane.sq).clamp(-lim, lim);
                        lane.sq
                    } else {
                        lane.sq = v;
                        v
                    }
                }
                _ => 0.0,
            }
        };
        let xf_len = SOURCE_XF_MS * 0.001 * sr;
        if lane.xf_t < xf_len {
            m = lane.xf_from + (m - lane.xf_from) * (lane.xf_t / xf_len);
        }
        lane.m = m;
        // contour
        let rise = CONTOUR_RISE_MS * 0.001 * sr;
        lane.c = if lane.c_t < rise {
            lane.c_from + (lane.c_peak - lane.c_from) * (lane.c_t / rise)
        } else {
            lane.c_peak * (-(100f64.ln()) * (lane.c_t - rise) / lane.c_decay).exp()
        };
        (m, lane.c)
    }

    /// The cut-offs of one lane for the next control block.
    fn lane_fc(&self, m: f64, c: f64, e_c: f64, cutoff: f64, reso_l: f64, reso_s: f64) -> Fc {
        let top = 18000.0f64.min(0.45 * self.fi);
        let plain = (cutoff * ((m + c + e_c) / 12.0).exp2()).clamp(20.0, top);
        let lim = 0.45 * self.fi;
        Fc {
            plain,
            ladder: (plain * nlfilter::tuning_ratio(&LADDER_TUNING, reso_l)).min(lim),
            svf: (plain * nlfilter::tuning_ratio(&SVF_TUNING, reso_s)).min(lim),
        }
    }

    pub fn process_block(&mut self, buffers: &mut [&mut [f32]]) {
        let nch = buffers.len().min(MAX_CH);
        let n = buffers.first().map_or(0, |b| b.len());
        let v = self.s.v;
        let sr = self.sr as f64;
        let bypassed = v[p::BYPASS] >= 0.5;
        if bypassed != self.was_bypassed {
            if !bypassed {
                // engaging restarts the clock and clears the cores (no stale self-oscillation)
                self.restart();
                for c in self.ch.iter_mut() {
                    c.reset_cores();
                }
            }
            self.bypass_g.set_target(if bypassed { 0.0 } else { 1.0 });
            self.was_bypassed = bypassed;
        }
        if bypassed && self.bypass_g.is_settled() {
            self.step_meter = 0.0;
            return;
        }
        let restart = v[p::RESTART] >= 0.5;
        if restart && !self.was_restart {
            self.restart();
        }
        self.was_restart = restart;
        let trigger = idx(v[p::TRIGGER], 3);
        let hold = v[p::HOLD] >= 0.5;
        let quantize = v[p::QUANTIZE] >= 0.5;
        let shape = idx(v[p::LFO_SHAPE], 5);
        let gated = idx(v[p::SING], 2) == 0;
        let env_cutoff = idx(v[p::ENV_DEST], 2) == 0;
        let env_sens = v[p::ENV_SENS].clamp(0.0, 100.0) * 0.01;
        let k_att = one_pole_coef(v[p::ENV_ATT].clamp(1.0, 100.0) as f64 * 0.001 * sr) as f32;
        let k_rel = one_pole_coef(v[p::ENV_REL].clamp(20.0, 2000.0) as f64 * 0.001 * sr) as f32;
        let floor_db = -30.0 - 30.0 * v[p::SENS].clamp(0.0, 100.0) * 0.01;
        let phase_steps = v[p::STEREO_PHASE].clamp(0.0, 180.0) as f64 / 360.0;
        let bk = v[p::BASS_KEEP].clamp(0.0, 300.0);
        let use_split = bk >= 20.0;
        if use_split {
            for c in self.ch.iter_mut() {
                c.split.set_freq(bk);
            }
        }
        let spb = self.transport.samples_per_beat(self.sr);
        let host_pos = if self.transport.playing { self.transport.pos_beats } else { None };
        let gate_open_lin = 10f32.powf(GATE_OPEN_DB / 20.0);
        let gate_close_lin = 10f32.powf(GATE_CLOSE_DB / 20.0);
        let gate_hold = (GATE_HOLD_MS * 0.001 * self.sr) as u32;
        let cap_step = 1.0 / (GATE_RAMP_MS * 0.001 * sr);
        let reso_lim = RESO_SLEW_PER_MS * 1000.0 / sr;
        let k_blk = CONTROL_BLOCK / self.factor;
        let fi = self.fi;
        let fi32 = fi as f32;
        // the sounding step's value edited: its target moves over 10 ms at once (Sequence)
        if self.src_cur == src::SEQUENCE {
            for li in 0..nch {
                let k = self.lanes[li].cur;
                let nv = v[p::S1 + k] as f64;
                if nv != self.latched.steps[k] {
                    self.latched.steps[k] = nv;
                    for lane in self.lanes.iter_mut() {
                        if lane.cur == k && !lane.frozen {
                            lane.from = lane.m;
                            lane.raw = nv;
                            lane.t = 0.0;
                            lane.len = LIVE_EDIT_MS * 0.001 * sr;
                        }
                    }
                }
            }
        }
        for i in 0..n {
            self.now += 1;
            // smoothers
            let cutoff = self.cutoff.next() as f64;
            let reso_t = self.reso.next() as f64 * 0.01;
            self.reso_s += (reso_t - self.reso_s).clamp(-reso_lim, reso_lim);
            let depth = self.depth.next() as f64 * 0.01;
            let mix = self.mix.next() * 0.01;
            let drive_db = self.drive.next() * 0.24;
            let rate = self.rate.next();
            let slew = self.slew.next();
            let contour = self.contour.next();
            let env_a = self.env_amt.next() as f64 * 0.01;
            let lvl_db = self.level.next();
            let lvl = if lvl_db == 0.0 { 1.0 } else { 10f32.powf(lvl_db / 20.0) };
            let byp = self.bypass_g.next();
            // structural crossfades: a fade commits when it ends; a pending change starts the next one
            self.xf.next();
            if self.xf.is_settled() && self.xf.value() >= 1.0 {
                if self.cfg_prev != self.cfg {
                    self.cfg_prev = self.cfg;
                    self.clean_act ^= 1;
                }
                if let Some(c) = self.cfg_pending.take() {
                    if c != self.cfg {
                        self.cfg = c;
                        let inc = self.clean_act ^ 1;
                        for ch in 0..nch {
                            let f = self.fc_to[ch].plain as f32;
                            let slot = &mut self.ch[ch].clean[inc];
                            slot.reset();
                            slot.set(c, f, self.reso_s, fi32);
                        }
                        self.xf.set_immediate(0.0);
                        self.xf.set_target(1.0);
                    }
                }
            }
            let xf = if self.cfg_prev == self.cfg { 1.0 } else { self.xf.value() as f64 };
            self.xv.next();
            if self.xv.is_settled() && self.xv.value() >= 1.0 {
                self.voice_prev = self.voice;
                if let Some(vn) = self.voice_pending.take() {
                    if vn != self.voice {
                        self.voice = vn;
                        let (act, cfg) = (self.clean_act, self.cfg);
                        for ch in 0..nch {
                            let f = self.fc_to[ch].plain as f32;
                            let chan = &mut self.ch[ch];
                            match vn {
                                voice::LADDER => chan.ladder.reset(),
                                voice::SVF => chan.svf.reset(),
                                _ => {
                                    for c in chan.clean.iter_mut() {
                                        c.reset();
                                    }
                                    chan.clean[act].set(cfg, f, self.reso_s, fi32);
                                }
                            }
                        }
                        self.xv.set_immediate(0.0);
                        self.xv.set_target(1.0);
                    }
                }
            }
            let xv = if self.voice_prev == self.voice { 1.0 } else { self.xv.value() as f64 };
            // detectors
            let mut xm = 0.0f32;
            for c in 0..nch {
                if buffers[c][i].abs() > xm.abs() {
                    xm = buffers[c][i];
                }
            }
            let env_db = self.follower.next(xm, k_att, k_rel);
            self.env_pos = RelativeWindow::position_of(env_db, self.follower.slow_db(), env_sens);
            let ge = self.gate_env.next(xm);
            if ge > gate_open_lin {
                self.gate_open = true;
                self.gate_quiet = 0;
            } else if ge < gate_close_lin {
                self.gate_quiet = self.gate_quiet.saturating_add(1);
                if self.gate_quiet >= gate_hold {
                    self.gate_open = false;
                }
            }
            let cap_target = if gated && !self.gate_open { 1.0 } else { 0.0 };
            self.cap_w += (cap_target - self.cap_w).clamp(-cap_step, cap_step);
            let mut picked = false;
            if trigger == trig::PICK {
                let pe = self.pick.envelope(xm);
                if self.pick.detect(pe, pe > floor_db) {
                    picked = true;
                    self.picks += 1;
                }
            }
            // the clock
            let sync_beats = Sync::from_index(self.latched.sync).beats();
            let beat_sync = trigger == trig::BEAT && host_pos.is_some() && sync_beats.is_some();
            if beat_sync != self.beat_was {
                if beat_sync {
                    for l in self.lanes.iter_mut() {
                        l.order.restart(0);
                        l.last_abs = i64::MIN;
                    }
                } else {
                    self.restart();
                }
                self.beat_was = beat_sync;
            }
            if picked {
                self.restart();
            }
            let step_len = self.step_samples(rate);
            let tick = match (beat_sync, host_pos, sync_beats) {
                (true, Some(p0), Some(b)) => self.clock.tick_host(p0 + i as f64 / spb, b, 0.0),
                _ => self.clock.tick_free(step_len, 0.0),
            };
            if tick.boundary && (tick.steps_f.floor() as i64) % 2 == 0 {
                self.latched.swing = v[p::SWING].clamp(0.0, 75.0) as f64 * 0.01;
            }
            let lanes_n = if nch > 1 && phase_steps > 0.0 { 2 } else { 1 };
            let mut p_lane = [tick.steps_f; MAX_CH];
            for li in 0..lanes_n {
                let p_c = tick.steps_f + if li == 1 { self.latched.n as f64 * phase_steps } else { 0.0 };
                p_lane[li] = p_c;
                let pos = locate(p_c, step_len, self.latched.swing);
                if pos.abs != self.lanes[li].last_abs {
                    self.lanes[li].last_abs = pos.abs;
                    if li == 0 {
                        // latch what the step reads (swing at even plain boundaries, above)
                        let sw = self.latched.swing;
                        self.latched = Latched::from(&v);
                        self.latched.swing = sw;
                        if self.latched.source != self.src_cur {
                            for lane in self.lanes.iter_mut() {
                                lane.xf_from = lane.m;
                                lane.xf_t = 0.0;
                            }
                            self.src_cur = self.latched.source;
                        }
                    }
                    self.lane_boundary(li, pos.abs, pos.len, slew, contour, hold);
                }
            }
            for li in 0..lanes_n {
                let lane = &mut self.lanes[li];
                if hold && !lane.frozen {
                    lane.frozen = true;
                    lane.frozen_m = lane.m;
                }
            }
            // depth and the envelope
            let e = self.env_pos as f64;
            let (depth_eff, e_c) = if env_cutoff {
                (depth, 48.0 * env_a * e)
            } else if env_a >= 0.0 {
                (depth * (1.0 - env_a + env_a * e), 0.0)
            } else {
                (depth * (1.0 - env_a.abs() * e), 0.0)
            };
            // the voices' resonance: the Gated caps
            let cw = self.cap_w;
            // Notch never sings: its taps cancel the oscillation only in the linear filter, and a
            // saturated loop leaks it (−12 dB re Low-pass measured); it stops just under the threshold
            let notch_cap = |c: Cfg| if c.ty == NlType::Notch { NOTCH_CAP } else { 1.0 };
            let nc = notch_cap(self.cfg_prev) + (notch_cap(self.cfg) - notch_cap(self.cfg_prev)) * xf;
            let reso_base = self.reso_s.min(nc);
            let reso_l = reso_base.min(1.0 - (1.0 - GATE_CAP_LADDER) * cw);
            let reso_sv = reso_base.min(1.0 - (1.0 - GATE_CAP_SVF) * cw);
            let k_l = nlfilter::ladder_k(reso_l);
            let r_s = nlfilter::svf_r(reso_sv);
            let seed_l = reso_l >= 0.9;
            let seed_s = reso_sv >= 0.9;
            // a control block starts: the cut-offs for its samples
            if self.ctl == 0 {
                for li in 0..lanes_n {
                    let (m, c) = self.lane_mod(li, depth_eff, p_lane[li], quantize, shape, sr);
                    let f = self.lane_fc(m, c, e_c, cutoff, reso_l, reso_sv);
                    self.fc_from[li] = self.fc_to[li];
                    self.fc_to[li] = f;
                }
                if lanes_n == 1 {
                    self.fc_from[1] = self.fc_from[0];
                    self.fc_to[1] = self.fc_to[0];
                }
                // Clean is set once per block
                let (cfg, cfg_prev, act) = (self.cfg, self.cfg_prev, self.clean_act);
                let fading = cfg_prev != cfg;
                if self.voice == voice::CLEAN || self.voice_prev == voice::CLEAN {
                    for c in 0..nch {
                        let f = self.fc_to[c].plain as f32;
                        if fading {
                            self.ch[c].clean[act].set(cfg_prev, f, self.reso_s, fi32);
                            self.ch[c].clean[act ^ 1].set(cfg, f, self.reso_s, fi32);
                        } else {
                            self.ch[c].clean[act].set(cfg, f, self.reso_s, fi32);
                        }
                    }
                }
                self.fc_meter = self.fc_to[0].plain as f32;
            }
            self.ctl = (self.ctl + 1) % k_blk;
            for lane in self.lanes.iter_mut() {
                lane.t += 1.0;
                lane.c_t += 1.0;
                lane.xf_t += 1.0;
            }
            // audio
            let kd = 10f32.powf(drive_db / 20.0);
            let kd_sqrt = kd.sqrt();
            let mut lows = 0.0f64;
            let mut highs = [0.0f32; MAX_CH];
            for c in 0..nch {
                let x = buffers[c][i];
                if use_split {
                    let b = self.ch[c].split.process(x as f64);
                    lows += b.low;
                    highs[c] = b.high as f32;
                } else {
                    highs[c] = x;
                }
            }
            let lows = (lows / nch as f64) as f32;
            let sub0 = (self.ctl + k_blk - 1) % k_blk * self.factor;
            for c in 0..nch {
                let x = buffers[c][i];
                let (ff, ft) = (self.fc_from[c], self.fc_to[c]);
                let core = |chan: &mut Chan, xin: f32, j: usize| -> f64 {
                    let w = (sub0 + j + 1) as f64 / CONTROL_BLOCK as f64;
                    let driven = if drive_db > 0.0 { chan.adaa.process(Shaper::Tanh, xin * kd) / kd_sqrt } else { xin };
                    let run = |vc: usize, chan: &mut Chan| -> f64 {
                        match vc {
                            voice::LADDER => {
                                let fc = ff.ladder + (ft.ladder - ff.ladder) * w;
                                let g = tan_fast(std::f64::consts::PI * fc / fi);
                                let d = driven as f64 + if seed_l { SEED * chan.noise.next_f64() } else { 0.0 };
                                let t = chan.ladder.tick(d, g, k_l);
                                let o = t.out(self.cfg.ty, self.cfg.four, k_l);
                                if xf < 1.0 {
                                    t.out(self.cfg_prev.ty, self.cfg_prev.four, k_l) + (o - t.out(self.cfg_prev.ty, self.cfg_prev.four, k_l)) * xf
                                } else {
                                    o
                                }
                            }
                            voice::SVF => {
                                let fc = ff.svf + (ft.svf - ff.svf) * w;
                                let g = tan_fast(std::f64::consts::PI * fc / fi);
                                let d = driven as f64 + if seed_s { SEED * chan.noise.next_f64() } else { 0.0 };
                                let pre = chan.svf.pre(d, g);
                                let input = |cfg: Cfg| -> f64 {
                                    if cfg.four {
                                        match cfg.ty {
                                            NlType::LowPass => pre.lp,
                                            NlType::BandPass => pre.bp,
                                            NlType::HighPass => pre.hp,
                                            _ => d,
                                        }
                                    } else {
                                        d
                                    }
                                };
                                let xin = if xf < 1.0 { input(self.cfg_prev) + (input(self.cfg) - input(self.cfg_prev)) * xf } else { input(self.cfg) };
                                let mut t = chan.svf.tick(xin, g, r_s);
                                t.x = d;
                                let o = t.out(self.cfg.ty);
                                if xf < 1.0 {
                                    let op = t.out(self.cfg_prev.ty);
                                    op + (o - op) * xf
                                } else {
                                    o
                                }
                            }
                            _ => {
                                let act = self.clean_act;
                                if xf < 1.0 {
                                    let op = chan.clean[act].process(self.cfg_prev, driven) as f64;
                                    let o = chan.clean[act ^ 1].process(self.cfg, driven) as f64;
                                    op + (o - op) * xf
                                } else {
                                    chan.clean[act].process(self.cfg, driven) as f64
                                }
                            }
                        }
                    };
                    let o = run(self.voice, chan);
                    if xv < 1.0 {
                        let op = run(self.voice_prev, chan);
                        op + (o - op) * xv
                    } else {
                        o
                    }
                };
                let dry_part = if mix >= 1.0 { 0.0 } else { highs[c] * (1.0 - mix) } + if use_split { lows } else { 0.0 };
                let factor = self.factor;
                let (wet, dry) = if factor > 1 {
                    let chan = &mut self.ch[c];
                    let mut u = [0.0f64; MAX_FACTOR];
                    chan.os.up(highs[c] as f64, &mut u);
                    let mut o = [0.0f64; MAX_FACTOR];
                    for j in 0..factor {
                        o[j] = core(chan, u[j] as f32, j);
                    }
                    let wet = chan.os.down(&mut o) as f32;
                    // the dry share through the same group delay; skipped once it has been silent a while
                    chan.dry_quiet = if dry_part == 0.0 { chan.dry_quiet.saturating_add(1) } else { 0 };
                    let dry = if chan.dry_quiet > 1024 {
                        if chan.dry_quiet == 1025 {
                            chan.dry_os.reset();
                        }
                        0.0
                    } else {
                        chan.dry_os.identity(dry_part as f64) as f32
                    };
                    (wet, dry)
                } else {
                    (core(&mut self.ch[c], highs[c], 0) as f32, dry_part)
                };
                let mut y = if mix >= 1.0 && !use_split && self.factor == 1 { wet } else { wet * mix + dry };
                if lvl != 1.0 {
                    y *= lvl;
                }
                buffers[c][i] = if byp >= 1.0 { y } else { x + (y - x) * byp };
            }
        }
        self.step_meter = self.lanes[0].cur as f32 + 1.0;
    }
}

impl Default for SeqFilter {
    fn default() -> Self {
        Self::new()
    }
}

impl Effect for SeqFilter {
    fn params(&self) -> &'static [ParamInfo] {
        &PARAMS
    }

    fn prepare(&mut self, sample_rate: f32, _max_block: usize, channels: usize) {
        self.sr = sample_rate;
        self.nch = channels.clamp(1, MAX_CH);
        let stages = if sample_rate < 80000.0 {
            2
        } else if sample_rate < 160000.0 {
            1
        } else {
            0
        };
        self.factor = 1 << stages;
        self.fi = sample_rate as f64 * self.factor as f64;
        for c in self.ch.iter_mut() {
            c.os.set_stages(stages);
            c.dry_os.set_stages(stages);
        }
        for (_, e) in self.smoothers() {
            e.prepare(sample_rate);
        }
        self.level.prepare(sample_rate);
        self.bypass_g.prepare(sample_rate);
        self.xf.prepare(sample_rate);
        self.xv.prepare(sample_rate);
        self.pick.prepare(sample_rate);
        self.pick_settings();
        self.follower.prepare(sample_rate);
        self.gate_env.prepare(sample_rate);
        for c in self.ch.iter_mut() {
            c.split.prepare(sample_rate, 20.0);
        }
    }

    fn reset(&mut self) {
        let v = self.s.v;
        for (i, e) in self.smoothers() {
            e.settle(v[i].clamp(PARAMS[i].min, PARAMS[i].max));
        }
        self.reso_s = v[p::RESO].clamp(0.0, 100.0) as f64 * 0.01;
        self.level.set_target(v[p::LEVEL].clamp(-20.0, 12.0));
        self.level.settle();
        self.was_bypassed = v[p::BYPASS] >= 0.5;
        self.bypass_g.set_immediate(if self.was_bypassed { 0.0 } else { 1.0 });
        self.was_restart = v[p::RESTART] >= 0.5;
        if let Some(c) = self.cfg_pending.take() {
            self.cfg = c;
        }
        self.cfg_prev = self.cfg;
        self.xf.set_immediate(1.0);
        self.clean_act = 0;
        if let Some(vn) = self.voice_pending.take() {
            self.voice = vn;
        }
        self.voice_prev = self.voice;
        self.xv.set_immediate(1.0);
        for l in self.lanes.iter_mut() {
            l.reset();
        }
        self.latched = Latched::from(&v);
        self.src_cur = self.latched.source;
        self.beat_was = false;
        self.pick.reset();
        self.follower.reset();
        self.env_pos = 0.0;
        self.gate_env.reset();
        self.gate_open = false;
        self.gate_quiet = 0;
        self.cap_w = if idx(v[p::SING], 2) == 0 { 1.0 } else { 0.0 };
        let bk = v[p::BASS_KEEP].clamp(0.0, 300.0);
        for c in self.ch.iter_mut() {
            c.os.reset();
            c.dry_os.reset();
            c.dry_quiet = 0;
            c.reset_cores();
            c.noise.reset();
            c.split.set_freq_now(bk.max(20.0));
            c.split.reset();
        }
        self.ctl = 0;
        self.fc_from = [Fc::default(); MAX_CH];
        self.fc_to = [Fc::default(); MAX_CH];
        self.now = 0;
        self.step_meter = 0.0;
        self.fc_meter = 0.0;
        self.restart();
        self.restarts = 0;
        self.picks = 0;
        // the first control block's cut-off: no glide from 0 Hz
        let f = self.lane_fc(0.0, 0.0, 0.0, v[p::CUTOFF].clamp(20.0, 18000.0) as f64, self.reso_s, self.reso_s);
        self.fc_to = [f; MAX_CH];
    }

    fn set_param(&mut self, id: &str, value: f32) {
        if let Some(i) = PARAMS.iter().position(|pi| pi.id == id) {
            let value = if matches!(PARAMS[i].kind, ParamKind::Int | ParamKind::Enum(_)) { value.round() } else { value };
            let s = self.s.with(i, value);
            self.set(s);
        }
    }

    fn set_transport(&mut self, transport: TransportInfo) {
        self.transport = transport;
    }

    fn meter(&self, id: &str) -> Option<f32> {
        match id {
            "step" => Some(self.step_meter),
            "fc" => Some(self.fc_meter),
            _ => None,
        }
    }

    fn process(&mut self, buffers: &mut [&mut [f32]]) {
        let _ftz = gfx_dsp::util::FtzGuard::new();
        self.process_block(buffers);
    }
}

#[cfg(test)]
mod tests;
