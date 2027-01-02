// SPDX-License-Identifier: GPL-3.0-or-later
//! The control side chain (README §2.2): everything read from the DI, before any processing, so no
//! stage hears its own effect. Run once per sample, shared by both voices of a model crossfade.
//!
//! - Levels: gfx-dsp `onset::Level` (note, phrase) on the full band, floor = `floor`.
//! - Picks: `onset::Pick` on an external level, |HP₂₅₀(x)| through a sliding maximum over W (one period
//!   of the lowest note) in dB; above the floor = note level over max(`floor`, phrase − 36 dB).
//! - Legato: `onset::Flux` (new energy; on trial, [`USE_FLUX`]) and YIN (gfx-dsp `detect`, decimated to
//!   ≈ 6 kHz by this crate's two 1.2 kHz low-passes, hop 32) through `onset::PitchJump::feed` with its
//!   times scaled to the bass window (`set_times`). `legato` 0 = off.
//! - f0 for the growl: the last confident reading (voiced, clarity ≥ 0.85), held, glided in log
//!   frequency by a 20 ms one-pole; 110 Hz before the first and after 2 s without one.
//! - Events: a pick or a legato note, its strength s = clamp((L_peak − L_phrase + 12) / 12, 0.25, 1),
//!   L_peak the note level's maximum over the 10 ms after a pick.
//! - The attack share (gfx-dsp `transient`), the band detectors of the note shaper (a 4-band LR8 tree
//!   on the DI: its bands' sum is also the dry's all-pass twin, README §2.9), and the slap burst (§2.8).

use gfx_dsp::crossover::{Order, Tree};
use gfx_dsp::detect::PitchDetector;
use gfx_dsp::envelope::SlidingMax;
use gfx_dsp::noise::White;
use gfx_dsp::onset::{Flux, Level, Pick, PickSettings, PitchJump};
use gfx_dsp::svf::{Svf, SvfMode};
use gfx_dsp::transient;

/// Flux (detector B) re-arms legato notes it hears as new energy (README §2.2, on trial at gate 1).
/// On by default until the annotated takes decide (README "As coded").
pub const USE_FLUX: bool = true;
/// The shaper's crossovers (Hz, README §2.6).
pub const XOVER: [f32; 3] = [150.0, 500.0, 1600.0];
/// The law's period (samples).
pub const LAW_N: u64 = 8;
/// YIN: the analysis rate (Hz), its hop (decimated samples), its upper bound (Hz).
pub const YIN_RATE: f32 = 6000.0;
pub const YIN_HOP: usize = 32;
pub const YIN_F_HI: f32 = 500.0;
/// A reading is confident at this clarity (README §2.2).
pub const CONFIDENT: f32 = 0.85;
/// f0 before any confident reading, and after [`F0_FORGET_S`] without one (Hz).
pub const F_REF: f64 = 110.0;
pub const F0_FORGET_S: f64 = 2.0;
pub const F0_GLIDE_S: f64 = 0.020;
/// Picks: the level window under the phrase (dB), the refractory time (ms).
pub const PICK_WINDOW_DB: f32 = 36.0;
pub const PICK_REFRACTORY_MS: f32 = 40.0;
/// A legato event is ignored this long after a pick or another legato event (ms): one note, one event.
pub const LEGATO_HOLDOFF_MS: f32 = 60.0;
/// The re-pluck detector (a deviation from the design, README "As coded"): a note plucked again at its
/// own level after the player's damping gap has no rise over its recent maximum for `onset::Pick` to
/// see (W bridges the gap). The short level (|x|'s maximum over 1 ms) is compared with itself one, two
/// and three periods earlier (the period of the held confident f0): a dip [`GAP_DEPTH_DB`] under the
/// loudest of those for [`GAP_MIN_S`], recovered to within [`GAP_RECOVER_DB`] of it within W +
/// [`GAP_MAX_S`], is a pick. Compared at the same phase of the waveform, a low note's own deep troughs
/// (30 dB within a period on golem's finger DI at E1) are not dips. Off until a confident f0.
pub const GAP_DEPTH_DB: f32 = 20.0;
pub const GAP_RECOVER_DB: f32 = 6.0;
pub const GAP_MAX_S: f64 = 0.015;
pub const GAP_WINDOW_S: f32 = 0.001;
pub const GAP_MIN_S: f64 = 0.0025;
/// `low_note`'s minimum (Hz, PARAMS).
pub const LOW_NOTE_MIN: f32 = 20.0;
/// No re-pluck within this of any pick (s): a plucked note's first tens of ms swing deep (the string
/// leaving the finger), measured on golem's DIs; sixteenths at 140 BPM are 107 ms apart.
pub const GAP_REFRACTORY_S: f64 = 0.090;
/// The attack detector's settings (gfx-dsp `transient`): E_s's attack time (ms) and sensitivity.
pub const ATT_TIME_MS: f32 = 40.0;
pub const ATT_SENS: f32 = 0.9;
/// The window over which the band rule takes its minimum (s).
pub const BAND_MIN_S: f64 = 0.030;
/// The band detectors' release smoothing (s).
pub const BAND_RELEASE_S: f64 = 0.040;
/// Strength: the window after a pick over which L_peak is taken (s).
pub const PEAK_WINDOW_S: f64 = 0.010;

