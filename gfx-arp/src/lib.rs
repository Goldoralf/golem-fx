// SPDX-License-Identifier: GPL-3.0-or-later
//! gfx-arp — golem's arpeggiator (design: README.md, its review applied).
//!
//! Each note played becomes a tempo-synced pattern of pitch-shifted steps (block `arpeggiator`):
//!
//! - **Clock**: gfx-dsp `stepclock` (gfx-killswitch's arithmetic): free at the host tempo or `rate`, or the
//!   host's position (Beat, Pick on Beat); swing pairs; Forward · Reverse · Ping-pong · Random · Pendulum ·
//!   Walk; `repeats` passes then silence.
//! - **Restart** (`trigger`): Engage · Pick (gfx-dsp `onset::Pick` with gfx-killswitch's `sens` mapping and
//!   the slope test) · Beat · Note (Pick + `onset::PitchJump` on this pedal's YIN, a 60 ms same-note
//!   hold-off) · Pick on Beat (the index restarts at the pick, the boundaries stay on the grid).
//! - **Steps**: 13 built-in figures that own their steps, gates and ties, or Custom (`s1` … `s16`, the
//!   `pattern` / `ties` / `accent` masks, bit 0 = step 1). Scale mode: gfx-pitch's harmony law.
//! - **Two paths** (§3.1): a step at exactly 0 st plays its source directly (zero lag, bit-exact); a shifted
//!   step plays gfx-dsp's `CenteredShifter` (Mono, centre 12 / 24 ms) or `PvShifter` (Poly, Stable). The
//!   shifter is pre-set on the next shifted step while the unison path sounds; ties cross between the paths
//!   in 6 ms; untied steps change at the bottom of their gate dip.
//! - **Re-pick** (§3.4): each untied step replays the pick's attack from a 4 s history.
//! - **Latency**: 0 reported (the dry and the gates at zero delay; shifted steps' content lags by the
//!   engine's centre). `align` reports the engine's latency and delays the dry and the unison path.

#![allow(clippy::needless_range_loop, clippy::too_many_arguments)]

use gfx_dsp::delay::DelayLine;
use gfx_dsp::detect::{harmony_interval, NoteTracker, PitchDetector, F_MAX, SCALES};
use gfx_dsp::effect::ParamKind;
use gfx_dsp::exp_smooth::ExpSmoother;
use gfx_dsp::onset::{Pick, PickSettings, PitchJump};
use gfx_dsp::pitch::CenteredShifter;
use gfx_dsp::pv_shift::PvShifter;
use gfx_dsp::smooth::{LinearRamp, OnePole};
use gfx_dsp::stepclock::{locate, rc, Order, StepClock, StepOrder};
use gfx_dsp::transport::{Sync, TransportInfo};
use gfx_dsp::{Effect, ParamInfo};

#[cfg(feature = "plugin")]
pub mod plugin;

const MAX_CH: usize = 2;
/// Below this peak the input counts as silence (−50 dBFS): the floor of what sits before the pedal (a
/// NAM model's hiss) before a patch's signal arrives (gfx-fuzz's `QUIET`).
const QUIET: f32 = 3.16e-3;
/// The shifter's fade-in after a wake, once its own latency has filled it (ms).
const WAKE_FILL_MS: f32 = 2.0;

const fn int(id: &'static str, name: &'static str, min: f32, max: f32, default: f32) -> ParamInfo {
    ParamInfo { id, name, min, max, default, kind: ParamKind::Int, exp: false }
}

/// The built-in figures' names, in `figure`'s order (the enum grows at the end, after Custom).
pub const FIGURE_NAMES: [&str; 14] =
    ["Up", "Down", "Up-Down", "Seventh", "Octaves", "Octave Drop", "Fifths", "Power Climb", "Trill", "Pedal", "Cascade", "Gallop", "Swoop", "Custom"];
pub const CUSTOM: usize = 13;

/// A built-in figure: its steps (semitones), gates and ties (bit 0 = step 1), and the glide it owns on its
/// ties (a fraction of a step).
pub struct Figure {
    pub steps: &'static [i32],
    pub gates: u32,
    pub ties: u32,
    pub glide: f64,
}

const fn fig(steps: &'static [i32]) -> Figure {
    Figure { steps, gates: 0xffff, ties: 0, glide: 0.0 }
}

/// README §4.4.
pub static FIGURES: [Figure; 13] = [
    fig(&[0, 4, 7, 12]),
    fig(&[12, 7, 4, 0]),
    fig(&[0, 4, 7, 12, 7, 4]),
    fig(&[0, 4, 7, 10]),
    fig(&[0, 12]),
    fig(&[0, -12]),
    fig(&[0, 7, 12, 7]),
    fig(&[0, 7, 12, 19]),
    fig(&[0, 2]),
    fig(&[0, 7, 0, 9, 0, 12, 0, 9]),
    fig(&[19, 16, 12, 7, 4, 0, -5, -12]),
    // long – short – short: step 1 tied into step 2 (both the root)
    Figure { steps: &[0, 0, 12, 7], gates: 0xffff, ties: 0b0001, glide: 0.0 },
    // root ↗ fifth ↗ octave, rest: half a step of glide on each tie, so each note is held half a step
    Figure { steps: &[0, 7, 12, 12], gates: 0b0111, ties: 0b0011, glide: 0.5 },
];

pub static PARAMS: [ParamInfo; 46] = [
    ParamInfo::enumeration("figure", "Figure", 14, 0),
    ParamInfo::enumeration("sync", "Sync", 17, 13),
    ParamInfo::float("mix", "Mix", 0.0, 100.0, 50.0).with_exp(),
    ParamInfo::float("length", "Length", 5.0, 100.0, 75.0).with_exp(),
    ParamInfo::float("glide", "Glide", 0.0, 500.0, 0.0).with_exp(),
    ParamInfo::float("swing", "Swing", 0.0, 75.0, 0.0),
    int("s1", "Step 1", -24.0, 24.0, 0.0),
    int("s2", "Step 2", -24.0, 24.0, 4.0),
    int("s3", "Step 3", -24.0, 24.0, 7.0),
    int("s4", "Step 4", -24.0, 24.0, 12.0),
    int("s5", "Step 5", -24.0, 24.0, 12.0),
    int("s6", "Step 6", -24.0, 24.0, 7.0),
    int("s7", "Step 7", -24.0, 24.0, 4.0),
    int("s8", "Step 8", -24.0, 24.0, 0.0),
    int("s9", "Step 9", -24.0, 24.0, 0.0),
    int("s10", "Step 10", -24.0, 24.0, 0.0),
    int("s11", "Step 11", -24.0, 24.0, 0.0),
    int("s12", "Step 12", -24.0, 24.0, 0.0),
    int("s13", "Step 13", -24.0, 24.0, 0.0),
    int("s14", "Step 14", -24.0, 24.0, 0.0),
    int("s15", "Step 15", -24.0, 24.0, 0.0),
    int("s16", "Step 16", -24.0, 24.0, 0.0),
    int("steps", "Steps", 1.0, 16.0, 8.0),
    int("pattern", "Gates", 1.0, 65535.0, 65535.0),
    int("ties", "Ties", 0.0, 65535.0, 0.0),
    int("accent", "Accents", 0.0, 65535.0, 0.0),
    ParamInfo::enumeration("order", "Order", 6, 0),
    ParamInfo::float("accent_depth", "Accent Depth", 0.0, 12.0, 0.0),
    ParamInfo::enumeration("trigger", "Trigger", 5, 1),
    ParamInfo::float("sens", "Sensitivity", 0.0, 100.0, 50.0),
    ParamInfo::float("rate", "Rate", 1.0, 30.0, 8.0).with_exp(),
    int("repeats", "Repeats", 0.0, 16.0, 0.0),
    ParamInfo::float("edge", "Edge", 0.5, 20.0, 3.0),
    ParamInfo::boolean("restart", "Restart", false),
    ParamInfo::boolean("hold", "Hold", false),
    ParamInfo::enumeration("harmony", "Harmony", 2, 0),
    ParamInfo::enumeration("key", "Key", 12, 0),
    ParamInfo::enumeration("scale", "Scale", SCALES.len() as u32, 0),
    ParamInfo::float("shift", "Transpose", -24.0, 24.0, 0.0).with_exp(),
    // v1: Sustain only. Re-pick (index 1) is coded but failed its gate G5 (README, As coded): it is
    // appended to the enum when it passes; the processor already honours 1 (the bench reaches it)
    ParamInfo::enumeration("artic", "Articulation", 1, 0),
    ParamInfo::float("level", "Level", -24.0, 12.0, 0.0),
    ParamInfo::float("pan", "Step Pan", 0.0, 100.0, 0.0),
    ParamInfo::enumeration("engine", "Engine", 2, 0),
    ParamInfo::enumeration("range", "Range", 2, 0),
    ParamInfo::boolean("align", "Align Dry", false),
    ParamInfo::boolean("bypass", "Bypass", false),
];

