// SPDX-License-Identifier: GPL-3.0-or-later
//! Level detectors: peak follower, sliding maximum, and the relative window (gfx-autowah's follower).

use crate::svf::{Svf, SvfMode};
use crate::util::one_pole_coef;

/// Peak follower on |x| with separate attack and release (one-pole each). Attack 0 = instant.
#[derive(Clone, Debug)]
pub struct PeakFollower {
    env: f64,
    att: f64,
    rel: f64,
    att_ms: f32,
    rel_ms: f32,
}

impl PeakFollower {
    pub fn new(attack_ms: f32, release_ms: f32) -> Self {
        Self { env: 0.0, att: 0.0, rel: 0.0, att_ms: attack_ms, rel_ms: release_ms }
    }

    pub fn prepare(&mut self, sample_rate: f32) {
        self.set_times(self.att_ms, self.rel_ms, sample_rate);
    }

    pub fn set_times(&mut self, attack_ms: f32, release_ms: f32, sample_rate: f32) {
        self.att_ms = attack_ms;
        self.rel_ms = release_ms;
        let sr = sample_rate as f64;
        self.att = one_pole_coef(attack_ms as f64 * 0.001 * sr);
        self.rel = one_pole_coef(release_ms as f64 * 0.001 * sr);
    }

    pub fn reset(&mut self) {
        self.env = 0.0;
    }

    #[inline]
    pub fn value(&self) -> f32 {
        self.env as f32
    }

    #[inline]
    pub fn next(&mut self, x: f32) -> f32 {
        let a = (x as f64).abs();
        let c = if a > self.env { self.att } else { self.rel };
        self.env = a + (self.env - a) * c;
        self.env as f32
    }
}

/// Maximum of |x| over the last `window` samples, O(1) amortised (monotonic queue on a fixed ring).
///
/// Used where a follower would ripple between the peaks of a low note: over one period of the lowest
/// content, the maximum is ripple-free by construction (gfx-gate's close detector).
#[derive(Clone, Debug)]
pub struct SlidingMax {
    values: Vec<f32>,
    stamps: Vec<u64>,
    head: usize,
    len: usize,
    window: u64,
    now: u64,
}

impl SlidingMax {
    pub fn new() -> Self {
        Self { values: Vec::new(), stamps: Vec::new(), head: 0, len: 0, window: 1, now: 0 }
    }

    /// Allocates for windows up to `max_window` samples.
    pub fn prepare(&mut self, max_window: usize) {
        let cap = max_window.max(1) + 1;
        self.values = vec![0.0; cap];
        self.stamps = vec![0; cap];
        self.reset();
    }

    pub fn reset(&mut self) {
        self.head = 0;
        self.len = 0;
        self.now = 0;
    }

    /// Window length in samples (clamped to the prepared capacity).
    pub fn set_window(&mut self, window: usize) {
        self.window = window.clamp(1, self.values.len().saturating_sub(1).max(1)) as u64;
    }

    #[inline]
    fn idx(&self, i: usize) -> usize {
        (self.head + i) % self.values.len()
    }

    #[inline]
    pub fn next(&mut self, x: f32) -> f32 {
        let a = x.abs();
        let cap = self.values.len();
        // drop expired entries at the front
        while self.len > 0 && self.stamps[self.head] + self.window <= self.now {
            self.head = (self.head + 1) % cap;
            self.len -= 1;
        }
        // drop smaller-or-equal entries at the back
        while self.len > 0 {
            let back = self.idx(self.len - 1);
            if self.values[back] <= a {
                self.len -= 1;
            } else {
                break;
            }
        }
        let slot = self.idx(self.len);
        self.values[slot] = a;
        self.stamps[slot] = self.now;
        self.len += 1;
        self.now += 1;
        self.values[self.head]
    }
}

impl Default for SlidingMax {
    fn default() -> Self {
        Self::new()
    }
}

