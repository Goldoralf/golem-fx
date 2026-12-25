// SPDX-License-Identifier: GPL-3.0-or-later
//! nlfilter's tests, and gfx-seqfilter's gate rows 1, 2, 3 and 5 (README §2.10). The gates print their
//! numbers and are `#[ignore]`d: `cargo test -p gfx-dsp nlfilter -- --ignored --nocapture`.

use super::*;
use crate::adaa::{Adaa1, Shaper};
use crate::oversample::{OversamplerN, MAX_FACTOR};
use crate::svf::tan_fast;

const PI: f64 = std::f64::consts::PI;

fn g_of(fc: f64, fs: f64) -> f64 {
    tan_fast(PI * fc / fs)
}

/// Frequency of a periodic signal by its rising zero crossings over the last `frac` of it.
fn freq(y: &[f64], fs: f64, frac: f64) -> f64 {
    let from = (y.len() as f64 * (1.0 - frac)) as usize;
    let mut first = None;
    let mut last = 0.0;
    let mut count = 0usize;
    for i in from..y.len() - 1 {
        if y[i] < 0.0 && y[i + 1] >= 0.0 {
            let t = i as f64 + y[i] / (y[i] - y[i + 1]);
            if first.is_none() {
                first = Some(t);
            } else {
                count += 1;
            }
            last = t;
        }
    }
    match first {
        Some(f) if count > 2 => fs * count as f64 / (last - f),
        _ => f64::NAN,
    }
}

fn cents(f: f64, r: f64) -> f64 {
    1200.0 * (f / r).log2()
}

fn peak(y: &[f64]) -> f64 {
    y.iter().fold(0.0f64, |m, v| m.max(v.abs()))
}

/// Which core a measurement runs.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Voice {
    Ladder,
    Svf,
}

/// Free self-oscillation of a core (Low-pass), kicked by an impulse: the output signal.
fn free_osc(v: Voice, fc: f64, reso: f64, fs: f64, secs: f64, table: bool) -> Vec<f64> {
    let n = (secs * fs) as usize;
    let mut fc_core = fc;
    if table {
        fc_core *= tuning_ratio(if v == Voice::Ladder { &LADDER_TUNING } else { &SVF_TUNING }, reso);
    }
    let g = g_of(fc_core, fs);
    let mut l = Ladder::new();
    let mut s = NlSvf::new();
    (0..n)
        .map(|i| {
            let x = if i == 0 { 0.5 } else { 0.0 };
            match v {
                Voice::Ladder => l.tick(x, g, ladder_k(reso)).out(NlType::LowPass, true, ladder_k(reso)),
                Voice::Svf => s.tick(x, g, svf_r(reso)).out(NlType::LowPass),
            }
        })
        .collect()
}

#[test]
fn tanh_r_is_odd_bounded_monotonic_and_close() {
    let mut prev = -2.0;
    for i in -80000..=80000 {
        let x = i as f64 * 1e-4;
        let t = tanh_r(x);
        assert!(t.abs() <= 1.0 && t >= prev, "{x}");
        assert_eq!(t, -tanh_r(-x));
        assert!((t - x.tanh()).abs() < 1e-4, "{x}: {t} vs {}", x.tanh());
        if x != 0.0 {
            assert!((secant(x) * x - t).abs() < 1e-12, "secant at {x}");
        }
        prev = t;
    }
    assert_eq!(secant(0.0), 1.0);
}

#[test]
fn self_oscillation_starts_at_90_percent() {
    let fs = 96000.0;
    for v in [Voice::Ladder, Voice::Svf] {
        let below = free_osc(v, 1000.0, 0.89, fs, 1.0, false);
        let above = free_osc(v, 1000.0, 0.91, fs, 3.0, false);
        let tail_b = peak(&below[below.len() - 4800..]);
        let tail_a = peak(&above[above.len() - 4800..]);
        assert!(tail_b < 1e-5, "{v:?} at 89 %: {tail_b}");
        assert!(tail_a > 0.01, "{v:?} at 91 %: {tail_a}");
    }
}

