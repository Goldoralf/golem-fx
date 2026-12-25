// SPDX-License-Identifier: GPL-3.0-or-later
//! The policy (README §2.4): what a suspect becomes, and the life of a Live notch.
//!
//! - **Speech**: a suspect gets a confirmed −6 dB notch at once, deepened by 3 dB every 32 ms while its
//!   peak still grows or stays 20 dB over the floor, down to `depth`.
//! - **Music**: a **trial** −6 dB notch for 6 frames, read on the bins at the notch (the first two
//!   frames left out). Falls fast (≤ −100 dB / s): confirmed. Still grows (≥ +37.5 dB / s), or a *loud
//!   and steady* suspect that stays flat: −12, then −18 dB, tested again. Responds, but less (s1 ≤ s0 −
//!   25 dB / s): **provisional**, held 2 s then the **release test** (−3 dB every 250 ms; regrowth ≥
//!   18.75 dB / s confirms it at its depth; down to 0 dB with no regrowth: gone, ±1/12 octave barred
//!   2 s). Otherwise rejected (barred 0.5 s). A floor that fell ≥ 6 dB during a test rejects.
//! - **Learn**: Speech without the comb, the ladder from −3 dB, all six slots, marked *learning*; when
//!   `learn` goes off they turn **sticky** (no lift, no round robin) until golem copies them into the
//!   Fixed bank or `clear`.
//! - **Lift**: a confirmed notch without a re-trigger for `lift` s runs the release test.
//! - **Round robin**: a new confirmed notch replaces the oldest non-sticky confirmed one; trials and
//!   provisionals never evict, they wait (a seventh, hidden slot holds one trial while the six are full).
//! - **Overrun**: a line over −12 dBFS for 250 ms, steady and not falling, gets −12 dB at once (−18 dB if
//!   not fallen 6 frames later), any content, no trial; then provisional. `state` 5 while it lasts, while
//!   every slot is busy and a suspect still grows, and 2 s after.
//! - **Notch hopping**: a new suspect within 1.5 × width of a notch recentres it (log mean) and widens
//!   it × 1.5 (cap 240 ¢); its own howl drifting by more than width / 4 recentres it.
//!
//! Every timer runs on the policy clock, which stops while bypassed.

use crate::detect::{slope_by, Grid, Suspect};

pub const SLOTS: usize = 6;
/// Visible slots + the hidden trial slot.
pub const ALL: usize = SLOTS + 1;
const RH: usize = 64;

/// The trial's length (frames) and the frames left out at its start: the window (64 ms, centred 32 ms
/// back) and the loop's delay must pass before the mic shows the cut (As coded: the body's 6 / 2 read
/// the frames before the notch).
pub const TRIAL_FRAMES: usize = 12;
pub const TRIAL_SKIP: f64 = 5.5;
pub const FALL_FAST: f32 = -100.0;
pub const STILL_GROWS: f32 = 37.5;
pub const RESPONDS: f32 = 25.0;
pub const REGROW: f32 = 18.75;
/// Candidate A: the co-partial slope over the notch's own, same sign, above which the change is the source's.
pub const CO_SHARE: f32 = 0.5;
/// Frames skipped after a release step before its slope is read: the whole window (N / hop = 8), so a
/// source's level coming back by the step is not read as a regrowth.
pub const REL_SKIP: f64 = 8.5;
pub const DEEPEN_EVERY: f64 = 0.032;
pub const PROV_HOLD: f64 = 2.0;
pub const REL_STEP: f64 = 0.25;
pub const BAR_REJECT: f64 = 0.5;
pub const BAR_GONE: f64 = 2.0;
pub const CAUGHT_S: f64 = 2.0;
pub const OVERRUN_S: f64 = 2.0;
pub const W_MAX: f32 = 240.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Kind {
    #[default]
    Free = 0,
    Trial = 1,
    Prov = 2,
    Confirmed = 3,
    Sticky = 4,
}