/// An event's kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Pick,
    Legato,
}

/// The analysis window W (s): one period of the lowest note, clamped 15 – 45 ms (README §2.6).
pub fn window_s(low_note: f32) -> f32 {
    (1.2 / low_note.max(1.0)).clamp(0.015, 0.045)
}

/// YIN's lowest frequency: 0.9 × `low_note`.
pub fn f_min(low_note: f32) -> f32 {
    0.9 * low_note
}

/// `PitchJump`'s times for a bass window (README §2.2): 40 + 1500 / f_min, 30 + 1500 / f_min ms.
pub fn jump_times(low_note: f32) -> (f32, f32) {
    let f = f_min(low_note);
    (40.0 + 1500.0 / f, 30.0 + 1500.0 / f)
}

#[inline]
fn db_of(x: f64) -> f32 {
    (20.0 * x.max(1e-9).log10()) as f32
}

/// The slap burst (README §2.8): seeded white noise under a 0.3 ms attack / 3 ms decay envelope,
/// band-passed at 2.2 kHz (Q 1.2), plus a ring at 1.1 kHz (Q 8).
#[derive(Clone, Debug)]
struct Slap {
    noise: White,
    bp: Svf,
    ring: Svf,
    env: f64,
    att: f64,
    dec: f64,
    rising: bool,
    amp: f64,
    left: u32,
    run_n: u32,
}

impl Default for Slap {
    fn default() -> Self {
        Self { noise: White::new(0x51a9_b0c3), bp: Svf::new(), ring: Svf::new(), env: 0.0, att: 0.0, dec: 0.0, rising: false, amp: 0.0, left: 0, run_n: 0 }
    }
}

/// The slap's level normalisation: its burst peaks near 1 before `amp` (measured, tests).
pub const SLAP_NORM: f64 = 3.0;
/// The slap's peak re the phrase level at full strength (README §2.8: −12 dB).
pub const SLAP_REL: f64 = 0.251_188_643_150_958;

impl Slap {
    fn prepare(&mut self, sr: f32) {
        self.bp.set(SvfMode::BandPass, 2200.0, 1.2, 0.0, sr);
        self.ring.set(SvfMode::BandPass, 1100.0, 8.0, 0.0, sr);
        self.att = 1.0 / (0.0003 * sr as f64);
        self.dec = (-1.0 / (0.003 * sr as f64)).exp();
        self.run_n = (0.040 * sr) as u32;
        self.reset();
    }

    fn reset(&mut self) {
        self.noise.reset();
        self.bp.reset();
        self.ring.reset();
        self.env = 0.0;
        self.rising = false;
        self.left = 0;
    }

    fn fire(&mut self, amp: f64) {
        if amp <= 0.0 {
            return;
        }
        self.amp = amp;
        self.rising = true;
        self.left = self.run_n;
    }

    #[inline]
    fn next(&mut self) -> f64 {
        if self.left == 0 {
            return 0.0;
        }
        self.left -= 1;
        if self.rising {
            self.env += self.att;
            if self.env >= 1.0 {
                self.env = 1.0;
                self.rising = false;
            }
        } else {
            self.env *= self.dec;
        }
        let n = self.noise.next() * self.env as f32;
        let y = self.bp.process(n) as f64 + 0.7 * self.ring.process(n) as f64;
        if self.left == 0 {
            self.bp.reset();
            self.ring.reset();
            self.env = 0.0;
        }
        y * self.amp * SLAP_NORM
    }
}