pub mod p {
    pub const FIGURE: usize = 0;
    pub const SYNC: usize = 1;
    pub const MIX: usize = 2;
    pub const LENGTH: usize = 3;
    pub const GLIDE: usize = 4;
    pub const SWING: usize = 5;
    pub const S1: usize = 6;
    pub const STEPS: usize = 22;
    pub const PATTERN: usize = 23;
    pub const TIES: usize = 24;
    pub const ACCENT: usize = 25;
    pub const ORDER: usize = 26;
    pub const ACCENT_DEPTH: usize = 27;
    pub const TRIGGER: usize = 28;
    pub const SENS: usize = 29;
    pub const RATE: usize = 30;
    pub const REPEATS: usize = 31;
    pub const EDGE: usize = 32;
    pub const RESTART: usize = 33;
    pub const HOLD: usize = 34;
    pub const HARMONY: usize = 35;
    pub const KEY: usize = 36;
    pub const SCALE: usize = 37;
    pub const SHIFT: usize = 38;
    pub const ARTIC: usize = 39;
    pub const LEVEL: usize = 40;
    pub const PAN: usize = 41;
    pub const ENGINE: usize = 42;
    pub const RANGE: usize = 43;
    pub const ALIGN: usize = 44;
    pub const BYPASS: usize = 45;
    pub const N: usize = 46;
}