#[derive(Clone, Copy, Debug)]
pub struct Slot {
    /// unique per notch (the audio section follows it); 0 = none
    pub uid: u32,
    pub kind: Kind,
    pub learning: bool,
    pub hz: f32,
    pub cut: f32,
    pub w: f32,
    pub grid: usize,
    /// the track it came from (index, birth time), for drift vs hop
    pub track: (usize, f64),
    pub stage_t: f64,
    pub s0: f32,
    pub floor0: f32,
    pub loud: bool,
    pub ladder: u8,
    pub hold_depth: f32,
    /// prov: when entered; confirmed: the last trigger (lift)
    pub since: f64,
    pub releasing: bool,
    pub step_t: f64,
    pub last_deepen: f64,
    /// confirmation time (round robin: oldest first)
    pub set_t: f64,
    pub hot: bool,
    pub hot_t: f64,
    pub hot_r: f32,
    rt: [f64; RH],
    rr: [f32; RH],
    rf: [f32; RH],
    rc: [f32; RH],
    rn: usize,
    rhead: usize,
}

impl Default for Slot {
    fn default() -> Self {
        Self {
            uid: 0,
            kind: Kind::Free,
            learning: false,
            hz: 0.0,
            cut: 0.0,
            w: 60.0,
            grid: 0,
            track: (usize::MAX, 0.0),
            stage_t: 0.0,
            s0: 0.0,
            floor0: 0.0,
            loud: false,
            ladder: 0,
            hold_depth: 0.0,
            since: 0.0,
            releasing: false,
            step_t: 0.0,
            last_deepen: 0.0,
            set_t: 0.0,
            hot: false,
            hot_t: 0.0,
            hot_r: 0.0,
            rt: [0.0; RH],
            rr: [0.0; RH],
            rf: [0.0; RH],
            rc: [0.0; RH],
            rn: 0,
            rhead: 0,
        }
    }
}

impl Slot {
    fn push(&mut self, t: f64, r: f32, fl: f32, co: f32) {
        self.rt[self.rhead] = t;
        self.rr[self.rhead] = r;
        self.rf[self.rhead] = fl;
        self.rc[self.rhead] = co;
        self.rhead = (self.rhead + 1) % RH;
        self.rn = (self.rn + 1).min(RH);
    }
    #[inline]
    fn ri(&self, j: usize) -> usize {
        (self.rhead + RH - 1 - j) % RH
    }
    /// Readings taken after `t0` (s), oldest first: their slope (dB / s), count, lowest floor.
    fn since_stats(&self, t0: f64) -> (f32, usize, f32) {
        let mut m = 0;
        while m < self.rn && self.rt[self.ri(m)] > t0 {
            m += 1;
        }
        let mut fmin = f32::MAX;
        for j in 0..m {
            fmin = fmin.min(self.rf[self.ri(j)]);
        }
        let s = slope_by(m, |j| {
            let i = self.ri(m - 1 - j);
            (self.rt[i], self.rr[i])
        });
        (s, m, fmin)
    }
    /// Readings after `t0`: the slope of the notch's absolute level (R + floor) and of the co-partial
    /// level (dB / s).
    fn since_abs_co(&self, t0: f64) -> (f32, f32) {
        let mut m = 0;
        while m < self.rn && self.rt[self.ri(m)] > t0 {
            m += 1;
        }
        let a = slope_by(m, |j| {
            let i = self.ri(m - 1 - j);
            (self.rt[i], self.rr[i] + self.rf[i])
        });
        let c = slope_by(m, |j| {
            let i = self.ri(m - 1 - j);
            (self.rt[i], self.rc[i])
        });
        (a, c)
    }
    fn last_r(&self) -> Option<f32> {
        (self.rn > 0).then(|| self.rr[self.ri(0)])
    }
    fn slope_last(&self, m: usize) -> f32 {
        let m = m.min(self.rn);
        slope_by(m, |j| {
            let i = self.ri(m - 1 - j);
            (self.rt[i], self.rr[i])
        })
    }
    pub fn busy(&self) -> bool {
        self.kind != Kind::Free
    }
}