/// Small-signal gain (dB) of a core's output at `f`, after the transient.
fn gain_db(v: Voice, ty: NlType, four: bool, fc: f64, reso: f64, f: f64, fs: f64) -> f64 {
    let n = (0.4 * fs) as usize;
    let g = g_of(fc, fs);
    let mut l = Ladder::new();
    let mut s = NlSvf::new();
    let amp = 1e-3;
    let (mut ei, mut eo) = (0.0, 0.0);
    for i in 0..n {
        let x = amp * (2.0 * PI * f * i as f64 / fs).sin();
        let y = match v {
            Voice::Ladder => l.tick(x, g, ladder_k(reso)).out(ty, four, ladder_k(reso)),
            Voice::Svf => {
                let xin = if four && matches!(ty, NlType::LowPass | NlType::BandPass | NlType::HighPass) {
                    let p = s.pre(x, g);
                    match ty {
                        NlType::LowPass => p.lp,
                        NlType::BandPass => p.bp,
                        _ => p.hp,
                    }
                } else {
                    x
                };
                let mut t = s.tick(xin, g, svf_r(reso));
                t.x = x;
                t.out(ty)
            }
        };
        if i > n / 2 {
            ei += x * x;
            eo += y * y;
        }
    }
    10.0 * (eo / ei).log10()
}

#[test]
fn responses_at_the_cutoff() {
    let fs = 96000.0;
    let fc = 1000.0;
    for v in [Voice::Ladder, Voice::Svf] {
        for four in [false, true] {
            // band-pass 0 dB at fc at reso 0
            let bp = gain_db(v, NlType::BandPass, four, fc, 0.0, fc, fs);
            assert!(bp.abs() < 0.5, "{v:?} four {four}: BP at fc {bp:.2} dB");
            // Peak 1 / (1 − reso / 90 %) at fc: +7 dB at 50 %, flat at 0
            let pk = gain_db(v, NlType::Peak, four, fc, 0.5, fc, fs);
            let want = -20.0 * (1.0 - 0.5f64 / 0.9).log10();
            assert!((pk - want).abs() < 0.5, "{v:?} four {four}: Peak {pk:.2} dB, want {want:.2}");
            let flat = gain_db(v, NlType::Peak, four, fc, 0.0, 300.0, fs);
            assert!(flat.abs() < 0.2, "{v:?}: Peak at 0 % {flat:.2} dB");
            // notch ≥ 30 dB deep at fc
            let n = gain_db(v, NlType::Notch, four, fc, 0.0, fc, fs);
            assert!(n < -30.0, "{v:?} four {four}: notch {n:.1} dB");
        }
        // slopes one octave past fc: Ladder 12 / 24, SVF 12 / 24 (pre-filter)
        for (four, want) in [(false, 12.0), (true, 24.0)] {
            let a = gain_db(v, NlType::LowPass, four, fc, 0.0, 4000.0, fs);
            let b = gain_db(v, NlType::LowPass, four, fc, 0.0, 8000.0, fs);
            assert!(((a - b) - want).abs() < 1.5, "{v:?} four {four}: slope {:.1}", a - b);
        }
    }
    // the Ladder's Low-pass 4 is −3 dB at fc at reso 0
    let lp = gain_db(Voice::Ladder, NlType::LowPass, true, fc, 0.0, fc, fs);
    assert!((lp + 12.04).abs() < 0.3, "LP4 at fc {lp:.2} (four one-poles: −12 dB)");
}