#[derive(Clone)]
pub struct Control {
    sr: f32,
    // levels
    level: Level,
    pub note_db: f32,
    pub phrase_db: f32,
    // picks
    hp: Svf,
    smax: SlidingMax,
    pick: Pick,
    gap_pk: SlidingMax,
    gap_armed: bool,
    gap_t: u32,
    gap_n: u32,
    gap_low: u32,
    gap_low_n: u32,
    gap_hist: Vec<f32>,
    gap_w: usize,
    gap_ref: f32,
    /// The held confident f0's period (samples), 0 without one.
    gap_period: usize,
    pick_block: u32,
    gap_block: u32,
    pub gap_picks: u64,
    // legato
    flux: Flux,
    lp: [Svf; 2],
    dec: usize,
    dec_phase: usize,
    yin: PitchDetector,
    jump: PitchJump,
    holdoff: u32,
    holdoff_n: u32,
    // attack
    trans: transient::Detector,
    pub att_share: f64,
    // band detectors (and the dry's twin)
    tree: Tree,
    bands: [f64; 4],
    band_pk: [SlidingMax; 4],
    band_env: [f64; 4],
    band_rel: f64,
    band_min: [SlidingMax; 4],
    /// the bands' levels (dB) and their rise over their 30 ms minimum (dB), at the last law tick
    pub e_db: [f32; 4],
    pub delta_db: [f32; 4],
    // settings
    pub floor: f32,
    pub sens: f32,
    pub legato: f32,
    pub low_note: f32,
    // events
    /// the event of this sample, if any
    pub event: Option<Kind>,
    /// the strongest event since the last law tick (a pick wins)
    pub pending: Option<Kind>,
    /// samples since the last event (u64::MAX before any)
    pub since: u64,
    /// the last event's strength (0 before any)
    pub s: f32,
    peak_left: u32,
    peak_n: u32,
    pub picks: u64,
    pub legatos: u64,
    /// diagnostics: which detector made the last legato event (false = YIN, true = Flux)
    pub last_legato_flux: bool,
    pub flux_events: u64,
    /// Flux on (default [`USE_FLUX`]); the bench turns it off to count what Flux adds.
    pub use_flux: bool,
    pub jump_events: u64,
    // f0
    lf0: f64,
    lf0_target: f64,
    since_conf: u64,
    forget_n: u64,
    f0_k16: f64,
    pub yin_hz: Option<f32>,
    pub yin_clarity: f32,
    // slap
    slap: Slap,
    pub slap_amount: f32,
    /// Samples left in which the detectors run but their events are swallowed and the attack share
    /// reads 0 (leaving the dormant bypass on a note already sounding: it is not a new pick).
    pub mute: u32,
}

impl Default for Control {
    fn default() -> Self {
        Self {
            sr: 48000.0,
            level: Level::default(),
            note_db: -120.0,
            phrase_db: -120.0,
            hp: Svf::new(),
            smax: SlidingMax::default(),
            pick: Pick::default(),
            gap_pk: SlidingMax::default(),
            gap_armed: false,
            gap_t: 0,
            gap_n: 0,
            gap_low: 0,
            gap_low_n: 0,
            gap_hist: Vec::new(),
            gap_w: 0,
            gap_ref: 0.0,
            gap_period: 0,
            pick_block: 0,
            gap_block: 0,
            gap_picks: 0,
            flux: Flux::default(),
            lp: [Svf::new(), Svf::new()],
            dec: 8,
            dec_phase: 0,
            yin: PitchDetector::default(),
            jump: PitchJump::default(),
            holdoff: 0,
            holdoff_n: 0,
            trans: transient::Detector::default(),
            att_share: 0.0,
            tree: Tree::new(Order::Lr8, 4),
            bands: [0.0; 4],
            band_pk: Default::default(),
            band_env: [0.0; 4],
            band_rel: 0.0,
            band_min: Default::default(),
            e_db: [-120.0; 4],
            delta_db: [0.0; 4],
            floor: -70.0,
            sens: 50.0,
            legato: 50.0,
            low_note: 41.2,
            event: None,
            pending: None,
            since: u64::MAX,
            s: 0.0,
            peak_left: 0,
            peak_n: 0,
            picks: 0,
            legatos: 0,
            last_legato_flux: false,
            flux_events: 0,
            use_flux: USE_FLUX,
            jump_events: 0,
            lf0: F_REF.log2(),
            lf0_target: F_REF.log2(),
            since_conf: u64::MAX,
            forget_n: 0,
            f0_k16: 0.0,
            yin_hz: None,
            yin_clarity: 0.0,
            slap: Slap::default(),
            slap_amount: 0.0,
            mute: 0,
        }
    }
}

