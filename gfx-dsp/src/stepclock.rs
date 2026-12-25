// SPDX-License-Identifier: GPL-3.0-or-later
//! The shared step clock (gfx-arp §11): **where the pattern is**, nothing about what a step does.
//!
//! - [`StepClock`]: the position in plain steps (f64), from a free accumulator or the host's position.
//!   gfx-killswitch's arithmetic, moved as it was (its renders are bit-identical before and after).
//! - [`locate`]: swing (pairs last (1 + s)·T and (1 − s)·T), a pure function of the position.
//! - [`rc`]: the raised-cosine edge ½ − ½ cos πx, clamped.
//! - [`StepOrder`]: which step plays at an absolute step: Forward, Reverse, Ping-pong, Random, Pendulum,
//!   Walk; passes since a restart (`repeats`); one step of lookahead (ties, the next ratio).
//!
//! Gates, edges, contours and holds stay in the consumers (gfx-killswitch, gfx-arp, gfx-seqfilter).
//! Consumers latch their own settings on [`Tick::boundary`].

/// Position in plain steps (f64): gfx-killswitch's arithmetic, moved as it is.
#[derive(Clone, Copy, Debug)]
pub struct StepClock {
    pos: f64,
    last: i64,
}

/// One sample's reading of the clock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tick {
    /// the position in plain steps (swing not applied), ≥ 0
    pub steps_f: f64,
    /// floor(steps_f) changed at this sample (latch here); true on the first tick after a restart
    pub boundary: bool,
}

/// Where a position falls once swing is applied.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pos {
    /// the absolute step (not wrapped)
    pub abs: i64,
    /// samples into the step
    pub t: f64,
    /// the step's length in samples (after swing)
    pub len: f64,
}

impl Default for StepClock {
    fn default() -> Self {
        Self { pos: 0.0, last: -1 }
    }
}

impl StepClock {
    pub fn new() -> Self {
        Self::default()
    }

    /// pos = 0, last = −1: the next tick is a boundary.
    pub fn restart(&mut self) {
        self.pos = 0.0;
        self.last = -1;
    }

    /// The free accumulator's position (plain steps), before the next tick.
    pub fn free_pos(&self) -> f64 {
        self.pos
    }

    #[inline]
    fn tick(&mut self, steps_f: f64) -> Tick {
        let k = steps_f.floor() as i64;
        let boundary = k != self.last;
        if boundary {
            self.last = k;
        }
        Tick { steps_f, boundary }
    }

    /// Free accumulator: p0 = pos; pos += 1 / step_len; (p0 − offset).max(0). `step_len` in samples,
    /// `offset` in steps.
    #[inline]
    pub fn tick_free(&mut self, step_len: f64, offset: f64) -> Tick {
        let p0 = self.pos;
        self.pos += 1.0 / step_len;
        self.tick((p0 - offset).max(0.0))
    }

    /// Host position: (pos_beats / step_beats − offset + 1e-9).max(0); anchored on beat 0, so in 4 / 4
    /// step 1 falls on every downbeat of a 16-step 1/16 pattern. The epsilon keeps a host position that
    /// lands a hair under a boundary on the right step. The free accumulator does not move.
    #[inline]
    pub fn tick_host(&mut self, pos_beats: f64, step_beats: f64, offset: f64) -> Tick {
        self.tick((pos_beats / step_beats - offset + 1e-9).max(0.0))
    }
}

/// Swing: pairs last (1 + s)·T and (1 − s)·T (`swing` s as a fraction, 0 – 0.75). A pure function, so a
/// second read at another position (killswitch's `width`, seqfilter's `stereo_phase`) costs one call.
#[inline]
pub fn locate(steps_f: f64, step_len: f64, swing: f64) -> Pos {
    let s = swing;
    let pair = (steps_f / 2.0).floor();
    let within = steps_f - 2.0 * pair; // 0 … 2 in plain steps
    let first = 1.0 + s;
    let (half, t_steps, len) = if within < first { (0, within, first) } else { (1, within - first, 1.0 - s) };
    let abs = (2.0 * pair) as i64 + half;
    Pos { abs, t: t_steps * step_len, len: len * step_len }
}

/// ½ − ½ cos πx, x clamped to 0 – 1: the raised-cosine edge.
#[inline]
pub fn rc(x: f64) -> f64 {
    0.5 - 0.5 * (std::f64::consts::PI * x.clamp(0.0, 1.0)).cos()
}

/// The playback order over `n` steps. The first four are gfx-seqfilter's, in its order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Forward,
    Reverse,
    /// ends once: 1 2 3 4 3 2
    PingPong,
    /// uniform, never the same step twice in a row when n ≥ 3
    Random,
    /// ends twice: 1 2 3 4 4 3 2 1
    Pendulum,
    /// ±1 step at random, reflected at the ends
    Walk,
}