#[test]
fn bounded_under_fast_modulation_and_hot_input() {
    // gate row 5, quick form: ±4 octaves at a 100 Hz rate around 1 kHz, reso 100 %, +12 dBFS noise
    let fs = 96000.0;
    let mut rng = crate::lfo::Rng::new(3);
    for v in [Voice::Ladder, Voice::Svf] {
        for ty in NlType::ALL {
            let mut l = Ladder::new();
            let mut s = NlSvf::new();
            let mut m = 0.0f64;
            for i in 0..(fs as usize) {
                let x = 4.0 * rng.bipolar() as f64;
                let up = (i / 480) % 2 == 0;
                let fc = if up { 16000.0 } else { 62.5 };
                let g = g_of(fc, fs);
                let y = match v {
                    Voice::Ladder => l.tick(x, g, ladder_k(1.0)).out(ty, true, ladder_k(1.0)),
                    Voice::Svf => s.tick(x, g, svf_r(1.0)).out(ty),
                };
                assert!(y.is_finite(), "{v:?} {ty:?} NaN at {i}");
                m = m.max(y.abs());
            }
            assert!(m < 40.0, "{v:?} {ty:?}: peak {m}");
        }
    }
}

// --------------------------------------------------------------------------------------------------
// The converged reference (gate row 1): the same equations, the gains iterated to 10⁻¹² with the exact
// tanh, the trapezoid's state update exact at the converged point.

struct RefLadder {
    s: [f64; 4],
    gain: [f64; 5],
}

impl RefLadder {
    fn new() -> Self {
        Self { s: [0.0; 4], gain: [1.0; 5] }
    }
    fn tick(&mut self, x: f64, g: f64, k: f64) -> f64 {
        let sec = |v: f64| if v.abs() < 1e-9 { 1.0 } else { v.tanh() / v };
        let mut gn = self.gain;
        let (mut u, mut y) = (0.0, [0.0; 4]);
        for it in 0..200 {
            let l = Ladder { s: self.s, gain: gn };
            let (u2, y2) = l.solve(x, g, k, &gn);
            let d = (u2 - u).abs() + y2.iter().zip(&y).map(|(a, b)| (a - b).abs()).sum::<f64>();
            u = u2;
            y = y2;
            let new = [sec(u), sec(y[0]), sec(y[1]), sec(y[2]), sec(y[3])];
            // a little damping keeps the fixed point from ringing at high k
            for j in 0..5 {
                gn[j] = if it < 20 { new[j] } else { 0.5 * (gn[j] + new[j]) };
            }
            if d < 1e-12 && it > 0 {
                break;
            }
        }
        let ins = [u, y[0], y[1], y[2]];
        for i in 0..4 {
            self.s[i] = y[i] + g * (ins[i].tanh() - y[i].tanh());
        }
        self.gain = gn;
        y[3] * (1.0 + k).powf(LADDER_COMP)
    }
}

struct RefSvf {
    s1: f64,
    s2: f64,
    t: f64,
}

impl RefSvf {
    fn new() -> Self {
        Self { s1: 0.0, s2: 0.0, t: 1.0 }
    }
    fn tick(&mut self, x: f64, g: f64, r: f64) -> f64 {
        let sec = |v: f64| if v.abs() < 1e-9 { 1.0 } else { v.tanh() / v };
        let mut t = self.t;
        let mut bp_prev = f64::NAN;
        let (mut bp, mut lp) = (0.0, 0.0);
        for it in 0..200 {
            let re = 1.0 - r * t;
            let hp = (x - (2.0 * re + g) * self.s1 - self.s2) / (1.0 + 2.0 * re * g + g * g);
            bp = g * hp + self.s1;
            lp = g * bp + self.s2;
            let nt = sec(SVF_BETA * bp);
            t = if it < 20 { nt } else { 0.5 * (t + nt) };
            if (bp - bp_prev).abs() < 1e-12 {
                break;
            }
            bp_prev = bp;
        }
        self.s1 = 2.0 * bp - self.s1;
        self.s2 = 2.0 * lp - self.s2;
        self.t = t;
        lp
    }
}