/// `trigger` options.
pub mod trig {
    pub const ENGAGE: usize = 0;
    pub const PICK: usize = 1;
    pub const BEAT: usize = 2;
    pub const NOTE: usize = 3;
    pub const PICK_ON_BEAT: usize = 4;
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

/// Mono's centre (ms) per `range`: Guitar 12 (gfx-pitch's Whammy), Bass 24.
pub const CENTRE_MS: [f32; 2] = [12.0, 24.0];
/// Mono's splice search (ms) per `range`: half a period of the lowest note.
pub const SEARCH_MS: [f32; 2] = [6.0, 12.0];
/// YIN's floor (Hz) per `range`.
pub const YIN_FLOOR: [f32; 2] = [75.0, 38.0];
/// The Pick detector's hold (ms) per `range`: one period of the lowest note.
pub const PICK_HOLD_MS: [f32; 2] = [13.4, 26.8];
/// The Re-pick history (s).
pub const HISTORY_S: f32 = 4.0;
/// The Pick detector fires this long after the true onset (ms): Re-pick's t₀ is back-dated by it.
pub const PICK_LAG_MS: f32 = 2.0;
/// The tie crossfade between the unison path and the shifter (ms), centred on the boundary.
pub const PATH_XF_MS: f32 = 6.0;
/// A restart that lands while a step sounds closes it first in this long (ms), then starts step 1.
pub const RESTART_DIP_MS: f32 = 1.0;
/// Poly: the ratio is written this long before a boundary the clock foresees (ms; 1.5 hops).
pub const POLY_PREWRITE_MS: f32 = 7.5;
/// A tied step change between two shifted steps (no glide) dips the gate over this long on each side of
/// the boundary (ms): G1's second fallback (an instant ratio jump burst at −32 … −45 dB, a 4 st / ms slew
/// at −39 dB, both over the −50 dB bound).
pub const TIE_DIP_MS: f32 = 1.0;
/// Re-pick: the replayed attack lands this long after the boundary, under a gate rise of the same length
/// (ms), so the step opens fully on the attack instead of fading it in over `edge`.
pub const REPICK_PRE_MS: f32 = 0.5;
/// Re-pick: the onset is refined this long after the Pick detector fires (ms), on the history.
pub const ONSET_SEARCH_MS: f32 = 1.0;
/// Poly: `edge` at least this (ms).
pub const POLY_EDGE_MS: f32 = 5.0;
/// Note: a pitch jump whose back-dated time falls this soon after a pick restart is that pick's note (ms).
pub const NOTE_HOLDOFF_MS: f32 = 60.0;

/// Reported latency (samples) of `engine` / `range` at `sr` when `align` is on: Mono's centre or the
/// vocoder's Stable synthesis window (gfx-pitch's `latency_of`).
pub fn engine_latency(engine: usize, range: usize, sr: f32) -> usize {
    if engine == 0 {
        (CENTRE_MS[range.min(1)] as f64 * 0.001 * sr as f64).round() as usize
    } else {
        2 * PvShifter::modes(sr)[1].1 - 1
    }
}

/// The total interval folded by octaves into −24 … +24 st (the shifters' ratio limits).
#[inline]
fn fold(mut st: f64) -> f64 {
    while st > 24.0 {
        st -= 12.0;
    }
    while st < -24.0 {
        st += 12.0;
    }
    st
}

/// The settings a step reads, latched at its boundary.
#[derive(Clone, Copy, Debug)]
struct Latched {
    figure: usize,
    n: usize,
    steps: [i32; 16],
    gates: u32,
    ties: u32,
    accent: u32,
    fig_glide: f64,
    order: Order,
    swing: f64,
    sync: usize,
}

impl Latched {
    fn from(v: &[f32; p::N]) -> Self {
        let figure = idx(v[p::FIGURE], 14);
        let mut steps = [0i32; 16];
        let (n, gates, ties, accent, fig_glide) = if figure == CUSTOM {
            for k in 0..16 {
                steps[k] = v[p::S1 + k].round().clamp(-24.0, 24.0) as i32;
            }
            (
                (v[p::STEPS].round() as usize).clamp(1, 16),
                (v[p::PATTERN].round().clamp(0.0, 65535.0) as u32),
                (v[p::TIES].round().clamp(0.0, 65535.0) as u32),
                (v[p::ACCENT].round().clamp(0.0, 65535.0) as u32),
                0.0,
            )
        } else {
            let f = &FIGURES[figure];
            steps[..f.steps.len()].copy_from_slice(f.steps);
            (f.steps.len(), f.gates, f.ties, 0, f.glide)
        };
        Self {
            figure,
            n,
            steps,
            gates,
            ties,
            accent,
            fig_glide,
            order: Order::from_index(idx(v[p::ORDER], 6)),
            swing: v[p::SWING].clamp(0.0, 75.0) as f64 * 0.01,
            sync: idx(v[p::SYNC], 17),
        }
    }
}

/// The step now sounding.
#[derive(Clone, Copy, Debug, Default)]
struct Step {
    /// index 0 … n−1
    k: usize,
    /// a step exists (false before the first boundary and after `repeats` passes)
    active: bool,
    /// its `pattern` bit (false: a rest)
    on: bool,
    tie_in: bool,
    tie_out: bool,
    /// the interval now applied (st, after harmony, before `shift`)
    iv: f64,
    /// where the interval is heading (st): the step's target (harmony may re-target it)
    iv_target: f64,
    /// a glide: from, samples, elapsed
    glide_from: f64,
    glide_n: f64,
    glide_t: f64,
    /// a tie between two shifted steps at different pitches: the gate dips over `TIE_DIP_MS` (G1)
    dip_in: bool,
    /// Re-pick: the replayed attack lands `REPICK_PRE_MS` after the boundary, under a rise that short
    repick_rise: bool,
    accent: f32,
    /// odd steps left, even steps right (`pan`): −1 / +1
    side: f32,
    /// samples since the step started, and its length (samples) at its start
    gt: f64,
    gl: f64,
    /// Re-pick: the unison path's and the shifter input's tap delays (samples; 0 = live)
    d_u: usize,
    d_s: usize,
}

/// What starts a step once the gate is closed: a boundary, a restart, a Pick on Beat index restart.
#[derive(Clone, Copy, Debug)]
struct Pending {
    abs: i64,
    /// the step's length left at the event (samples)
    remaining: f64,
    restart: bool,
}

pub struct Arp {
    s: Settings,
    sr: f32,
    nch: usize,
    transport: TransportInfo,
    // smoothers
    mix: ExpSmoother,
    length: ExpSmoother,
    glide: ExpSmoother,
    rate: ExpSmoother,
    level: ExpSmoother,
    shift_e: ExpSmoother,
    shift_p: OnePole,
    shift_out: f64,
    pan: OnePole,
    bypass_g: LinearRamp,
    gate_eng: LinearRamp,
    was_bypassed: bool,
    was_restart: bool,
    // engines (allocated in prepare; `engine`, `range`, `align` structural)
    engine: usize,
    range: usize,
    align: bool,
    pending_engine: bool,
    eng_hold: usize,
    mono: [CenteredShifter; MAX_CH],
    pv: [PvShifter; MAX_CH],
    /// the dry (and the unison path in Sustain) delayed by λ when `align`
    dry: [DelayLine; MAX_CH],
    /// Re-pick's history of the input
    hist: [DelayLine; MAX_CH],
    hist_max: usize,
    lambda: usize,
    // detectors
    pick: Pick,
    det: PitchDetector,
    notes: NoteTracker,
    jump: PitchJump,
    det_elapsed: u64,
    // clock
    clock: StepClock,
    order: StepOrder,
    beat_was: bool,
    last_abs: i64,
    /// Pick on Beat: grid boundaries before this absolute step are skipped (step 1 lasts through them)
    skip_below: i64,
    /// the absolute step at which the current pass started counting (repeats), for Beat loops
    latched: Latched,
    step: Step,
    /// a step start waiting for the gate's dip
    pending: Option<Pending>,
    dip_left: f64,
    dip_n: f64,
    dip_from: f32,
    /// the gate value last applied
    g_last: f32,
    /// the path weight: 0 = unison path, 1 = shifter
    pw: f64,
    /// the shifter's interval (st)
    sh_st: f64,
    /// hold: the step is frozen; `hold_g` opens its gate
    frozen: bool,
    hold_g: f64,
    // time
    now: u64,
    /// Re-pick: the last onset's time (samples, back-dated by the detector's lag)
    t0: Option<u64>,
    last_pick_restart: Option<u64>,
    // meters
    step_meter: f32,
    note_meter: f32,
    restarts: u64,
    picks: u64,
    /// a restart happened since the last step start (the next boundary is a restart's step 1)
    fresh_restart: bool,
    /// Re-pick: the shifter's input tap, changed λ before the boundary (§3.4)
    d_s_early: Option<usize>,
    /// Re-pick: when to refine the last pick's onset on the history
    onset_at: Option<u64>,
    /// Re-pick: `REPICK_PRE_MS` in samples
    pre_n: usize,
    /// Bypassed and settled (the dry alone, no structural dip running): only the dry runs (through the
    /// history when `align` delays it), the rest waits. Left when the bypass is switched off (the
    /// detectors and the pattern restart from rest, the clock from the transport) or when the dry's
    /// latency must change.
    dormant: bool,
    /// Something other than silence came in since the last rest: until then what a patch sets lands
    /// at once (no glide, no structural dip).
    heard: bool,
    /// Only silence came in since reset: the bypass switches at once too.
    virgin: bool,
    /// A setting changed since the last rest.
    dirty: bool,
    /// After a wake: the samples left until the shifter, restarted empty on a note already sounding,
    /// is full (its latency) and faded in (`WAKE_FILL_MS`); its output is held until then, where a
    /// note from silence would rise through it on its own. 0 = none.
    wake_fill: usize,
    wake_fade: usize,
}

impl Arp {
    pub fn new() -> Self {
        let s = Settings::default();
        let v = s.v;
        Self {
            s,
            sr: 48000.0,
            nch: 1,
            transport: TransportInfo::default(),
            mix: ExpSmoother::new(0.0, 100.0, v[p::MIX]),
            length: ExpSmoother::new(5.0, 100.0, v[p::LENGTH]),
            glide: ExpSmoother::new(0.0, 500.0, v[p::GLIDE]),
            rate: ExpSmoother::new(1.0, 30.0, v[p::RATE]),
            level: ExpSmoother::new(-24.0, 12.0, v[p::LEVEL]),
            shift_e: ExpSmoother::new(-24.0, 24.0, v[p::SHIFT]),
            shift_p: OnePole::new(10.0, v[p::SHIFT], 1e-6),
            shift_out: v[p::SHIFT] as f64,
            pan: OnePole::new(20.0, v[p::PAN], 1e-4),
            bypass_g: LinearRamp::new(10.0, 1.0),
            gate_eng: LinearRamp::new(30.0, 1.0),
            was_bypassed: false,
            was_restart: false,
            engine: 0,
            range: 0,
            align: false,
            pending_engine: false,
            eng_hold: 0,
            mono: Default::default(),
            pv: Default::default(),
            dry: Default::default(),
            hist: Default::default(),
            hist_max: 0,
            lambda: 0,
            pick: Pick::default(),
            det: PitchDetector::default(),
            notes: NoteTracker::default(),
            jump: PitchJump::default(),
            det_elapsed: 0,
            clock: StepClock::new(),
            order: StepOrder::new(),
            beat_was: false,
            last_abs: i64::MIN,
            skip_below: i64::MIN,
            latched: Latched::from(&v),
            step: Step::default(),
            pending: None,
            dip_left: 0.0,
            dip_n: 48.0,
            dip_from: 0.0,
            g_last: 0.0,
            pw: 0.0,
            sh_st: 0.0,
            frozen: false,
            hold_g: 0.0,
            now: 0,
            t0: None,
            last_pick_restart: None,
            step_meter: 0.0,
            note_meter: 12.0,
            restarts: 0,
            picks: 0,
            fresh_restart: true,
            d_s_early: None,
            onset_at: None,
            pre_n: 24,
            dormant: false,
            heard: false,
            virgin: false,
            dirty: false,
            wake_fill: 0,
            wake_fade: 96,
        }
    }

