// SPDX-License-Identifier: GPL-3.0-or-later
//! Loudness (ITU-R BS.1770): the K-weighting pre-filter and a gated mean square.
//!
//! - [`KWeighting`]: the two BS.1770 stages (the +4 dB head shelf above ≈ 1.68 kHz, then the RLB
//!   high-pass at ≈ 38 Hz), designed at the host's rate from the analog prototype as libebur128 does,
//!   in `f64` (a 38 Hz pole at 192 kHz). At 48 kHz the coefficients are the standard's table.
//! - [`MeanSquare`]: a one-pole mean square whose clock runs only when the caller says so (the
//!   continuous, causal form of BS.1770's gating: what is not counted never enters the average), and
//!   its reading in LUFS, −0.691 + 10 log10(z). One struct serves every time constant: gfx-leveler's
//!   voice loudness (τ 400 ms, gated by its voice detector) and short-term key loudness (τ 1.5 s, the
//!   same bandwidth as EBU's 3 s window).
//!
//! A 997 Hz sine at 0 dBFS on one channel reads −3.01 LUFS.

use crate::util::one_pole_coef;

/// The BS.1770 offset (dB): loudness = −0.691 + 10 log10(mean square of the K-weighted signal).
pub const OFFSET_DB: f64 = -0.691;

/// LUFS of a mean square (floored at 1e-20, ≈ −200 LUFS).
#[inline]
pub fn lufs(ms: f64) -> f64 {
    OFFSET_DB + 10.0 * ms.max(1e-20).log10()
}

/// The mean square of a loudness in LUFS.
#[inline]
pub fn ms_of_lufs(l: f64) -> f64 {
    10f64.powf(0.1 * (l - OFFSET_DB))
}

/// A biquad in transposed direct form II, `f64`. Coefficients normalised (a0 = 1).
#[derive(Clone, Copy, Debug, Default)]
pub struct Biquad64 {
    pub b: [f64; 3],
    pub a: [f64; 2],
    s1: f64,
    s2: f64,
}

impl Biquad64 {
    pub fn new(b: [f64; 3], a: [f64; 2]) -> Self {
        Self { b, a, s1: 0.0, s2: 0.0 }
    }

    pub fn reset(&mut self) {
        self.s1 = 0.0;
        self.s2 = 0.0;
    }

    #[inline]
    pub fn process(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.s1;
        self.s1 = self.b[1] * x - self.a[0] * y + self.s2;
        self.s2 = self.b[2] * x - self.a[1] * y;
        y
    }

    /// |H(e^jω)| at `f` Hz for a rate `sr` (tests, documentation).
    pub fn magnitude(&self, f: f64, sr: f64) -> f64 {
        let w = 2.0 * std::f64::consts::PI * f / sr;
        let (c1, s1, c2, s2) = (w.cos(), w.sin(), (2.0 * w).cos(), (2.0 * w).sin());
        let nr = self.b[0] + self.b[1] * c1 + self.b[2] * c2;
        let ni = -(self.b[1] * s1 + self.b[2] * s2);
        let dr = 1.0 + self.a[0] * c1 + self.a[1] * c2;
        let di = -(self.a[0] * s1 + self.a[1] * s2);
        ((nr * nr + ni * ni) / (dr * dr + di * di)).sqrt()
    }
}

/// The K-weighting pre-filter (BS.1770-4 / 5): head shelf then RLB high-pass, designed per rate.
#[derive(Clone, Copy, Debug, Default)]
pub struct KWeighting {
    pub shelf: Biquad64,
    pub hp: Biquad64,
}

impl KWeighting {
    /// libebur128's analog prototype values.
    pub const SHELF_F0: f64 = 1681.974450955533;
    pub const SHELF_G_DB: f64 = 3.999843853973347;
    pub const SHELF_Q: f64 = 0.7071752369554196;
    pub const HP_F0: f64 = 38.13547087602444;
    pub const HP_Q: f64 = 0.5003270373238773;

    pub fn new(sample_rate: f32) -> Self {
        let mut k = Self::default();
        k.prepare(sample_rate);
        k
    }

    /// Designs both stages at `sample_rate` (no allocation) and clears the state.
    pub fn prepare(&mut self, sample_rate: f32) {
        let sr = sample_rate as f64;
        let k = (std::f64::consts::PI * Self::SHELF_F0 / sr).tan();
        let vh = 10f64.powf(Self::SHELF_G_DB / 20.0);
        let vb = vh.powf(0.4996667741545416);
        let q = Self::SHELF_Q;
        let a0 = 1.0 + k / q + k * k;
        self.shelf = Biquad64::new(
            [(vh + vb * k / q + k * k) / a0, 2.0 * (k * k - vh) / a0, (vh - vb * k / q + k * k) / a0],
            [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
        );
        let k = (std::f64::consts::PI * Self::HP_F0 / sr).tan();
        let q = Self::HP_Q;
        let a0 = 1.0 + k / q + k * k;
        self.hp = Biquad64::new([1.0, -2.0, 1.0], [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0]);
    }

    pub fn reset(&mut self) {
        self.shelf.reset();
        self.hp.reset();
    }

    #[inline]
    pub fn process(&mut self, x: f64) -> f64 {
        self.hp.process(self.shelf.process(x))
    }

    /// The pre-filter's magnitude at `f` Hz (both stages).
    pub fn magnitude(&self, f: f64, sr: f64) -> f64 {
        self.shelf.magnitude(f, sr) * self.hp.magnitude(f, sr)
    }
}

/// A one-pole mean square with a gate: [`MeanSquare::update`] moves it only when told to.
#[derive(Clone, Copy, Debug)]
pub struct MeanSquare {
    z: f64,
}

impl Default for MeanSquare {
    fn default() -> Self {
        Self { z: 1e-20 }
    }
}

impl MeanSquare {
    /// The one-pole step for a time constant `tau_s` updated every `dt_s`: 1 − e^(−dt / τ).
    #[inline]
    pub fn step(dt_s: f64, tau_s: f64) -> f64 {
        1.0 - one_pole_coef(tau_s / dt_s)
    }