impl Order {
    pub const ALL: [Order; 6] = [Order::Forward, Order::Reverse, Order::PingPong, Order::Random, Order::Pendulum, Order::Walk];

    pub fn from_index(i: usize) -> Order {
        *Self::ALL.get(i).unwrap_or(&Order::Forward)
    }

    /// Steps in one pass over `n` steps (`repeats` counts passes): 2n − 2 in Ping-pong, 2n in Pendulum.
    pub fn pass_len(self, n: usize) -> i64 {
        let n = n.max(1) as i64;
        match self {
            Order::PingPong => (2 * n - 2).max(1),
            Order::Pendulum => 2 * n,
            _ => n,
        }
    }

    fn deterministic(self) -> bool {
        !matches!(self, Order::Random | Order::Walk)
    }
}

/// The index of a deterministic order at `rel` steps after the restart origin.
fn index_at(order: Order, rel: i64, n: usize) -> usize {
    let n_i = n.max(1) as i64;
    let r = rel.rem_euclid(order.pass_len(n));
    (match order {
        Order::Reverse => n_i - 1 - r,
        Order::PingPong => {
            if r < n_i {
                r
            } else {
                2 * n_i - 2 - r
            }
        }
        Order::Pendulum => {
            if r < n_i {
                r
            } else {
                2 * n_i - 1 - r
            }
        }
        _ => r,
    }) as usize
}

/// Which step plays at absolute step `abs`: the order over `n` steps, passes, one step of lookahead.
///
/// Forward, Reverse, Ping-pong and Pendulum are pure functions of `abs` minus the restart origin (a loop
/// or a seek in Beat mode lands on the right step; Forward = gfx-killswitch's `abs % n`). Random and Walk
/// are drawn one step ahead at each boundary from the state seeded at `reset` (a seek draws on); after a
/// restart both start on step 1 (index 0), so the pick plays the first step.
#[derive(Clone, Copy, Debug)]
pub struct StepOrder {
    rng: u64,
    origin: i64,
    rel: i64,
    cur: usize,
    nxt: usize,
    n: usize,
    order: Order,
}

impl Default for StepOrder {
    fn default() -> Self {
        let mut s = Self { rng: 0, origin: 0, rel: 0, cur: 0, nxt: 0, n: 1, order: Order::Forward };
        s.reset(0x9e37_79b9_7f4a_7c15);
        s
    }
}