/// Amplitude (dB re 1) of the component at `f` over the last `secs` of `y` (Blackman-Harris window).
fn amp_db(y: &[f64], fs: f64, f: f64, secs: f64) -> f64 {
    let n = (secs * fs) as usize;
    let y = &y[y.len() - n..];
    let (mut re, mut im, mut wsum) = (0.0, 0.0, 0.0);
    let w0 = 2.0 * PI / (n as f64 - 1.0);
    let dw = 2.0 * PI * f / fs;
    for (i, v) in y.iter().enumerate() {
        let a = w0 * i as f64;
        let w = 0.35875 - 0.48829 * a.cos() + 0.14128 * (2.0 * a).cos() - 0.01168 * (3.0 * a).cos();
        re += v * w * (dw * i as f64).cos();
        im += v * w * (dw * i as f64).sin();
        wsum += w;
    }
    20.0 * (2.0 * (re * re + im * im).sqrt() / wsum).max(1e-15).log10()
}

/// The coded path at f_i (ADAA1 drive, then the core, Low-pass) against the reference at 8 f_i (exact
/// tanh drive, converged core): harmonics 2 – 7 above −100 dBFS, worst |Δ| in dB.
fn row1_case(v: Voice, drive: f64, reso: f64, f0: f64, amp: f64, fc: f64, fs: f64) -> (f64, usize) {
    let secs = 0.6;
    let kd = 10f64.powf(24.0 * drive / 20.0);
    let coded = {
        let n = (secs * fs) as usize;
        let g = g_of(fc, fs);
        let mut ad = Adaa1::new();
        ad.reset(Shaper::Tanh);
        let mut l = Ladder::new();
        let mut s = NlSvf::new();
        (0..n)
            .map(|i| {
                let x = (amp * (2.0 * PI * f0 * i as f64 / fs).sin()) as f32;
                let d = if drive > 0.0 { (ad.process(Shaper::Tanh, x * kd as f32) / (kd as f32).sqrt()) as f64 } else { x as f64 };
                match v {
                    Voice::Ladder => l.tick(d, g, ladder_k(reso)).out(NlType::LowPass, true, ladder_k(reso)),
                    Voice::Svf => s.tick(d, g, svf_r(reso)).out(NlType::LowPass),
                }
            })
            .collect::<Vec<_>>()
    };
    let fr = 8.0 * fs;
    let reference = {
        let n = (secs * fr) as usize;
        let g = (PI * fc / fr).tan();
        let mut l = RefLadder::new();
        let mut s = RefSvf::new();
        (0..n)
            .map(|i| {
                let x = amp * (2.0 * PI * f0 * i as f64 / fr).sin();
                let d = if drive > 0.0 { (x * kd).tanh() / kd.sqrt() } else { x };
                match v {
                    Voice::Ladder => l.tick(d, g, ladder_k(reso)),
                    Voice::Svf => s.tick(d, g, svf_r(reso)),
                }
            })
            .collect::<Vec<_>>()
    };
    let mut worst = 0.0f64;
    let mut counted = 0;
    for h in 2..=7 {
        let f = f0 * h as f64;
        if f > 0.45 * fs {
            continue;
        }
        let a = amp_db(&coded, fs, f, 0.3);
        let b = amp_db(&reference, fr, f, 0.3);
        if b > -100.0 || a > -100.0 {
            worst = worst.max((a - b).abs());
            counted += 1;
        }
    }
    (worst, counted)
}