    /// Sets the mean square directly (reset to a loudness: [`ms_of_lufs`]).
    pub fn set(&mut self, ms: f64) {
        self.z = ms.max(1e-20);
    }

    /// One update with the step `k` (from [`MeanSquare::step`]) toward the block mean square `p`,
    /// when `gate` is true; held otherwise.
    #[inline]
    pub fn update(&mut self, p: f64, k: f64, gate: bool) {
        if gate {
            self.z += k * (p - self.z);
        }
    }

    #[inline]
    pub fn value(&self) -> f64 {
        self.z
    }

    /// The reading in LUFS.
    #[inline]
    pub fn lufs(&self) -> f64 {
        lufs(self.z)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATES: [f32; 4] = [44100.0, 48000.0, 96000.0, 192000.0];

    #[test]
    fn coefficients_at_48k_are_the_standards_table() {
        // ITU-R BS.1770-4, Tables 1 and 2
        let k = KWeighting::new(48000.0);
        let sb = [1.53512485958697, -2.69169618940638, 1.19839281085285];
        let sa = [-1.69065929318241, 0.73248077421585];
        let hb = [1.0, -2.0, 1.0];
        let ha = [-1.99004745483398, 0.99007225036621];
        for i in 0..3 {
            assert!((k.shelf.b[i] - sb[i]).abs() < 1e-6, "shelf b{i} {}", k.shelf.b[i]);
            assert!((k.hp.b[i] - hb[i]).abs() < 1e-6);
        }
        for i in 0..2 {
            assert!((k.shelf.a[i] - sa[i]).abs() < 1e-6, "shelf a{i} {}", k.shelf.a[i]);
            assert!((k.hp.a[i] - ha[i]).abs() < 1e-6, "hp a{i} {}", k.hp.a[i]);
        }
    }

    #[test]
    fn response_is_the_same_at_every_rate() {
        let r48 = KWeighting::new(48000.0);
        let mut worst = 0.0f64;
        for &sr in &RATES {
            let k = KWeighting::new(sr);
            let mut f = 20.0;
            while f <= 20000.0 {
                let d = 20.0 * (k.magnitude(f, sr as f64) / r48.magnitude(f, 48000.0)).log10();
                worst = worst.max(d.abs());
                f *= 1.05;
            }
        }
        assert!(worst < 0.1, "worst {worst} dB");
    }

    fn read_sine(sr: f32, f: f64, amp: f64) -> f64 {
        let mut k = KWeighting::new(sr);
        let n = (sr as usize) * 2;
        let w = 2.0 * std::f64::consts::PI * f / sr as f64;
        let mut acc = 0.0;
        let mut cnt = 0;
        for i in 0..n {
            let y = k.process(amp * (w * i as f64).sin());
            if i >= n / 2 {
                acc += y * y;
                cnt += 1;
            }
        }
        lufs(acc / cnt as f64)
    }

    #[test]
    fn sine_997_hz_at_full_scale_reads_minus_3_01() {
        for &sr in &RATES {
            let l = read_sine(sr, 997.0, 1.0);
            // 48 kHz is the calibration; other rates differ by the bilinear warping (0.03 dB at 192 kHz)
            assert!((l + 3.01).abs() < if sr == 48000.0 { 0.005 } else { 0.05 }, "{sr}: {l}");
        }
    }

    #[test]
    fn mean_square_holds_when_gated_off() {
        let mut m = MeanSquare::default();
        m.set(ms_of_lufs(-18.0));
        assert!((m.lufs() + 18.0).abs() < 1e-9);
        let k = MeanSquare::step(32.0 / 48000.0, 0.4);
        for _ in 0..10000 {
            m.update(0.0, k, false);
        }
        assert!((m.lufs() + 18.0).abs() < 1e-9);
        // 0.4 s of updates toward a mean square 0: −1 neper, about −4.34 dB
        let n = (0.4 * 48000.0 / 32.0) as usize;
        for _ in 0..n {
            m.update(0.0, k, true);
        }
        assert!((m.lufs() + 18.0 + 4.343).abs() < 0.05, "{}", m.lufs());
    }

    #[test]
    fn silence_after_a_burst_is_clean() {
        let mut k = KWeighting::new(48000.0);
        for i in 0..4800 {
            k.process(((i * 7919) % 1000) as f64 / 500.0 - 1.0);
        }
        let mut y = 1.0;
        for _ in 0..48000 * 5 {
            y = k.process(0.0);
        }
        assert!(y.abs() < 1e-30 || y == 0.0, "{y}");
    }
}