impl StepOrder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Deterministic (contract); a restart does not reseed.
    pub fn reset(&mut self, seed: u64) {
        self.rng = seed | 1;
        self.origin = 0;
        self.rel = 0;
        self.cur = 0;
        self.nxt = 0;
    }

    fn rand(&mut self) -> u64 {
        // xorshift64*
        let mut x = self.rng;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: usize) -> usize {
        ((self.rand() >> 32) * n as u64 >> 32) as usize
    }

    /// The step drawn after `from` (Random, Walk).
    fn draw(&mut self, from: usize, n: usize, order: Order) -> usize {
        if n <= 1 {
            return 0;
        }
        match order {
            Order::Random => {
                if n >= 3 {
                    let k = self.below(n - 1);
                    if k >= from { k + 1 } else { k }
                } else {
                    self.below(n)
                }
            }
            _ => {
                // Walk
                let up = self.rand() >> 63 == 1;
                if from == 0 {
                    1
                } else if from >= n - 1 {
                    n - 2
                } else if up {
                    from + 1
                } else {
                    from - 1
                }
            }
        }
    }

    /// Step 1 at `abs` (Pick on Beat: an index origin). Call it before `advance(abs, …)`.
    pub fn restart(&mut self, abs: i64) {
        self.origin = abs;
        self.rel = -1;
        self.cur = 0;
        self.nxt = 0;
    }

    /// Call at each boundary with the step now starting; returns its index 0 … n−1.
    pub fn advance(&mut self, abs: i64, n: usize, order: Order) -> usize {
        let n = n.clamp(1, 64);
        let rel = abs - self.origin;
        let first = self.rel < 0 || rel < 0;
        self.rel = rel.max(0);
        self.n = n;
        self.order = order;
        if order.deterministic() {
            self.cur = index_at(order, self.rel, n);
            self.nxt = index_at(order, self.rel + 1, n);
        } else {
            self.cur = if first || self.rel == 0 { 0 } else if self.nxt < n { self.nxt } else { self.draw(self.cur.min(n - 1), n, order) };
            self.nxt = self.draw(self.cur, n, order);
        }
        self.cur
    }

    /// The step now playing (the last `advance`).
    pub fn current(&self) -> usize {
        self.cur
    }

    /// The step after (ties, the next ratio): exact for every order (Random and Walk are drawn ahead).
    pub fn next(&self) -> usize {
        self.nxt
    }

    /// Completed passes since the restart (`repeats`): ⌊rel / pass_len⌋ at the step now playing.
    pub fn passes(&self) -> u32 {
        (self.rel / self.order.pass_len(self.n)) as u32
    }

    /// Steps since the restart (0 at the restart's own step).
    pub fn rel(&self) -> i64 {
        self.rel
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_clock_is_killswitch_arithmetic() {
        let mut c = StepClock::new();
        let t = c.tick_free(100.0, 0.0);
        assert!(t.boundary && t.steps_f == 0.0);
        let mut b = 0;
        for _ in 1..1000 {
            if c.tick_free(100.0, 0.0).boundary {
                b += 1;
            }
        }
        assert_eq!(b, 9, "one boundary per 100 samples");
        c.restart();
        assert!(c.tick_free(100.0, 0.5).boundary, "a restart makes the next tick a boundary");
    }

    #[test]
    fn host_grid_is_exact_over_64_bars() {
        // G2: 120 BPM from bar 3.2 (beat 9), 1/16 steps: every boundary on its sample ±1 over 64 bars
        let sr = 48000.0f64;
        let spb = sr * 60.0 / 120.0;
        let mut c = StepClock::new();
        let mut last = None;
        let mut worst = 0.0f64;
        let n = (64.0 * 4.0 * spb) as usize;
        for i in 0..n {
            let pos = 9.0 + i as f64 / spb;
            let t = c.tick_host(pos, 0.25, 0.0);
            if t.boundary {
                if let Some(_l) = last {
                    // exact boundary in samples: (k · 0.25 − 9) · spb
                    let k = t.steps_f.floor();
                    let ideal = (k * 0.25 - 9.0) * spb;
                    worst = worst.max((i as f64 - ideal).abs());
                }
                last = Some(i);
            }
        }
        assert!(worst <= 1.0, "worst boundary {worst} samples off");
    }

    #[test]
    fn swing_pairs() {
        let p = locate(0.5, 100.0, 0.3);
        assert_eq!((p.abs, p.len), (0, 130.0));
        let p = locate(1.4, 100.0, 0.3);
        assert_eq!(p.abs, 1);
        assert!((p.t - 10.0).abs() < 1e-9 && (p.len - 70.0).abs() < 1e-9);
        let p = locate(2.0, 100.0, 0.3);
        assert_eq!((p.abs, p.t), (2, 0.0));
    }

    #[test]
    fn orders() {
        let seq = |order: Order, n: usize, k: usize| {
            let mut o = StepOrder::new();
            o.restart(0);
            (0..k as i64).map(|a| o.advance(a, n, order)).collect::<Vec<_>>()
        };
        assert_eq!(seq(Order::Forward, 4, 6), [0, 1, 2, 3, 0, 1]);
        assert_eq!(seq(Order::Reverse, 4, 5), [3, 2, 1, 0, 3]);
        assert_eq!(seq(Order::PingPong, 4, 8), [0, 1, 2, 3, 2, 1, 0, 1]);
        assert_eq!(seq(Order::Pendulum, 4, 9), [0, 1, 2, 3, 3, 2, 1, 0, 0]);
        assert_eq!(seq(Order::PingPong, 1, 3), [0, 0, 0]);
        let r = seq(Order::Random, 5, 2000);
        assert_eq!(r[0], 0);
        assert!(r.windows(2).all(|w| w[0] != w[1]), "Random never repeats a step (n ≥ 3)");
        let mut hist = [0usize; 5];
        for k in &r {
            hist[*k] += 1;
        }
        assert!(hist.iter().all(|h| *h > 300), "{hist:?}");
        let w = seq(Order::Walk, 4, 500);
        assert!(w.windows(2).all(|p| (p[0] as i64 - p[1] as i64).abs() == 1), "Walk moves ±1");
        // deterministic: the same seed draws the same sequence
        assert_eq!(seq(Order::Random, 7, 100), seq(Order::Random, 7, 100));
    }

    #[test]
    fn lookahead_and_passes() {
        for order in Order::ALL {
            let mut o = StepOrder::new();
            o.restart(10);
            let mut prev_next = None;
            for a in 10..60 {
                let k = o.advance(a, 5, order);
                if let Some(pn) = prev_next {
                    assert_eq!(k, pn, "{order:?}: next() announced the step that plays");
                }
                prev_next = Some(o.next());
            }
        }
        let mut o = StepOrder::new();
        o.restart(0);
        for a in 0..12 {
            o.advance(a, 3, Order::PingPong);
            assert_eq!(o.passes(), (a / 4) as u32);
        }
    }

    #[test]
    fn deterministic_orders_follow_a_seek() {
        let mut o = StepOrder::new();
        o.restart(0);
        o.advance(0, 6, Order::Pendulum);
        assert_eq!(o.advance(17, 6, Order::Pendulum), index_at(Order::Pendulum, 17, 6));
        assert_eq!(o.advance(-3, 6, Order::Forward), 0, "before the origin: step 1");
    }
}