    pub fn settings(&self) -> Settings {
        self.s
    }

    /// Meters: the sounding step (0 = idle or repeats done, 1 – 16) and the tracked pitch class (12 = none).
    pub fn meters(&self) -> (f32, f32) {
        (self.step_meter, self.note_meter)
    }

    /// Diagnostics: restarts of the pattern and picks heard.
    pub fn counters(&self) -> (u64, u64) {
        (self.restarts, self.picks)
    }

    /// Diagnostics: the shifter's interval and the path weight (0 unison, 1 shifter).
    pub fn path_state(&self) -> (f64, f64) {
        (self.sh_st, self.pw)
    }

    /// Reported latency (samples): 0, or the engine's when `align` is on. Follows a pending change.
    pub fn latency_samples(&self) -> usize {
        let v = &self.s.v;
        if v[p::ALIGN] >= 0.5 {
            engine_latency(idx(v[p::ENGINE], 2), idx(v[p::RANGE], 2), self.sr)
        } else {
            0
        }
    }

    pub fn set(&mut self, s: Settings) {
        let v = &s.v;
        let old = self.s.v;
        let now = self.now;
        if *v != old {
            self.dirty = true;
        }
        for (i, e) in [
            (p::MIX, &mut self.mix),
            (p::LENGTH, &mut self.length),
            (p::GLIDE, &mut self.glide),
            (p::RATE, &mut self.rate),
            (p::LEVEL, &mut self.level),
            (p::SHIFT, &mut self.shift_e),
        ] {
            if v[i] != old[i] {
                e.set_target(v[i].clamp(PARAMS[i].min, PARAMS[i].max), now);
            }
        }
        self.pan.set_target(v[p::PAN]);
        // `engine`, `range`, `align`: at the block start (`structural`)
        if v[p::RANGE] != old[p::RANGE] || v[p::SENS] != old[p::SENS] {
            self.s = s;
            self.pick_settings();
        }
        self.s = s;
    }

    fn pick_settings(&mut self) {
        let sens = self.s.v[p::SENS].clamp(0.0, 100.0) * 0.01;
        let range = idx(self.s.v[p::RANGE], 2);
        self.pick.set(PickSettings { rise_db: 12.0 - 10.0 * sens, slope_ms: 3.0, hold_ms: PICK_HOLD_MS[range], refractory_ms: 40.0 });
    }

    fn apply_engine(&mut self) {
        let v = self.s.v;
        self.engine = idx(v[p::ENGINE], 2);
        self.range = idx(v[p::RANGE], 2);
        self.align = v[p::ALIGN] >= 0.5;
        let sr = self.sr;
        for m in self.mono.iter_mut() {
            m.configure(sr, CENTRE_MS[self.range], SEARCH_MS[self.range], 60.0);
            m.set_recentre(false);
        }
        for pv in self.pv.iter_mut() {
            pv.configure(1);
        }
        for d in self.dry.iter_mut() {
            d.reset();
        }
        self.lambda = engine_latency(self.engine, self.range, sr);
        self.det.set_range(YIN_FLOOR[self.range], F_MAX);
        self.pick_settings();
    }

    /// Re-pick's t₀: in the history from 4 ms before the detection to now (`ONSET_SEARCH_MS` after it),
    /// the first 0.25 ms window whose RMS rises past 10 % of the way from the quietest window before the
    /// loudest to the loudest. The detector's own lag (0 – 2 ms) then no longer shifts the replays.
    fn refine_onset(&mut self) {
        let sr = self.sr as f64;
        let w = ((0.00025 * sr) as usize).max(4);
        let hop = (w / 4).max(1);
        let span = ((0.004 + ONSET_SEARCH_MS as f64 * 0.001) * sr) as usize;
        if span + w >= self.hist_max {
            return;
        }
        let h = &self.hist[0];
        let rms_at = |d: usize| -> f64 { ((0..w).map(|j| (h.tap(d + j) as f64).powi(2)).sum::<f64>() / w as f64).sqrt() };
        // windows from the oldest (delay span) to the newest (delay 0); a window at delay d covers d … d + w
        let mut best = (0usize, 0.0f64);
        let mut d = span;
        while d >= hop {
            let r = rms_at(d);
            if r > best.1 {
                best = (d, r);
            }
            d -= hop;
        }
        if best.1 <= 1e-6 {
            return;
        }
        let mut lo = f64::MAX;
        let mut d = span;
        while d > best.0 {
            lo = lo.min(rms_at(d));
            d -= hop;
        }
        if lo == f64::MAX {
            return;
        }
        let th = lo + 0.1 * (best.1 - lo);
        let mut d = span;
        while d > best.0 {
            if rms_at(d) >= th {
                // the window's newest sample is where the level rose
                self.t0 = Some(self.now.saturating_sub(d as u64));
                return;
            }
            d -= hop;
        }
    }

    /// Restarts the pattern at step 1 (the free clock and the order's origin).
    pub fn restart(&mut self) {
        self.clock.restart();
        self.order.restart(0);
        self.last_abs = i64::MIN;
        self.skip_below = i64::MIN;
        self.restarts += 1;
        self.fresh_restart = true;
    }

    /// The step's length (samples) at the latched `sync`, or `rate`.
    fn step_samples(&self, rate: f32) -> f64 {
        match Sync::from_index(self.latched.sync).beats() {
            Some(b) => self.transport.note_samples(b, self.sr),
            None => self.sr as f64 / rate.max(0.1) as f64,
        }
    }

    /// The interval (st, before `shift`) of step `k` under the latched figure, at pitch class `pc`.
    #[inline]
    fn interval_of(&self, k: usize, pc: u8) -> f64 {
        let s = self.latched.steps[k.min(15)];
        let v = &self.s.v;
        if v[p::HARMONY] >= 0.5 {
            harmony_interval(pc, idx(v[p::KEY], 12) as u8, idx(v[p::SCALE], SCALES.len()), s as f32) as f64
        } else {
            s as f64
        }
    }

    fn pc(&self) -> u8 {
        self.notes.pitch_class().unwrap_or(idx(self.s.v[p::KEY], 12) as u8)
    }

    fn poly(&self) -> bool {
        self.engine == 1
    }