/// gfx-autowah's follower (moved here for gfx-seqfilter, operation for operation, in f32): the playing
/// read **relative to its own long-term level**, so the same phrase gives the same position at −30 or
/// −10 dBFS.
///
/// The detector input (the caller's: gfx-autowah passes the channel sample of largest magnitude) is
/// high-passed at 120 Hz (2nd order, Q 0.707); a peak follower env ← d + (env − d)·k with the caller's
/// attack or release coefficient (gfx-autowah recomputes its release per sample for its opto response);
/// env_dB = 20 log₁₀ max(env, 10⁻⁶); a slow level that follows env_dB with a 1.5 s one-pole only while
/// env_dB > −70, starting at −40 dB on reset. [`RelativeWindow::position_of`] maps a level to 0 – 1 in a
/// 30 dB window that starts near the slow level. gfx-autowah's renders are bit-identical before and after
/// the move (its own test).
#[derive(Clone, Debug)]
pub struct RelativeWindow {
    hp: Svf,
    env: f32,
    slow_db: f32,
    k_slow: f32,
}

impl Default for RelativeWindow {
    fn default() -> Self {
        Self::new()
    }
}

impl RelativeWindow {
    pub fn new() -> Self {
        Self { hp: Svf::new(), env: 0.0, slow_db: -40.0, k_slow: 0.0 }
    }

    pub fn prepare(&mut self, sample_rate: f32) {
        self.hp.set(SvfMode::HighPass, 120.0, std::f32::consts::FRAC_1_SQRT_2, 0.0, sample_rate);
        self.k_slow = one_pole_coef(1.5 * sample_rate as f64) as f32;
    }

    pub fn reset(&mut self) {
        self.hp.reset();
        self.env = 0.0;
        self.slow_db = -40.0;
    }

    /// The follower's level now (dB), before the next sample.
    #[inline]
    pub fn level_db(&self) -> f32 {
        20.0 * self.env.max(1e-6).log10()
    }

    /// The slow (long-term) level (dB).
    #[inline]
    pub fn slow_db(&self) -> f32 {
        self.slow_db
    }

    /// One detector sample with the attack and release coefficients; returns env_dB.
    #[inline]
    pub fn next(&mut self, x: f32, k_att: f32, k_rel: f32) -> f32 {
        let d = self.hp.process(x).abs();
        let k = if d > self.env { k_att } else { k_rel };
        self.env = d + (self.env - d) * k;
        let env_db = 20.0 * self.env.max(1e-6).log10();
        if env_db > -70.0 {
            self.slow_db = env_db + (self.slow_db - env_db) * self.k_slow;
        }
        env_db
    }

    /// The position (0 – 1) of a level relative to the slow level: the window starts at
    /// slow + 4 − 8 · sensitivity dB and is 30 dB wide (gfx-autowah's `position_of`).
    #[inline]
    pub fn position_of(level_db: f32, slow_db: f32, sensitivity: f32) -> f32 {
        let floor = slow_db + 4.0 - 8.0 * sensitivity;
        ((level_db - floor) / 30.0).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sliding_max_matches_brute_force() {
        let mut m = SlidingMax::new();
        m.prepare(64);
        m.set_window(37);
        let mut seed = 1u64;
        let mut xs = Vec::new();
        for _ in 0..5000 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            xs.push(((seed >> 11) as f64 / (1u64 << 53) as f64) as f32 * 2.0 - 1.0);
        }
        for (i, &x) in xs.iter().enumerate() {
            let got = m.next(x);
            let lo = i.saturating_sub(36);
            let want = xs[lo..=i].iter().map(|v| v.abs()).fold(0.0f32, f32::max);
            assert_eq!(got, want, "at {i}");
        }
    }

    #[test]
    fn sliding_max_has_no_ripple_on_a_low_note() {
        // 31 Hz at 48 kHz, window = 1.2 periods: once filled, the maximum stays at the amplitude.
        let sr = 48000.0f32;
        let f = 31.0f32;
        let mut m = SlidingMax::new();
        m.prepare(4096);
        m.set_window((1.2 * sr / f) as usize);
        let mut min_after = f32::MAX;
        for n in 0..48000 {
            let y = m.next((2.0 * std::f32::consts::PI * f * n as f32 / sr).sin());
            if n > 4000 {
                min_after = min_after.min(y);
            }
        }
        assert!(min_after > 0.999, "{min_after}");
    }

    #[test]
    fn peak_follower_instant_attack() {
        let mut p = PeakFollower::new(0.0, 50.0);
        p.prepare(48000.0);
        assert_eq!(p.next(0.5), 0.5);
        assert!(p.next(0.0) < 0.5);
    }
}