#[test]
#[ignore]
fn gate_row1_cores_against_the_converged_reference() {
    let fs = 96000.0;
    println!("== Row 1: harmonics 2 – 7 (above −100 dBFS) within 1 dB of the converged solve at 8 f_i; f_i {fs}");
    let mut all = [0.0f64; 2];
    for (vi, v) in [Voice::Ladder, Voice::Svf].into_iter().enumerate() {
        for drive in [0.0, 0.5, 1.0] {
            for reso in [0.0, 0.5, 0.85] {
                let mut w = 0.0f64;
                let mut n = 0;
                for f0 in [220.0, 1200.0] {
                    for amp in [0.5, 1.0] {
                        for mult in [1.0, 2.0] {
                            let (d, c) = row1_case(v, drive, reso, f0, amp, f0 * mult, fs);
                            w = w.max(d);
                            n += c;
                        }
                    }
                }
                println!("  {v:?} drive {:3.0} % reso {:3.0} %: worst {w:.3} dB over {n} harmonics", drive * 100.0, reso * 100.0);
                all[vi] = all[vi].max(w);
            }
        }
    }
    println!("  worst: Ladder {:.3} dB, SVF {:.3} dB", all[0], all[1]);
    // the untabled self-oscillation pitch against the reference's
    println!("== Row 1b: untabled self-oscillation pitch within 3 c of the reference's, 80 Hz – 5 kHz, 92 / 100 %");
    let mut wp = [0.0f64; 2];
    for (vi, v) in [Voice::Ladder, Voice::Svf].into_iter().enumerate() {
        for reso in [0.92, 1.0] {
            for fc in [80.0, 220.0, 1000.0, 2500.0, 5000.0] {
                let secs = if fc < 200.0 { 6.0 } else { 3.0 };
                let a = freq(&free_osc(v, fc, reso, fs, secs, false), fs, 0.3);
                let fr = 8.0 * fs;
                let n = (secs * fr) as usize;
                let g = (PI * fc / fr).tan();
                let mut l = RefLadder::new();
                let mut s = RefSvf::new();
                let y: Vec<f64> = (0..n)
                    .map(|i| {
                        let x = if i == 0 { 0.5 } else { 0.0 };
                        match v {
                            Voice::Ladder => l.tick(x, g, ladder_k(reso)),
                            Voice::Svf => s.tick(x, g, svf_r(reso)),
                        }
                    })
                    .collect();
                let b = freq(&y, fr, 0.3);
                let d = cents(a, b);
                println!("  {v:?} {:3.0} % {fc:6.0} Hz: coded {:+7.2} c, reference {:+7.2} c, Δ {d:+.2} c", reso * 100.0, cents(a, fc), cents(b, fc));
                wp[vi] = wp[vi].max(d.abs());
            }
        }
    }
    println!("  worst Δ: Ladder {:.2} c, SVF {:.2} c", wp[0], wp[1]);
    assert!(all[0] <= 1.0 && all[1] <= 1.0 && wp[0] <= 3.0 && wp[1] <= 3.0, "row 1 fails");
}