    fn repick(&self) -> bool {
        self.s.v[p::ARTIC] >= 0.5 && !self.poly()
    }

    /// Starts the step at absolute step `abs`, `remaining` samples long.
    fn start_step(&mut self, ev: Pending, beat_loop: bool, glide_s: f64, length: f32) {
        let v = self.s.v;
        let prev = self.step;
        let prev_latched = self.latched;
        self.latched = Latched::from(&v);
        let l = self.latched;
        let k = self.order.advance(ev.abs, l.n, l.order);
        let repeats = v[p::REPEATS].round() as u32;
        let done = repeats > 0 && !beat_loop && self.order.passes() >= repeats;
        let gl = ev.remaining.max(1.0);
        if self.frozen {
            if self.s.v[p::HOLD] >= 0.5 {
                // frozen: the step stays, its timing follows the clock
                self.step.gt = 0.0;
                self.step.gl = gl;
                return;
            }
            self.frozen = false;
            self.hold_g = 0.0;
        }
        let pc = self.pc();
        let on = !done && l.gates >> k & 1 == 1;
        // a tie sits on the outgoing step; a tie into a rest is ignored; a restart breaks it
        let tie_in = !ev.restart && prev.active && prev.on && on && prev.tie_out;
        let next = self.order.next();
        let next_done = repeats > 0 && !beat_loop && (self.order.rel() + 1) / l.order.pass_len(l.n) >= repeats as i64;
        let tie_out = on && l.ties >> k & 1 == 1 && l.gates >> next & 1 == 1 && !next_done;
        let target = self.interval_of(k, pc);
        let mut st = Step {
            k,
            active: !done,
            on,
            tie_in,
            tie_out,
            iv: target,
            iv_target: target,
            glide_from: target,
            glide_n: 0.0,
            glide_t: 0.0,
            dip_in: false,
            repick_rise: false,
            accent: 1.0,
            side: if k % 2 == 0 { -1.0 } else { 1.0 },
            gt: 0.0,
            gl,
            d_u: 0,
            d_s: 0,
        };
        if l.figure == CUSTOM && l.accent != 0 && l.accent >> k & 1 == 0 {
            st.accent = 10f32.powf(-v[p::ACCENT_DEPTH].clamp(0.0, 12.0) / 20.0);
        }
        // glide: at a pitch change while the gate stays open (ties, `length` 100 %)
        let open_end = prev.active && prev.on && (tie_in || (length >= 99.95 && on));
        if open_end && target != prev.iv {
            let fig_g = if tie_in && prev_latched.fig_glide > 0.0 { prev_latched.fig_glide * gl } else { 0.0 };
            let g = glide_s.max(fig_g).min(gl);
            if g >= 1.0 {
                st.iv = prev.iv;
                st.glide_from = prev.iv;
                st.glide_n = g;
            }
        }
        let prev_total = fold(prev.iv + self.shift_out);
        if tie_in && st.glide_n == 0.0 && target != prev.iv && prev_total != 0.0 && fold(target + self.shift_out) != 0.0 {
            // G1: the step before dipped over its last `TIE_DIP_MS`; the pitch changes at the bottom
            st.dip_in = true;
        }
        // Re-pick: the taps of an untied step (a tie keeps its taps)
        if self.repick() {
            if tie_in {
                st.d_u = prev.d_u;
                st.d_s = prev.d_s;
            } else if !ev.restart {
                if let Some(t0) = self.t0 {
                    let age = self.now.saturating_sub(t0) as usize + self.pre_n;
                    if age < self.hist_max {
                        st.d_u = age;
                        // the shifter's tap: changed λ early when the step before let it (set in `process`),
                        // else at this boundary (the attack trails by up to λ)
                        st.d_s = self.d_s_early.unwrap_or(age);
                        st.repick_rise = true;
                    }
                }
            }
        }
        self.d_s_early = None;
        // the path changes at the bottom of an untied step's dip
        let total = fold(st.iv + self.shift_out);
        if !tie_in || st.dip_in {
            if !tie_in {
                self.pw = if total != 0.0 || st.glide_n > 0.0 { 1.0 } else { 0.0 };
            }
            // a fresh pair of grains at the bottom of the dip (G1, G5): the gate is closed at this sample
            if self.pw > 0.0 && self.engine == 0 && st.on {
                for m in self.mono.iter_mut() {
                    m.set_semitones(total);
                    m.retrigger();
                }
                self.sh_st = total;
            }
        }
        self.step_meter = if st.active { (k + 1) as f32 } else { 0.0 };
        self.step = st;
    }
}

impl Default for Arp {
    fn default() -> Self {
        Self::new()
    }
}

impl Arp {
    /// The dry's latency now (samples): λ when `align` is on, as applied (a pending change excepted).
    fn dry_latency(&self) -> usize {
        if self.align {
            self.lambda
        } else {
            0
        }
    }

    /// A change of `engine`, `range` or `align`: the output dips while the engine is rebuilt. Bypassed
    /// (heading there or dormant) only when the dry's latency changes with it (the dry's own dip); else
    /// it waits for the wake, which rebuilds from rest.
    fn structural(&mut self) {
        let v = &self.s.v;
        if !self.pending_engine && (idx(v[p::ENGINE], 2) != self.engine || idx(v[p::RANGE], 2) != self.range || (v[p::ALIGN] >= 0.5) != self.align) && (!self.was_bypassed || self.latency_samples() != self.dry_latency()) {
            self.pending_engine = true;
            self.gate_eng.set_target(0.0);
        }
    }

    /// Bypassed and settled: only the dry runs (tests, golem-rack's load figures).
    pub fn is_dormant(&self) -> bool {
        self.dormant
    }

    /// Everything from rest on the current settings (reset, the wake from the dormant bypass, a patch
    /// landing before any signal), the history (the dry's delay line) kept. With `keep_engine` the
    /// engine stays as built (the dry's latency changes through the structural dip).
    fn from_rest(&mut self, keep_engine: bool) {
        self.dormant = false;
        self.wake_fill = 0;
        self.heard = false;
        self.dirty = false;
        self.rest(keep_engine);
    }