/// The settings the policy reads (from the parameters).
#[derive(Clone, Copy, Debug)]
pub struct PolCfg {
    pub speech: bool,
    pub learn: bool,
    pub depth: f32,
    pub width: f32,
    pub lift: f32,
    pub live_count: usize,
}

/// Counters for the bench (README §8.1) and the tests.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub trials: u64,
    pub confirms_fast: u64,
    pub provisionals: u64,
    pub confirms_regrow: u64,
    pub rejects: u64,
    /// trials rejected / regrowths ignored by the co-partial control (candidate A)
    pub co_vetoes: u64,
    pub ladders: u64,
    pub speech_sets: u64,
    pub learn_sets: u64,
    pub overruns: u64,
    pub evictions: u64,
    pub hops: u64,
    pub lifts: u64,
    pub gone: u64,
    /// seconds under a trial, a provisional, a confirmed notch (summed over slots)
    pub trial_s: f64,
    pub prov_s: f64,
    pub conf_s: f64,
    /// cut integrals (dB · s)
    pub trial_dbs: f64,
    pub prov_dbs: f64,
    pub conf_dbs: f64,
}

impl Stats {
    /// Notches that ended confirmed (any route).
    pub fn confirmed(&self) -> u64 {
        self.confirms_fast + self.confirms_regrow + self.speech_sets
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ev {
    Trial,
    Confirm,
    Prov,
    Reject,
    Ladder,
    Set,
    Deepen,
    Release,
    Regrow,
    Gone,
    Overrun,
    Hop,
    Evict,
    /// `state` enters 5 (overrun)
    State5,
}

#[derive(Clone, Copy, Debug)]
pub struct Event {
    /// detector time (s)
    pub t: f64,
    pub ev: Ev,
    pub hz: f32,
    pub cut: f32,
    /// the suspect track's birth (detector time, s); NAN when not from a suspect
    pub born: f64,
}

pub struct Policy {
    pub slots: [Slot; ALL],
    bar: [(f32, f64); 16],
    pub stats: Stats,
    pub last_catch: f64,
    pub overrun_until: f64,
    /// the last `State5` event logged (s)
    state5_log: f64,
    pub watching: bool,
    pub log: Vec<Event>,
    pub log_on: bool,
    /// detector time minus policy time (for the log)
    pub t_offset: f64,
    learn_was: bool,
    next_uid: u32,
}

impl Default for Policy {
    fn default() -> Self {
        Self::new()
    }
}

#[inline]
fn cents(a: f32, b: f32) -> f32 {
    (1200.0 * (a / b).log2()).abs()
}

impl Policy {
    pub fn new() -> Self {
        Self {
            slots: [Slot::default(); ALL],
            bar: [(0.0, f64::NEG_INFINITY); 16],
            stats: Stats::default(),
            last_catch: f64::NEG_INFINITY,
            overrun_until: f64::NEG_INFINITY,
            state5_log: f64::NEG_INFINITY,
            watching: false,
            log: Vec::with_capacity(8192),
            log_on: false,
            t_offset: 0.0,
            learn_was: false,
            next_uid: 1,
        }
    }

    fn uid(&mut self) -> u32 {
        let u = self.next_uid;
        self.next_uid = self.next_uid.wrapping_add(1).max(1);
        u
    }

    pub fn reset(&mut self) {
        self.slots = [Slot::default(); ALL];
        self.bar = [(0.0, f64::NEG_INFINITY); 16];
        self.stats = Stats::default();
        self.last_catch = f64::NEG_INFINITY;
        self.overrun_until = f64::NEG_INFINITY;
        self.state5_log = f64::NEG_INFINITY;
        self.watching = false;
        self.log.clear();
        self.learn_was = false;
    }

    /// Clear (README §3.3): every Live, provisional and sticky notch, and the bars.
    pub fn clear(&mut self) {
        for s in self.slots.iter_mut() {
            *s = Slot::default();
        }
        self.bar = [(0.0, f64::NEG_INFINITY); 16];
    }

    fn event(&mut self, t: f64, ev: Ev, hz: f32, cut: f32, born: f64) {
        if self.log_on && self.log.len() < self.log.capacity() {
            self.log.push(Event { t: t + self.t_offset, ev, hz, cut, born });
        }
    }

    fn barred(&self, hz: f32, t: f64) -> bool {
        self.bar.iter().any(|&(f, until)| until > t && f > 0.0 && cents(hz, f) < 100.0)
    }

    fn bar_it(&mut self, hz: f32, until: f64) {
        let i = self.bar.iter().enumerate().min_by(|a, b| a.1 .1.total_cmp(&b.1 .1)).map_or(0, |x| x.0);
        self.bar[i] = (hz, until);
    }

    fn free(&mut self, i: usize) {
        self.slots[i] = Slot::default();
    }

    /// `learn` edges: off → the learning slots turn sticky.
    pub fn set_learn(&mut self, on: bool) {
        if self.learn_was && !on {
            for s in self.slots.iter_mut() {
                if s.learning && s.busy() {
                    s.learning = false;
                    s.kind = Kind::Sticky;
                    s.releasing = false;
                }
            }
        }
        self.learn_was = on;
    }

    /// Sticky slots, for the persisted state: (hz, cut, width), hz 0 = none.
    pub fn sticky(&self) -> [[f32; 3]; SLOTS] {
        let mut out = [[0.0; 3]; SLOTS];
        for (i, s) in self.slots[..SLOTS].iter().enumerate() {
            if s.kind == Kind::Sticky {
                out[i] = [s.hz, s.cut, s.w];
            }
        }
        out
    }

    pub fn restore_sticky(&mut self, v: &[[f32; 3]; SLOTS]) {
        for (i, e) in v.iter().enumerate() {
            if e[0] >= 20.0 && e[1] > 0.0 && !self.slots[i].busy() {
                let uid = self.uid();
                self.slots[i] = Slot { uid, kind: Kind::Sticky, hz: e[0], cut: e[1].min(30.0), w: e[2].clamp(10.0, W_MAX), ..Slot::default() };
            }
        }
    }

    /// A free slot: Learn takes any of the six; Live only while fewer than `live_count` non-sticky slots
    /// are busy; the hidden slot (index 6) for a Music trial when the six are full.
    fn alloc(&self, cfg: &PolCfg, trial: bool) -> Option<usize> {
        if cfg.learn {
            return (0..SLOTS).find(|&i| !self.slots[i].busy());
        }
        let live_busy = self.slots[..SLOTS].iter().filter(|s| s.busy() && s.kind != Kind::Sticky).count();
        if live_busy < cfg.live_count {
            if let Some(i) = (0..SLOTS).find(|&i| !self.slots[i].busy()) {
                return Some(i);
            }
        }
        if trial && cfg.live_count > 0 && !self.slots[SLOTS].busy() {
            return Some(SLOTS);
        }
        None
    }

    /// The oldest non-sticky confirmed visible slot (round robin).
    fn oldest_confirmed(&self) -> Option<usize> {
        (0..SLOTS)
            .filter(|&i| self.slots[i].kind == Kind::Confirmed && !self.slots[i].learning)
            .min_by(|&a, &b| self.slots[a].set_t.total_cmp(&self.slots[b].set_t))
    }

    /// A notch in the hidden slot that became provisional or confirmed moves to a visible one: a free
    /// slot, or (confirmed only) the oldest confirmed one's. Returns the evicted slot's index, if any.
    fn settle_hidden(&mut self, cfg: &PolCfg, t: f64) {
        let h = self.slots[SLOTS];
        if !matches!(h.kind, Kind::Confirmed | Kind::Prov) {
            return;
        }
        let live_busy = self.slots[..SLOTS].iter().filter(|s| s.busy() && s.kind != Kind::Sticky).count();
        let free = (0..SLOTS).find(|&i| !self.slots[i].busy());
        let dest = match free {
            Some(i) if live_busy < cfg.live_count => Some(i),
            _ if h.kind == Kind::Confirmed => {
                let o = self.oldest_confirmed();
                if let Some(o) = o {
                    self.stats.evictions += 1;
                    let s = self.slots[o];
                    self.event(t, Ev::Evict, s.hz, s.cut, f64::NAN);
                }
                o
            }
            _ => None,
        };
        if let Some(d) = dest {
            self.slots[d] = h;
            self.free(SLOTS);
        }
    }

    /// One frame of grid `g` at policy time `t` (s); `dt` is the grid's frame. `born_of` maps a track to
    /// its birth time.
    pub fn frame(&mut self, g: usize, grid: &mut Grid, t: f64, dt: f64, cfg: &PolCfg, suspects: &[Suspect], engaged: bool) {
        // readings at each notch of this grid
        for i in 0..ALL {
            if self.slots[i].busy() && self.slots[i].grid == g {
                if let Some((r, fl, co)) = grid.read_co(self.slots[i].hz) {
                    self.slots[i].push(t, r, fl, co);
                }
            }
        }
        self.watching = suspects.iter().any(|s| s.suspect);
        if !engaged {
            return;
        }
        // time under each kind (main grid only, so it is counted once)
        if g == 0 {
            for s in self.slots.iter() {
                match s.kind {
                    Kind::Trial => {
                        self.stats.trial_s += dt;
                        self.stats.trial_dbs += dt * s.cut as f64;
                    }
                    Kind::Prov => {
                        self.stats.prov_s += dt;
                        self.stats.prov_dbs += dt * s.cut as f64;
                    }
                    Kind::Confirmed => {
                        self.stats.conf_s += dt;
                        self.stats.conf_dbs += dt * s.cut as f64;
                    }
                    _ => {}
                }
            }
        }
        // the slots' state machines
        for i in 0..ALL {
            if !self.slots[i].busy() || self.slots[i].grid != g {
                continue;
            }
            self.advance(i, t, dt, cfg);
        }
        self.settle_hidden(cfg, t);
        // suspects
        for s in suspects {
            self.suspect(g, grid, s, t, cfg);
        }
        self.settle_hidden(cfg, t);
    }

    fn advance(&mut self, i: usize, t: f64, dt: f64, cfg: &PolCfg) {
        let s = self.slots[i];
        match s.kind {
            Kind::Trial => {
                if t - s.stage_t + 1e-9 < TRIAL_FRAMES as f64 * dt {
                    return;
                }
                let (s1, m, fmin) = self.slots[i].since_stats(s.stage_t + TRIAL_SKIP * dt);
                let floor_fell = m > 0 && s.floor0 - fmin >= 6.0;
                // co-partial control (review, candidate A): a fall the other partials near it share, by
                // more than half as much over the same frames, is the source's, not the loop's
                let (sa, sc) = self.slots[i].since_abs_co(s.stage_t + TRIAL_SKIP * dt);
                let shared = sa < 0.0 && sc <= CO_SHARE * sa;
                if m < 2 || floor_fell || shared {
                    if shared {
                        self.stats.co_vetoes += 1;
                    }
                    self.reject(i, t);
                    return;
                }
                if s1 <= FALL_FAST {
                    let sl = &mut self.slots[i];
                    sl.kind = Kind::Confirmed;
                    sl.since = t;
                    sl.set_t = t;
                    sl.last_deepen = t;
                    self.stats.confirms_fast += 1;
                    self.last_catch = t;
                    self.event(t, Ev::Confirm, s.hz, s.cut, f64::NAN);
                } else if s1 >= STILL_GROWS || (s.loud && s1 > s.s0 - RESPONDS && s1 > -RESPONDS) {
                    if s.ladder < 2 {
                        let sl = &mut self.slots[i];
                        sl.ladder += 1;
                        sl.cut = (sl.cut + 6.0).min(18.0);
                        sl.stage_t = t;
                        sl.s0 = s1;
                        self.stats.ladders += 1;
                        let c = sl.cut;
                        self.event(t, Ev::Ladder, s.hz, c, f64::NAN);
                    } else {
                        self.reject(i, t);
                    }
                } else if s1 <= s.s0 - RESPONDS {
                    let sl = &mut self.slots[i];
                    sl.kind = Kind::Prov;
                    sl.hold_depth = sl.cut;
                    sl.since = t;
                    sl.releasing = false;
                    self.stats.provisionals += 1;
                    self.event(t, Ev::Prov, s.hz, s.cut, f64::NAN);
                } else {
                    self.reject(i, t);
                }
            }
            Kind::Prov | Kind::Confirmed => {
                // overrun ladder: −18 dB if the line has not fallen 6 frames later
                if s.hot && t - s.hot_t >= 6.0 * dt && s.cut < 18.0 {
                    if self.slots[i].last_r().is_some_and(|r| r >= s.hot_r - 1.0) {
                        self.slots[i].cut = 18.0;
                        self.slots[i].hold_depth = 18.0;
                    }
                    self.slots[i].hot = false;
                }
                if s.releasing {
                    if t - s.step_t + 1e-9 >= REL_STEP {
                        // read after the step has passed through the window (as the trial), and not
                        // when the other partials rose with it (a source)
                        let (sl_r, m, _) = self.slots[i].since_stats(s.step_t + REL_SKIP * dt);
                        let (sa, sc) = self.slots[i].since_abs_co(s.step_t + REL_SKIP * dt);
                        let shared = sa > 0.0 && sc >= CO_SHARE * sa;
                        if shared && m >= 3 && sl_r >= REGROW {
                            self.stats.co_vetoes += 1;
                        }
                        if m >= 3 && sl_r >= REGROW && !shared {
                            let sl = &mut self.slots[i];
                            if sl.kind == Kind::Prov {
                                sl.set_t = t;
                                self.stats.confirms_regrow += 1;
                            }
                            sl.kind = Kind::Confirmed;
                            sl.cut = sl.hold_depth;
                            sl.releasing = false;
                            sl.since = t;
                            sl.last_deepen = t;
                            self.last_catch = t;
                            self.event(t, Ev::Regrow, s.hz, s.hold_depth, f64::NAN);
                        } else if s.cut <= 0.0 {
                            self.stats.gone += 1;
                            self.event(t, Ev::Gone, s.hz, 0.0, f64::NAN);
                            self.bar_it(s.hz, t + BAR_GONE);
                            self.free(i);
                        } else {
                            let sl = &mut self.slots[i];
                            sl.cut = (sl.cut - 3.0).max(0.0);
                            sl.step_t = t;
                        }
                    }
                    return;
                }
                if s.kind == Kind::Prov {
                    if t - s.since >= PROV_HOLD {
                        self.start_release(i, t);
                    }
                    return;
                }
                // confirmed: deepen while it still grows or stays 20 dB over the floor
                if t - s.last_deepen >= DEEPEN_EVERY - 1e-9 && s.cut < cfg.depth {
                    let grows = self.slots[i].slope_last(4) > 6.0;
                    let high = self.slots[i].last_r().is_some_and(|r| r > 20.0);
                    if grows || high {
                        let sl = &mut self.slots[i];
                        sl.cut = (sl.cut + 3.0).min(cfg.depth);
                        sl.last_deepen = t;
                        sl.hold_depth = sl.cut;
                        let c = sl.cut;
                        self.event(t, Ev::Deepen, s.hz, c, f64::NAN);
                    }
                }
                // lift (never while learning)
                if !s.learning && cfg.lift > 0.0 && t - s.since >= cfg.lift as f64 {
                    self.slots[i].hold_depth = self.slots[i].cut;
                    self.stats.lifts += 1;
                    self.start_release(i, t);
                }
            }
            _ => {}
        }
    }

    fn start_release(&mut self, i: usize, t: f64) {
        let sl = &mut self.slots[i];
        sl.releasing = true;
        sl.step_t = t;
        sl.cut = (sl.cut - 3.0).max(0.0);
        let (hz, c) = (sl.hz, sl.cut);
        self.event(t, Ev::Release, hz, c, f64::NAN);
    }

    fn reject(&mut self, i: usize, t: f64) {
        let s = self.slots[i];
        self.stats.rejects += 1;
        self.event(t, Ev::Reject, s.hz, 0.0, f64::NAN);
        self.bar_it(s.hz, t + BAR_REJECT);
        self.free(i);
    }

    fn suspect(&mut self, g: usize, grid: &mut Grid, s: &Suspect, t: f64, cfg: &PolCfg) {
        let born = grid.tracks[s.track].born_t;
        let tkey = (s.track, born);
        // the nearest notch
        let mut near: Option<(usize, f32)> = None;
        for (i, sl) in self.slots.iter().enumerate() {
            if sl.busy() {
                let d = cents(s.f, sl.hz);
                if d <= 1.5 * sl.w && near.is_none_or(|(_, nd)| d < nd) {
                    near = Some((i, d));
                }
            }
        }
        if s.hot {
            self.enter_overrun(t, s.f, born);
            if let Some((i, _)) = near {
                let sl = &mut self.slots[i];
                if sl.kind == Kind::Sticky {
                    return;
                }
                if sl.cut < 12.0 {
                    sl.cut = 12.0;
                    sl.hold_depth = sl.cut.max(sl.hold_depth);
                    sl.hot = true;
                    sl.hot_t = t;
                    sl.hot_r = s.r;
                    if sl.kind == Kind::Trial {
                        sl.kind = Kind::Prov;
                        sl.since = t;
                    }
                    sl.releasing = false;
                    self.stats.overruns += 1;
                    self.event(t, Ev::Overrun, s.f, 12.0, born);
                }
                return;
            }
            // a slot at any price: free, else the oldest non-sticky
            let i = self.alloc(&PolCfg { live_count: SLOTS, ..*cfg }, true).or_else(|| {
                (0..ALL).filter(|&i| self.slots[i].kind != Kind::Sticky && !self.slots[i].learning).min_by(|&a, &b| self.slots[a].stage_t.total_cmp(&self.slots[b].stage_t))
            });
            if let Some(i) = i {
                if self.slots[i].busy() {
                    self.stats.evictions += 1;
                }
                let uid = self.uid();
                self.slots[i] = Slot {
                    uid,
                    kind: Kind::Prov,
                    learning: cfg.learn,
                    hz: s.f,
                    cut: 12.0,
                    w: cfg.width,
                    grid: g,
                    track: tkey,
                    stage_t: t,
                    hold_depth: 12.0,
                    since: t,
                    set_t: t,
                    hot: true,
                    hot_t: t,
                    hot_r: s.r,
                    ..Slot::default()
                };
                self.stats.overruns += 1;
                self.last_catch = t;
                self.event(t, Ev::Overrun, s.f, 12.0, born);
            }
            return;
        }
        if !s.suspect {
            return;
        }
        if let Some((i, d)) = near {
            let sl = self.slots[i];
            match sl.kind {
                Kind::Trial | Kind::Sticky => {}
                _ => {
                    let slm = &mut self.slots[i];
                    if sl.track == tkey {
                        // its own howl drifting
                        if d > sl.w / 4.0 {
                            slm.hz = s.f;
                        }
                    } else if d > sl.w / 4.0 {
                        // notch hopping: recentre between the two, widen
                        slm.hz = (s.f * sl.hz).sqrt();
                        slm.w = (sl.w * 1.5).min(W_MAX);
                        slm.track = tkey;
                        let (hz, c) = (slm.hz, slm.cut);
                        self.stats.hops += 1;
                        self.event(t, Ev::Hop, hz, c, born);
                    }
                    let slm = &mut self.slots[i];
                    slm.since = t;
                    if slm.releasing {
                        slm.releasing = false;
                        slm.cut = slm.hold_depth.max(slm.cut);
                        if slm.kind == Kind::Prov {
                            slm.set_t = t;
                        }
                        slm.kind = Kind::Confirmed;
                        self.last_catch = t;
                    }
                }
            }
            return;
        }
        if !cfg.learn && self.barred(s.f, t) {
            return;
        }
        let trial = !cfg.learn && !cfg.speech;
        let mut idx = self.alloc(cfg, trial);
        if idx.is_none() && !cfg.learn && cfg.speech {
            // Speech: round robin
            idx = self.oldest_confirmed();
            if let Some(o) = idx {
                self.stats.evictions += 1;
                let so = self.slots[o];
                self.event(t, Ev::Evict, so.hz, so.cut, f64::NAN);
                // out of notches: tell the player (state 5)
                self.enter_overrun(t, s.f, born);
            }
        }
        let Some(i) = idx else {
            // every slot at work and a suspect still grows
            if cfg.live_count > 0 || cfg.learn {
                self.enter_overrun(t, s.f, born);
            }
            return;
        };
        let uid = self.uid();
        let base = Slot { uid, hz: s.f, w: cfg.width, grid: g, track: tkey, stage_t: t, since: t, set_t: t, last_deepen: t, floor0: s.fl, s0: s.s0, loud: s.loud, ..Slot::default() };
        if cfg.learn {
            self.slots[i] = Slot { kind: Kind::Confirmed, learning: true, cut: 3.0, hold_depth: 3.0, ..base };
            self.stats.learn_sets += 1;
            self.last_catch = t;
            self.event(t, Ev::Set, s.f, 3.0, born);
        } else if cfg.speech {
            self.slots[i] = Slot { kind: Kind::Confirmed, cut: 6.0, hold_depth: 6.0, ..base };
            self.stats.speech_sets += 1;
            self.last_catch = t;
            self.event(t, Ev::Set, s.f, 6.0, born);
        } else {
            self.slots[i] = Slot { kind: Kind::Trial, cut: 6.0, ..base };
            // the readings before the notch: the track's
            self.stats.trials += 1;
            self.event(t, Ev::Trial, s.f, 6.0, born);
        }
        let _ = grid;
    }

    /// `state` 5 for the next 2 s; the event marks it, at most every 0.25 s (gfx-bench reads it).
    fn enter_overrun(&mut self, t: f64, hz: f32, born: f64) {
        if t >= self.overrun_until || t - self.state5_log >= 0.25 {
            self.state5_log = t;
            self.event(t, Ev::State5, hz, 0.0, born);
        }
        self.overrun_until = t + OVERRUN_S;
    }

    /// `state` (README §3.4) at policy time t.
    pub fn state(&self, t: f64, learn: bool) -> f32 {
        if t < self.overrun_until {
            5.0
        } else if learn {
            4.0
        } else if t - self.last_catch < CAUGHT_S {
            3.0
        } else if self.slots.iter().any(|s| matches!(s.kind, Kind::Trial | Kind::Prov)) {
            2.0
        } else if self.watching {
            1.0
        } else {
            0.0
        }
    }
}