/// The worst non-harmonic component below 20 kHz re the output's fundamental (dBc), and that fundamental
/// (dBFS), for a sine at −6 dBFS through the 2× chain at host rate `sr`: up, ADAA1 drive, the core and a
/// type, down. `stages` half-band stages (1: 2×, 2: 4×).
fn alias_dbc(stages: usize, v: usize, ty: NlType, four: bool, fc: f64, reso: f64, drive: f64, f0: f64, sr: f64) -> (f64, f64) {
    use realfft::RealFftPlanner;
    let factor = 1usize << stages;
    let fi = factor as f64 * sr;
    let n_fft = 32768usize;
    let n = n_fft + (0.3 * sr) as usize;
    let kd = 10f32.powf(24.0 * drive as f32 / 20.0);
    let g = g_of(fc, fi);
    let mut os = OversamplerN::new(stages);
    let mut ad = Adaa1::new();
    ad.reset(Shaper::Tanh);
    let mut l = Ladder::new();
    let mut s = NlSvf::new();
    let mut vcf = crate::vcf::Vcf::new();
    let mut nsvf = crate::svf::Svf::new();
    let q = crate::vcf::q_of(reso as f32);
    match ty {
        NlType::Notch => nsvf.set(crate::svf::SvfMode::Notch, fc as f32, q, 0.0, fi as f32),
        NlType::Peak => nsvf.set(crate::svf::SvfMode::Bell, fc as f32, q, 12.0 * reso as f32, fi as f32),
        _ => vcf.set(fc as f32, q, crate::vcf::VcfType::from_index(ty as usize), four, fi as f32),
    }
    let k = ladder_k(reso);
    let r = svf_r(reso);
    let mut y = Vec::with_capacity(n);
    for i in 0..n {
        let x = (0.5 * (2.0 * PI * f0 * i as f64 / sr).sin()) as f32;
        let mut u = [0.0f64; MAX_FACTOR];
        os.up(x as f64, &mut u);
        let mut o = [0.0f64; MAX_FACTOR];
        for j in 0..factor {
            let uj = u[j] as f32;
            let d = if drive > 0.0 { ad.process(Shaper::Tanh, uj * kd) / kd.sqrt() } else { uj };
            let d64 = d as f64;
            o[j] = match v {
                0 => l.tick(d64, g, k).out(ty, four, k),
                1 => {
                    let xin = if four && matches!(ty, NlType::LowPass | NlType::BandPass | NlType::HighPass) {
                        let p = s.pre(d64, g);
                        match ty {
                            NlType::LowPass => p.lp,
                            NlType::BandPass => p.bp,
                            _ => p.hp,
                        }
                    } else {
                        d64
                    };
                    let mut t = s.tick(xin, g, r);
                    t.x = d64;
                    t.out(ty)
                }
                _ => match ty {
                    NlType::Notch | NlType::Peak => nsvf.process(d) as f64,
                    _ => vcf.process(d, 0.0) as f64,
                },
            };
        }
        y.push(os.down(&mut o));
    }
    let seg = &y[n - n_fft..];
    let mut buf: Vec<f64> = seg
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let a = 2.0 * PI * i as f64 / n_fft as f64;
            // 7-term Blackman-Harris (side lobes −180 dB)
            let c = [0.271_051_400_693_4, -0.433_297_939_234_5, 0.218_122_999_543_1, -0.065_925_446_388_0, 0.010_811_742_098_4, -0.000_776_584_825_2, 0.000_013_887_217_4];
            let w: f64 = c.iter().enumerate().map(|(m, cm)| cm * (m as f64 * a).cos()).sum();
            v * w
        })
        .collect();
    let mut planner = RealFftPlanner::<f64>::new();
    let fft = planner.plan_fft_forward(n_fft);
    let mut spec = fft.make_output_vec();
    fft.process(&mut buf, &mut spec).unwrap();
    let mag: Vec<f64> = spec.iter().map(|c| c.norm()).collect();
    let wsum: f64 = (0..n_fft)
        .map(|i| {
            let a = 2.0 * PI * i as f64 / n_fft as f64;
            let c = [0.271_051_400_693_4, -0.433_297_939_234_5, 0.218_122_999_543_1, -0.065_925_446_388_0, 0.010_811_742_098_4, -0.000_776_584_825_2, 0.000_013_887_217_4];
            c.iter().enumerate().map(|(m, cm)| cm * (m as f64 * a).cos()).sum::<f64>()
        })
        .sum();
    let bin = sr / n_fft as f64;
    let b0 = (f0 / bin).round() as usize;
    let fund = mag[b0.saturating_sub(8)..b0 + 8].iter().cloned().fold(0.0, f64::max);
    let mut worst = 0.0f64;
    let guard = 10usize;
    for (b, m) in mag.iter().enumerate() {
        let f = b as f64 * bin;
        if f < 20.0 || f > 20000.0 {
            continue;
        }
        // a harmonic below Nyquist (or DC)
        let h = (f / f0).round();
        if h >= 1.0 && (f - h * f0).abs() <= guard as f64 * bin && h * f0 < sr / 2.0 {
            continue;
        }
        worst = worst.max(*m);
    }
    (20.0 * (worst / fund).max(1e-12).log10(), 20.0 * (2.0 * fund / wsum).max(1e-12).log10())
}