impl Control {
    pub fn prepare(&mut self, sr: f32) {
        self.sr = sr;
        self.level.prepare(sr);
        self.hp.set(SvfMode::HighPass, 250.0, std::f32::consts::FRAC_1_SQRT_2, 0.0, sr);
        self.smax.prepare((0.046 * sr).ceil() as usize + 1);
        self.pick.prepare(sr);
        let g = (GAP_WINDOW_S * sr).round().max(1.0) as usize;
        self.gap_pk.prepare(g + 1);
        self.gap_pk.set_window(g);
        self.gap_low_n = (GAP_MIN_S * sr as f64) as u32;
        // three periods of the lowest `low_note`'s f_min, at any setting (no allocation later)
        self.gap_hist = vec![-200.0; (3.0 * sr / f_min(LOW_NOTE_MIN)) as usize + 2];
        self.flux.prepare(sr);
        for f in self.lp.iter_mut() {
            f.set(SvfMode::LowPass, 1200.0, std::f32::consts::FRAC_1_SQRT_2, 0.0, sr);
        }
        self.dec = (sr / YIN_RATE).round().max(1.0) as usize;
        let rate = sr / self.dec as f32;
        // allocated for the lowest `low_note` (20 Hz), narrowed by set_range
        self.yin.prepare_decimated(rate, f_min(20.0), YIN_F_HI, true);
        self.yin.set_hop(YIN_HOP);
        self.jump.prepare(sr);
        self.holdoff_n = (LEGATO_HOLDOFF_MS * 0.001 * sr) as u32;
        self.trans.prepare(sr);
        self.tree.prepare(sr, 0.0);
        for (k, f) in XOVER.iter().enumerate() {
            self.tree.set_freq_now(k, *f);
        }
        let tick_rate = sr as f64 / LAW_N as f64;
        for b in 0..4 {
            self.band_pk[b].prepare((0.046 * sr).ceil() as usize + 1);
            self.band_min[b].prepare((BAND_MIN_S * tick_rate).ceil() as usize + 2);
            self.band_min[b].set_window((BAND_MIN_S * tick_rate).round().max(1.0) as usize);
        }
        self.band_rel = (-1.0 / (BAND_RELEASE_S * sr as f64)).exp();
        self.peak_n = (PEAK_WINDOW_S * sr as f64) as u32;
        self.forget_n = (F0_FORGET_S * sr as f64) as u64;
        self.f0_k16 = (-16.0 / (F0_GLIDE_S * sr as f64)).exp();
        self.slap.prepare(sr);
        self.apply_settings();
        self.reset();
    }

    /// `low_note`, `floor`, `sens`, `legato` into the detectors (no allocation).
    pub fn apply_settings(&mut self) {
        let sr = self.sr;
        let w = window_s(self.low_note);
        let n = (w * sr).round().max(1.0) as usize;
        self.smax.set_window(n);
        self.gap_n = ((w as f64 + GAP_MAX_S) * sr as f64) as u32;
        for b in 0..4 {
            self.band_pk[b].set_window(n);
        }
        self.pick.set(PickSettings {
            rise_db: Pick::rise_for(self.sens / 100.0),
            slope_ms: 3.0,
            hold_ms: (1000.0 / self.low_note.max(1.0)).min(Pick::MAX_HOLD_MS),
            refractory_ms: PICK_REFRACTORY_MS,
        });
        self.yin.set_range(f_min(self.low_note), YIN_F_HI);
        self.yin.set_floor(self.floor);
        let (c, s) = jump_times(self.low_note);
        self.jump.set_times(c, s);
        self.trans.set(&transient::Settings { att_time_ms: ATT_TIME_MS, sus_time_ms: 300.0, sens: ATT_SENS, thresh_db: self.floor });
    }