    pub fn process_block(&mut self, buffers: &mut [&mut [f32]]) {
        let nch = buffers.len().min(MAX_CH);
        let n = buffers.first().map_or(0, |b| b.len());
        // ---- dormant bypass: the dry alone (delayed by λ when `align`)
        if self.dormant {
            let lat = self.dry_latency();
            let relatch = self.latency_samples() != lat;
            if self.s.v[p::BYPASS] >= 0.5 && !relatch {
                if self.virgin {
                    self.virgin = buffers[..nch].iter().all(|b| b.iter().all(|v| v.abs() < QUIET));
                }
                // the history runs on: the dry's delay line with `align`, Re-pick's and the shifters'
                // past on wake
                for c in 0..nch {
                    let h = &mut self.hist[c];
                    if lat > 0 {
                        for x in buffers[c].iter_mut() {
                            h.push(*x);
                            *x = h.tap(lat);
                        }
                    } else {
                        for &x in buffers[c].iter() {
                            h.push(x);
                        }
                    }
                }
                return;
            }
            // switched on, or the dry's latency changes: the detectors, the pattern and the smoothers
            // from rest on the current settings, the history kept; the engine rebuilt at once, or
            // through the structural dip when the dry's latency changes (the dry dips with it)
            self.from_rest(relatch);
            self.was_bypassed = true;
            self.bypass_g.set_immediate(0.0);
            self.wake_fade = ((WAKE_FILL_MS * 0.001 * self.sr) as usize).max(1);
            let lam = engine_latency(self.engine, self.range, self.sr);
            // the grains need half a centre more (Mono), the frames two hops (Poly): measured
            self.wake_fill = if self.engine == 1 { 2 * lam } else { 3 * lam / 2 } + self.wake_fade;
        }
        let pk = buffers[..nch].iter().map(|b| b.iter().fold(0.0f32, |m, v| m.max(v.abs()))).fold(0.0f32, f32::max);
        if !self.heard {
            // nothing heard yet: what a patch sets lands at once (a block ahead of the signal at most)
            if self.dirty {
                let (byp, g) = (self.was_bypassed, self.bypass_g.value());
                self.from_rest(false);
                if !self.virgin {
                    self.was_bypassed = byp;
                    self.bypass_g.set_immediate(g);
                }
            }
            self.heard = pk >= QUIET;
        }
        let v = self.s.v;
        let sr = self.sr;
        let bypassed = v[p::BYPASS] >= 0.5;
        if bypassed != self.was_bypassed {
            // engaging restarts the free clock (every trigger mode; gfx-killswitch's rule); synced to
            // the host, the clock and the pattern's position are the transport's (`tick_host`)
            if !bypassed {
                self.restart();
            }
            self.bypass_g.set_target(if bypassed { 0.0 } else { 1.0 });
            if self.virgin {
                // only silence so far: the bypass switches at once
                self.bypass_g.settle();
            }
            self.was_bypassed = bypassed;
        }
        self.structural();
        let frz = self.was_bypassed;
        let restart = v[p::RESTART] >= 0.5;
        if restart && !self.was_restart {
            self.restart();
        }
        self.was_restart = restart;
        let trigger = idx(v[p::TRIGGER], 5);
        let harmony = v[p::HARMONY] >= 0.5;
        let need_pick = matches!(trigger, trig::PICK | trig::NOTE | trig::PICK_ON_BEAT) || self.repick();
        let need_yin = harmony || trigger == trig::NOTE;
        let sens = v[p::SENS].clamp(0.0, 100.0) * 0.01;
        let floor_db = -30.0 - 30.0 * sens;
        let lim = 1000.0 / sr as f64;
        let edge_ms = if self.poly() { v[p::EDGE].max(POLY_EDGE_MS) } else { v[p::EDGE].clamp(0.5, 20.0) };
        let e_max = edge_ms as f64 * 0.001 * sr as f64;
        let xf_n = (PATH_XF_MS * 0.001 * sr) as f64;
        let prewrite = (POLY_PREWRITE_MS * 0.001 * sr) as f64;
        let tie_dip = (TIE_DIP_MS * 0.001 * sr) as f64;
        let hold = v[p::HOLD] >= 0.5;
        let lag = (PICK_LAG_MS * 0.001 * sr) as u64;
        let holdoff = (NOTE_HOLDOFF_MS * 0.001 * sr) as u64;
        let spb = self.transport.samples_per_beat(sr);
        let host_pos = if self.transport.playing { self.transport.pos_beats } else { None };
        for i in 0..n {
            self.now += 1;
            let now = self.now;
            // structural changes (engine, range, align): the output dips while the engine is rebuilt
            let ge = self.gate_eng.next();
            if ge == 0.0 && self.gate_eng.is_settled() {
                if self.pending_engine {
                    self.pending_engine = false;
                    self.apply_engine();
                    self.eng_hold = 2 * self.lambda.max((0.024 * sr) as usize);
                }
                if self.eng_hold > 0 {
                    self.eng_hold -= 1;
                } else {
                    self.gate_eng.set_target(1.0);
                }
            }
            let gs = 0.5 - 0.5 * (std::f32::consts::PI * ge).cos();
            // on the way to bypass the knobs hold (what moves lands on wake)
            let (mix, length, glide, rate, level, sp, pan) = if frz {
                (self.mix.value(), self.length.value(), self.glide.value(), self.rate.value(), self.level.value(), self.shift_p.value(), self.pan.value())
            } else {
                let (mix, length, glide, rate, level) = (self.mix.next(), self.length.next(), self.glide.next(), self.rate.next(), self.level.next());
                let sh = self.shift_e.next();
                self.shift_p.set_target(sh);
                (mix, length, glide, rate, level, self.shift_p.next(), self.pan.next())
            };
            let glide_s = glide as f64 * 0.001 * sr as f64;
            let lvl = 10f32.powf(level / 20.0);
            let sp = sp as f64;
            self.shift_out += (sp - self.shift_out).clamp(-lim, lim);
            let pan = pan * 0.01;
            let byp = self.bypass_g.next();
            let xm = if nch > 1 { 0.5 * (buffers[0][i] + buffers[1][i]) } else { buffers[0][i] };
            // detectors
            let mut picked = false;
            if need_pick {
                let env = self.pick.envelope(xm);
                if self.pick.detect(env, env > floor_db) {
                    picked = true;
                    self.picks += 1;
                    self.t0 = Some(now.saturating_sub(lag));
                    self.onset_at = Some(now + (ONSET_SEARCH_MS * 0.001 * sr) as u64);
                }
            }
            if self.onset_at == Some(now) {
                self.onset_at = None;
                self.refine_onset();
            }
            let mut note_restart = false;
            if need_yin {
                self.det_elapsed += 1;
                if self.det.push(xm) {
                    let hz = self.det.hz();
                    self.notes.update(hz);
                    if trigger == trig::NOTE {
                        if let Some(j) = self.jump.feed(hz, self.det.clarity(), self.det_elapsed, PitchJump::clarity_for(0.5)) {
                            let back = now.saturating_sub(j.lag as u64);
                            // the same-note hold-off: the jump a pick's own note causes is ignored
                            let own = matches!(self.last_pick_restart, Some(t) if back >= t.saturating_sub(lag) && back <= t + holdoff);
                            if !own {
                                note_restart = true;
                                self.t0 = Some(back);
                            }
                        }
                    }
                    self.det_elapsed = 0;
                }
                self.note_meter = self.notes.pitch_class().map_or(12.0, |c| c as f32);
            }
            // restarts and the clock
            let sync_beats = Sync::from_index(self.latched.sync).beats();
            let beat_sync = host_pos.is_some() && sync_beats.is_some() && matches!(trigger, trig::BEAT | trig::PICK_ON_BEAT);
            if beat_sync != self.beat_was {
                if beat_sync {
                    self.order.restart(0);
                    self.last_abs = i64::MIN;
                    self.skip_below = i64::MIN;
                } else {
                    self.restart();
                }
                self.beat_was = beat_sync;
            }
            let beat_loop = beat_sync && trigger == trig::BEAT;
            let mut pob = false;
            match trigger {
                trig::PICK | trig::NOTE => {
                    if picked || note_restart {
                        self.restart();
                        if picked {
                            self.last_pick_restart = Some(now);
                        }
                    }
                }
                trig::PICK_ON_BEAT => {
                    if picked {
                        if beat_sync {
                            pob = true;
                        } else {
                            self.restart();
                        }
                    }
                }
                _ => {}
            }
            let step_len = self.step_samples(rate);
            let tick = match (beat_sync, host_pos, sync_beats) {
                (true, Some(p0), Some(b)) => self.clock.tick_host(p0 + i as f64 / spb, b, 0.0),
                _ => self.clock.tick_free(step_len, 0.0),
            };
            let pos = locate(tick.steps_f, step_len, self.latched.swing);
            let mut event = None;
            if pob {
                // Pick on Beat: step 1 now, the boundaries stay on the grid; no sliver step (< ½ T)
                let remaining = pos.len - pos.t;
                let skip = remaining < 0.5 * step_len;
                let end_abs = pos.abs + 1 + skip as i64;
                let extra = if skip { step_len * if (pos.abs + 1) % 2 == 0 { 1.0 + self.latched.swing } else { 1.0 - self.latched.swing } } else { 0.0 };
                self.order.restart(end_abs - 1);
                self.skip_below = end_abs;
                self.last_abs = pos.abs;
                self.restarts += 1;
                event = Some(Pending { abs: end_abs - 1, remaining: remaining + extra, restart: true });
            } else if pos.abs != self.last_abs {
                self.last_abs = pos.abs;
                if pos.abs >= self.skip_below {
                    let restart_ev = std::mem::take(&mut self.fresh_restart);
                    event = Some(Pending { abs: pos.abs, remaining: pos.len - pos.t, restart: restart_ev });
                }
            }
            if let Some(ev) = event {
                let tied = !ev.restart && self.step.active && self.step.on && self.step.tie_out;
                let frozen_on = self.frozen && hold;
                if self.g_last > 1e-4 && !tied && !frozen_on {
                    if self.pending.is_none() {
                        self.dip_left = self.dip_n;
                        self.dip_from = self.g_last;
                    }
                    self.pending = Some(ev);
                } else {
                    self.pending = None;
                    self.start_step(ev, beat_loop, glide_s, length);
                }
            }
            if self.pending.is_some() && self.dip_left <= 0.0 {
                if let Some(mut ev) = self.pending.take() {
                    ev.remaining -= self.dip_n;
                    self.start_step(ev, beat_loop, glide_s, length);
                }
            }
            // hold: the sounding step is frozen, its gate opens; on release it closes before the next boundary
            if hold && !self.frozen && self.step.active {
                self.frozen = true;
            }
            if self.frozen {
                if hold {
                    self.hold_g = (self.hold_g + 1.0 / e_max.max(1.0)).min(1.0);
                } else {
                    let rem = (self.step.gl - self.step.gt).max(0.0);
                    self.hold_g = self.hold_g.min(rc(rem / e_max.max(1.0)));
                }
            }
            // pitch
            let pc = self.pc();
            {
                let frozen = self.frozen;
                let target = if harmony && self.step.active && !self.step.tie_in && !frozen { Some(self.interval_of(self.step.k, pc)) } else { None };
                let st = &mut self.step;
                if let Some(t) = target {
                    st.iv_target = t;
                }
                if st.glide_n > 0.0 {
                    st.glide_t += 1.0;
                    let f = (st.glide_t / st.glide_n).min(1.0);
                    st.iv = st.glide_from + (st.iv_target - st.glide_from) * f;
                    if f >= 1.0 {
                        st.glide_n = 0.0;
                    }
                } else if !frozen {
                    st.iv += (st.iv_target - st.iv).clamp(-lim, lim);
                }
            }
            let total = fold(self.step.iv + self.shift_out);
            let cur_shift = total != 0.0 || self.step.glide_n > 0.0;
            let rem = self.step.gl - self.step.gt;
            let next_k = self.order.next();
            let next_total = fold(self.interval_of(next_k, pc) + self.shift_out);
            let glides = glide_s >= 1.0 || self.latched.fig_glide > 0.0;
            let next_glides = self.step.tie_out && glides && next_total != total;
            let next_shift = next_total != 0.0 || (next_glides && total != 0.0);
            let xf_half = 0.5 * xf_n;
            let pw_target = if self.step.tie_out && rem <= xf_half { next_shift } else { cur_shift } as u8 as f64;
            self.pw += (pw_target - self.pw).clamp(-1.0 / xf_n, 1.0 / xf_n);
            if cur_shift {
                self.sh_st = total;
            } else if self.pw > 0.0 && pw_target == 0.0 {
                // the shifter fades out on its own interval
            } else if next_shift {
                self.sh_st = if next_glides { total } else { next_total };
            }
            if self.poly() && !self.step.tie_out && rem <= prewrite && next_shift && !next_glides {
                self.sh_st = next_total;
            }
            // Re-pick: the shifter's input tap changes λ before the boundary when the shifter is silent then
            let align = self.align;
            if self.repick() && !align && !self.step.tie_out && self.d_s_early.is_none() && rem <= self.lambda as f64 && rem > 0.0 {
                let o = length as f64 * 0.01 * self.step.gl;
                let silent = (!cur_shift && self.pw == 0.0) || self.step.gt >= o || !self.step.on;
                if silent && next_shift {
                    if let Some(t0) = self.t0 {
                        let age_b = (now + rem.ceil() as u64).saturating_sub(t0) as usize;
                        let age_b = age_b + self.pre_n;
                        if age_b >= self.lambda && age_b < self.hist_max {
                            let d = age_b - self.lambda;
                            self.d_s_early = Some(d);
                            self.step.d_s = d;
                        }
                    }
                }
            }
            // the gate
            let dip_out = self.step.tie_out && cur_shift && next_shift && !next_glides && next_total != total && self.step.glide_n == 0.0;
            let st = &self.step;
            let env = if !st.active || !st.on {
                0.0
            } else {
                let o = if st.tie_out { st.gl } else { length as f64 * 0.01 * st.gl };
                let e = e_max.min(0.45 * o);
                let rise = if st.tie_in {
                    if st.dip_in && st.gt < tie_dip {
                        rc(st.gt / tie_dip)
                    } else {
                        1.0
                    }
                } else {
                    let e = if st.repick_rise { e.min(self.pre_n as f64) } else { e };
                    if e <= 0.0 || st.gt >= e {
                        1.0
                    } else {
                        rc(st.gt / e)
                    }
                };
                let fall = if st.tie_out {
                    if dip_out {
                        rc(((st.gl - st.gt) / tie_dip).clamp(0.0, 1.0))
                    } else {
                        1.0
                    }
                } else if st.gt >= o {
                    0.0
                } else if e > 0.0 && st.gt > o - e {
                    rc((o - st.gt) / e)
                } else {
                    1.0
                };
                rise * fall
            };
            let mut g = if self.frozen { env + (1.0 - env) * self.hold_g } else { env } as f32;
            if self.pending.is_some() {
                self.dip_left -= 1.0;
                g = self.dip_from * rc((self.dip_left / self.dip_n).max(0.0)) as f32;
            }
            self.g_last = g;
            self.step.gt += 1.0;
            let g = g * self.step.accent;
            // the mix: equal power; a unison step's wet is the dry itself, so its gain is tan(θ / 2) · sin θ =
            // 1 − cos θ (§3.6): cos θ + that = 1, the loudness of a shifted step (cos² θ + sin² θ = 1)
            let th = mix * 0.01 * std::f32::consts::FRAC_PI_2;
            let (dg, sw) = (th.cos(), th.sin());
            let gu = 1.0 - dg;
            let pw = self.pw as f32;
            let (au, as_) = if self.sh_st == 0.0 { (1.0 - pw, pw) } else { ((pw * std::f32::consts::FRAC_PI_2).cos(), (pw * std::f32::consts::FRAC_PI_2).sin()) };
            let lam = if align { self.lambda } else { 0 };
            let (d_u, d_s) = (self.step.d_u, self.step.d_s);
            let ratio = (self.sh_st / 12.0).exp2() as f32;
            let fill_g = if self.wake_fill > 0 {
                self.wake_fill -= 1;
                if self.wake_fill >= self.wake_fade {
                    0.0
                } else {
                    rc(1.0 - self.wake_fill as f64 / self.wake_fade as f64) as f32
                }
            } else {
                1.0
            };
            for c in 0..nch {
                let x = buffers[c][i];
                self.hist[c].push(x);
                let dry = if lam == 0 { x } else { self.hist[c].tap(lam) };
                let u = if d_u + lam == 0 { x } else { self.hist[c].tap(d_u + lam) };
                let s_in = if d_s == 0 { x } else { self.hist[c].tap(d_s) };
                let mut s_out = if self.engine == 1 {
                    self.pv[c].set_ratio(0, ratio);
                    self.pv[c].process(s_in, 1)[0]
                } else {
                    self.mono[c].set_semitones(self.sh_st);
                    self.mono[c].process(s_in)
                };
                if self.wake_fill > 0 {
                    s_out *= fill_g;
                }
                let pg = if nch > 1 && pan > 0.0 {
                    let a = (self.step.side * pan + 1.0) * std::f32::consts::FRAC_PI_4;
                    std::f32::consts::SQRT_2 * if c == 0 { a.cos() } else { a.sin() }
                } else {
                    1.0
                };
                let wet = g * pg * (au * gu * u + as_ * sw * s_out);
                let y = lvl * (dg * dry + wet);
                buffers[c][i] = (dry + (y - dry) * byp) * gs;
            }
        }
        self.virgin = self.virgin && pk < QUIET;
        // ---- the bypass settled, no structural dip: from the settled sample the output is the dry
        // (dry + (y − dry) · 0, at unity), the input (delayed by λ with `align`) bit for bit: dormant from
        // the next block
        if self.was_bypassed && self.bypass_g.is_settled() && self.bypass_g.value() <= 0.0 && self.gate_eng.is_settled() && self.gate_eng.value() >= 1.0 && !self.pending_engine {
            self.dormant = true;
            self.step_meter = 0.0;
        }
    }