#[test]
#[ignore]
fn gate_row2_aliasing() {
    // 2× failed this gate at 2.5 kHz / drive 100 % (−50 … −61 dBc, the resonance at 15 kHz lifting the
    // drive stage's aliases); the design's fallback, 4× at 44.1 / 48 kHz, is what the pedal runs
    for stages in [1usize, 2] {
        println!("-- {}× at 44.1 / 48 kHz", 1 << stages);
        row2(stages, stages == 2);
    }
}

fn row2(stages: usize, must_pass: bool) {
    // dBc needs a carrier: the bound applies where the type passes the tone (its output fundamental at
    // −18 dBFS or more, the input being −6 dBFS); where the filter removes it (a high-pass far above it,
    // a notch on it) the worst alias is reported in dBFS instead
    println!("== Row 2: worst alias below 20 kHz re the fundamental, sine −6 dBFS, {}× real half-band cascade at 44.1 / 48 kHz, reso 85.5 % (k 3.8)", 1 << stages);
    println!("   bounds: ≤ −70 dBc, ≤ −65 dBc for 2.5 kHz at drive 100 % (cases whose output fundamental is ≥ −18 dBFS)");
    let mut fail = false;
    for sr in [44100.0, 48000.0] {
        for (vi, vn) in ["Ladder", "SVF", "Clean"].iter().enumerate() {
            for (f0, drive, bound) in [(1235.0, 0.0, -70.0), (1235.0, 1.0, -70.0), (2500.0, 0.0, -70.0), (2500.0, 1.0, -65.0)] {
                let mut worst = (-300.0f64, String::new());
                let mut abs_worst = (-300.0f64, String::new());
                for ty in NlType::ALL {
                    for four in [false, true] {
                        for fc in [1000.0, 2000.0, 3000.0, 15000.0] {
                            let (a, fund) = alias_dbc(stages, vi, ty, four, fc, 0.855, drive, f0, sr);
                            let tag = format!("{ty:?}{} fc {fc}", if four { "4" } else { "2" });
                            if fund >= -18.0 && a > worst.0 {
                                worst = (a, tag.clone());
                            }
                            if a + fund > abs_worst.0 {
                                abs_worst = (a + fund, tag);
                            }
                        }
                    }
                }
                let ok = worst.0 <= bound;
                fail |= !ok;
                println!(
                    "  {sr:6.0} {vn:6} {f0:5.0} Hz drive {:3.0} %: worst {:6.1} dBc ({}) {}; any setting {:6.1} dBFS ({})",
                    drive * 100.0,
                    worst.0,
                    worst.1,
                    if ok { "pass" } else { "FAIL" },
                    abs_worst.0,
                    abs_worst.1
                );
            }
        }
    }
    assert!(!fail || !must_pass, "row 2 fails");
}