    pub fn reset(&mut self) {
        self.mute = 0;
        self.level.reset();
        self.note_db = -120.0;
        self.phrase_db = -120.0;
        self.hp.reset();
        self.smax.reset();
        self.pick.reset();
        self.gap_pk.reset();
        self.gap_armed = false;
        self.gap_t = 0;
        self.gap_low = 0;
        self.gap_hist.iter_mut().for_each(|v| *v = -200.0);
        self.gap_w = 0;
        self.gap_ref = 0.0;
        self.gap_period = 0;
        self.pick_block = 0;
        self.gap_block = 0;
        self.gap_picks = 0;
        self.flux.reset();
        for f in self.lp.iter_mut() {
            f.reset();
        }
        self.dec_phase = 0;
        self.yin.reset();
        self.jump.reset();
        self.holdoff = 0;
        self.trans.reset();
        self.att_share = 0.0;
        self.tree.reset();
        self.bands = [0.0; 4];
        for b in 0..4 {
            self.band_pk[b].reset();
            self.band_min[b].reset();
        }
        self.band_env = [0.0; 4];
        self.e_db = [-120.0; 4];
        self.delta_db = [0.0; 4];
        self.event = None;
        self.pending = None;
        self.since = u64::MAX;
        self.s = 0.0;
        self.peak_left = 0;
        self.picks = 0;
        self.legatos = 0;
        self.flux_events = 0;
        self.jump_events = 0;
        self.lf0 = F_REF.log2();
        self.lf0_target = F_REF.log2();
        self.since_conf = u64::MAX;
        self.yin_hz = None;
        self.yin_clarity = 0.0;
        self.slap.reset();
    }

    fn strength(&self) -> f32 {
        ((self.note_db - self.phrase_db + 12.0) / 12.0).clamp(0.25, 1.0)
    }