    /// From rest on the current settings: the smoothers, the detectors, the pattern (everything of
    /// `reset` but the history and the counters; the engine too unless `keep_engine`).
    fn rest(&mut self, keep_engine: bool) {
        let v = self.s.v;
        for (i, e) in [
            (p::MIX, &mut self.mix),
            (p::LENGTH, &mut self.length),
            (p::GLIDE, &mut self.glide),
            (p::RATE, &mut self.rate),
            (p::LEVEL, &mut self.level),
            (p::SHIFT, &mut self.shift_e),
        ] {
            e.settle(v[i].clamp(PARAMS[i].min, PARAMS[i].max));
        }
        self.shift_p.set_immediate(v[p::SHIFT].clamp(-24.0, 24.0));
        self.shift_out = v[p::SHIFT].clamp(-24.0, 24.0) as f64;
        self.pan.settle();
        self.was_bypassed = v[p::BYPASS] >= 0.5;
        self.bypass_g.set_immediate(if self.was_bypassed { 0.0 } else { 1.0 });
        self.was_restart = v[p::RESTART] >= 0.5;
        if !keep_engine {
            self.pending_engine = false;
            self.gate_eng.set_immediate(1.0);
            self.eng_hold = 0;
            self.apply_engine();
        }
        for m in self.mono.iter_mut() {
            m.reset();
        }
        for pv in self.pv.iter_mut() {
            pv.reset();
        }
        self.pick.reset();
        self.det.reset();
        self.det.set_range(YIN_FLOOR[self.range], F_MAX);
        self.notes.reset();
        self.jump.reset();
        self.det_elapsed = 0;
        self.order.reset(0x9e37_79b9_7f4a_7c15);
        self.latched = Latched::from(&v);
        self.step = Step::default();
        self.pending = None;
        self.dip_left = 0.0;
        self.g_last = 0.0;
        self.pw = 0.0;
        self.sh_st = 0.0;
        self.frozen = false;
        self.hold_g = 0.0;
        self.now = 0;
        self.t0 = None;
        self.last_pick_restart = None;
        self.step_meter = 0.0;
        self.note_meter = 12.0;
        self.beat_was = false;
        self.d_s_early = None;
        self.onset_at = None;
        let (r, k) = (self.restarts, self.picks);
        self.restart();
        (self.restarts, self.picks) = (r, k);
    }
}

impl Effect for Arp {
    fn params(&self) -> &'static [ParamInfo] {
        &PARAMS
    }