#[test]
#[ignore]
fn gate_row3_tuning() {
    println!("== Row 3: untabled detuning (c) per reso, 80 Hz – 5 kHz, f_i 88.2 / 96 / 176.4 / 192 kHz; spread ≤ 2 c; tabled ≤ ±5 c");
    let freqs = [80.0, 160.0, 320.0, 640.0, 1280.0, 2560.0, 5000.0];
    let mut fail = false;
    for (vi, v) in [Voice::Ladder, Voice::Svf].into_iter().enumerate() {
        let mut col = [0.0f64; 11];
        for (ri, reso) in [0.92, 0.93, 0.94, 0.95, 0.96, 0.97, 0.98, 0.99, 1.0].into_iter().enumerate() {
            let mut lo = f64::MAX;
            let mut hi = f64::MIN;
            let mut tab_worst = 0.0f64;
            let mut at_1k96 = 0.0;
            for fs in [88200.0, 96000.0, 176400.0, 192000.0] {
                for &fc in &freqs {
                    let secs = if fc < 200.0 { 7.0 } else if fc < 700.0 { 3.5 } else { 2.0 };
                    let c = cents(freq(&free_osc(v, fc, reso, fs, secs, false), fs, 0.25), fc);
                    lo = lo.min(c);
                    hi = hi.max(c);
                    if fs == 96000.0 && fc == 1280.0 {
                        at_1k96 = c;
                    }
                    let t = cents(freq(&free_osc(v, fc, reso, fs, secs, true), fs, 0.25), fc);
                    tab_worst = tab_worst.max(t.abs());
                }
            }
            col[ri + 2] = at_1k96;
            let ok = hi - lo <= 2.0 && tab_worst <= 5.0;
            fail |= !ok;
            println!("  {v:?} {:3.0} %: untabled {lo:+7.2} … {hi:+7.2} c (spread {:.2}), at 1.28 kHz / 96 k {at_1k96:+.2}; tabled worst ±{tab_worst:.2} c {}", reso * 100.0, hi - lo, if ok { "" } else { "FAIL" });
        }
        // 91 % (too slow to settle at 80 Hz): measured at 1.28 kHz / 96 kHz only
        col[1] = cents(freq(&free_osc(v, 1280.0, 0.91, 96000.0, 8.0, false), 96000.0, 0.2), 1280.0);
        println!("  {} column (90 … 100 %): {:?}", ["Ladder", "SVF"][vi], col.iter().map(|c| (c * 100.0).round() / 100.0).collect::<Vec<_>>());
    }
    assert!(!fail, "row 3 fails");
}

#[test]
#[ignore]
fn gate_row5_svf_under_fast_modulation() {
    // ±4 octaves at a 100 Hz rate, reso 100 %, drive 100 % (+24 dB, ADAA1), +12 dBFS noise, every type
    // and both slopes; then the input stops and R is capped ≥ 0.06 (Gated): back to −120 dBFS within 1 s
    println!("== Row 5: NL SVF, ±4 oct at 100 Hz, reso 100 %, drive 100 %, +12 dBFS noise: bounded ≤ +6 dBFS, no NaN; Gated tail");
    for fs in [88200.0, 96000.0, 192000.0] {
        let mut worst = 0.0f64;
        let mut tail = 0.0f64;
        for ty in NlType::ALL {
            for four in [false, true] {
                let mut s = NlSvf::new();
                let mut ad = Adaa1::new();
                ad.reset(Shaper::Tanh);
                let kd = 10f32.powf(24.0 / 20.0);
                let mut rng = crate::lfo::Rng::new(5);
                let n = (2.0 * fs) as usize;
                for i in 0..n {
                    let on = i < n / 2;
                    let x = if on { 4.0 * rng.bipolar() } else { 0.0 };
                    let d = (ad.process(Shaper::Tanh, x * kd) / kd.sqrt()) as f64;
                    let ph = (i as f64 * 100.0 / fs).fract();
                    let fc = 100.0 * 2f64.powf(4.0 * (2.0 * PI * ph).sin());
                    let g = g_of(fc.min(0.45 * fs), fs);
                    let r = if on { svf_r(1.0) } else { 1.0 - 0.06 };
                    let xin = if four && matches!(ty, NlType::LowPass | NlType::BandPass | NlType::HighPass) {
                        let p = s.pre(d, g);
                        match ty {
                            NlType::LowPass => p.lp,
                            NlType::BandPass => p.bp,
                            _ => p.hp,
                        }
                    } else {
                        d
                    };
                    let mut t = s.tick(xin, g, r);
                    t.x = d;
                    let y = t.out(ty);
                    assert!(y.is_finite(), "NaN");
                    worst = worst.max(y.abs());
                    if i > n / 2 + fs as usize {
                        tail = tail.max(y.abs());
                    }
                }
            }
        }
        println!("  f_i {fs:6.0}: peak {:+.1} dBFS, tail 1 s after {:.0} dBFS", 20.0 * worst.log10(), 20.0 * tail.max(1e-12).log10());
        assert!(worst <= 2.0 && tail < 1e-6);
    }
}