    /// One DI sample: detectors, events, the slap's sample (returned with the dry twin).
    /// Returns (twin, slap).
    #[inline]
    pub fn sample(&mut self, x: f32) -> (f64, f64) {
        self.event = None;
        // levels
        self.note_db = self.level.next(x, self.floor);
        self.phrase_db = self.level.phrase_db();
        let above = self.note_db > self.level.floor_db(PICK_WINDOW_DB, self.floor);
        // picks: |HP250| through the sliding maximum
        let h = self.hp.process(x);
        let pk = self.smax.next(h);
        let env_db = db_of(pk as f64);
        let mut picked = self.pick.detect(env_db, above);
        // the re-pluck detector: a deep, short dip of the short level, recovered
        let sl = db_of(self.gap_pk.next(x) as f64);
        let hn = self.gap_hist.len();
        let t = self.gap_period;
        let reference = if t > 0 { (1..=3).filter(|k| k * t < hn).map(|k| self.gap_hist[(self.gap_w + hn - k * t) % hn]).fold(-200.0f32, f32::max) } else { -200.0 };
        if hn > 0 {
            self.gap_hist[self.gap_w] = sl;
            self.gap_w = (self.gap_w + 1) % hn;
        }
        self.pick_block = self.pick_block.saturating_sub(1);
        self.gap_block = self.gap_block.saturating_sub(1);
        if picked && self.pick_block > 0 {
            picked = false;
        }
        if self.gap_armed {
            self.gap_t += 1;
            if sl > self.gap_ref - GAP_RECOVER_DB {
                self.gap_armed = false;
                if self.gap_block == 0 && !picked && self.note_db > self.floor {
                    picked = true;
                    self.gap_picks += 1;
                }
            } else if self.gap_t > self.gap_n {
                self.gap_armed = false;
            }
        } else if above && reference > -200.0 && sl < reference - GAP_DEPTH_DB {
            self.gap_low += 1;
            self.gap_ref = if self.gap_low == 1 { reference } else { self.gap_ref.max(reference) };
            if self.gap_low >= self.gap_low_n {
                self.gap_armed = true;
                self.gap_t = 0;
                self.gap_low = 0;
            }
        } else {
            self.gap_low = 0;
        }
        if picked {
            self.pick_block = (PICK_REFRACTORY_MS * 0.001 * self.sr) as u32;
            self.gap_block = (GAP_REFRACTORY_S * self.sr as f64) as u32;
            self.gap_armed = false;
        }
        // the attack share
        self.att_share = self.trans.next(pk).share_att;
        // legato: Flux and YIN
        let leg_on = self.legato > 0.0;
        let mut flux = false;
        if self.use_flux {
            flux = self.flux.next(x, self.phrase_db, Flux::delta_for(self.legato / 100.0)) && above;
        }
        let a = self.lp[0].process(x);
        let y = self.lp[1].process(a);
        self.dec_phase += 1;
        let mut jumped = false;
        if self.dec_phase >= self.dec {
            self.dec_phase = 0;
            if self.yin.push_decimated(y) {
                let hz = self.yin.hz();
                let c = self.yin.clarity();
                self.yin_hz = hz;
                self.yin_clarity = c;
                if let Some(f) = hz {
                    if c >= CONFIDENT {
                        self.lf0_target = (f as f64).log2();
                        self.since_conf = 0;
                        self.gap_period = (self.sr / f).round() as usize;
                    }
                }
                let j = self.jump.feed(hz, c, (self.dec * YIN_HOP) as u64, PitchJump::clarity_for(self.legato / 100.0));
                jumped = j.is_some();
            }
        }
        if self.since_conf != u64::MAX {
            self.since_conf += 1;
            if self.since_conf > self.forget_n {
                self.lf0_target = F_REF.log2();
                self.since_conf = u64::MAX;
                self.gap_period = 0;
            }
        }
        if self.mute > 0 {
            // the note was already sounding: what the restarted detectors take for its onset is none
            self.mute -= 1;
            self.att_share = 0.0;
            picked = false;
            jumped = false;
            flux = false;
        }
        // events
        self.holdoff = self.holdoff.saturating_sub(1);
        if picked {
            self.event = Some(Kind::Pick);
            self.s = self.strength();
            self.peak_left = self.peak_n;
            self.holdoff = self.holdoff_n;
            self.picks += 1;
        } else if leg_on && (jumped || flux) && self.holdoff == 0 && above {
            self.event = Some(Kind::Legato);
            self.s = self.strength();
            self.peak_left = 0;
            self.holdoff = self.holdoff_n;
            self.legatos += 1;
            self.last_legato_flux = !jumped;
            if jumped {
                self.jump_events += 1;
            } else {
                self.flux_events += 1;
            }
        }
        if self.event.is_some() {
            self.since = 0;
            if self.event == Some(Kind::Pick) || self.pending.is_none() {
                self.pending = self.event;
            }
            if self.event == Some(Kind::Pick) {
                // the amount is read at the event; the strength and the phrase level are read live
                // through the burst (both still rise in the first ms of the note)
                self.slap.fire(self.slap_amount as f64 / 100.0);
            }
        } else {
            // u64::MAX = no event since reset, kept
            self.since = self.since.saturating_add(1);
        }
        if self.peak_left > 0 {
            self.peak_left -= 1;
            self.s = self.s.max(self.strength());
        }
        // band detectors: the tree's bands (their sum is the dry's twin)
        self.tree.process(x as f64, &mut self.bands);
        let mut twin = 0.0;
        for b in 0..4 {
            let v = self.bands[b];
            twin += v;
            let p = self.band_pk[b].next(v as f32) as f64;
            self.band_env[b] = if p >= self.band_env[b] { p } else { p + (self.band_env[b] - p) * self.band_rel };
        }
        let sl = self.slap.next();
        let sl = if sl != 0.0 { sl * self.s as f64 * SLAP_REL * 10f64.powf(self.phrase_db as f64 / 20.0) } else { 0.0 };
        (twin, sl)
    }

    /// The law tick (every [`LAW_N`] samples): the bands' levels and rises; returns and clears the
    /// pending event.
    pub fn law_tick(&mut self) -> Option<Kind> {
        for b in 0..4 {
            let e = db_of(self.band_env[b]);
            self.e_db[b] = e;
            // the minimum over 30 ms as a maximum of (200 − e)
            let m = 200.0 - self.band_min[b].next(200.0 - e);
            self.delta_db[b] = e - m;
        }
        self.pending.take()
    }

    /// The growl's tick (every 16 samples): the glided f0 (Hz).
    pub fn f0_tick(&mut self) -> f64 {
        self.lf0 = self.lf0_target + (self.lf0 - self.lf0_target) * self.f0_k16;
        self.lf0.exp2()
    }

    pub fn f0(&self) -> f64 {
        self.lf0.exp2()
    }

    pub fn sample_rate(&self) -> f32 {
        self.sr
    }
}