    fn prepare(&mut self, sample_rate: f32, _max_block: usize, channels: usize) {
        self.sr = sample_rate;
        self.nch = channels.clamp(1, MAX_CH);
        for e in [&mut self.mix, &mut self.length, &mut self.glide, &mut self.rate, &mut self.level, &mut self.shift_e] {
            e.prepare(sample_rate);
        }
        self.shift_p.prepare(sample_rate);
        self.pan.prepare(sample_rate);
        self.bypass_g.prepare(sample_rate);
        self.gate_eng.prepare(sample_rate);
        for m in self.mono.iter_mut() {
            m.allocate(sample_rate, CENTRE_MS[1], SEARCH_MS[1]);
        }
        for pv in self.pv.iter_mut() {
            pv.prepare(sample_rate);
        }
        self.hist_max = (HISTORY_S * sample_rate) as usize;
        let lam_max = engine_latency(0, 1, sample_rate).max(engine_latency(1, 0, sample_rate));
        for h in self.hist.iter_mut() {
            h.prepare(self.hist_max + lam_max + 16);
        }
        self.pick.prepare(sample_rate);
        self.det.prepare_range(sample_rate, YIN_FLOOR[1], F_MAX, true);
        self.jump.prepare(sample_rate);
        self.dip_n = (RESTART_DIP_MS * 0.001 * sample_rate).max(1.0) as f64;
        self.pre_n = (REPICK_PRE_MS * 0.001 * sample_rate).round() as usize;
        self.apply_engine();
    }

    fn reset(&mut self) {
        self.from_rest(false);
        for h in self.hist.iter_mut() {
            h.reset();
        }
        self.restarts = 0;
        self.picks = 0;
        self.virgin = true;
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
            "note" => Some(self.note_meter),
            _ => None,
        }
    }

    fn latency(&self) -> usize {
        self.latency_samples()
    }

    fn process(&mut self, buffers: &mut [&mut [f32]]) {
        self.process_block(buffers);
    }
}

#[cfg(test)]
mod tests;
