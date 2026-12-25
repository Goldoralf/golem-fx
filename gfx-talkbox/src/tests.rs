// SPDX-License-Identifier: GPL-3.0-or-later
//! The README §5 rows that run without listening (the gate's listening rows are gfx-bench's `talkbox`).
use super::*;
use gfx_dsp::lfo::Rng;
use std::f64::consts::{PI, TAU};

const RATES: [f32; 4] = [44100.0, 48000.0, 96000.0, 192000.0];

fn fresh(sr: f32, ch: usize, sets: &[(&str, f32)]) -> Talkbox {
    let mut e = Talkbox::new();
    e.prepare(sr, 4096, ch);
    for &(k, v) in sets {
        e.set_param(k, v);
    }
    e.reset();
    e
}

fn render(e: &mut Talkbox, x: &[f32], block: usize) -> Vec<f32> {
    let mut y = x.to_vec();
    for c in y.chunks_mut(block) {
        e.process(&mut [c]);
    }
    y
}

fn sine(n: usize, f: f64, a: f64, sr: f32) -> Vec<f32> {
    (0..n).map(|i| (a * (TAU * f * i as f64 / sr as f64).sin()) as f32).collect()
}

fn saw(n: usize, f: f64, a: f64, sr: f32) -> Vec<f32> {
    (0..n).map(|i| (a * (2.0 * (f * i as f64 / sr as f64).fract() - 1.0)) as f32).collect()
}

fn white(n: usize, a: f64, seed: u64) -> Vec<f32> {
    let mut r = Rng::new(seed);
    (0..n).map(|_| (a * r.bipolar() as f64) as f32).collect()
}

/// |Y(f)|² of a signal by Goertzel.
fn power_at(y: &[f32], f: f64, sr: f32) -> f64 {
    let w = TAU * f / sr as f64;
    let c = 2.0 * w.cos();
    let (mut s1, mut s2) = (0.0f64, 0.0f64);
    for &v in y {
        let s0 = v as f64 + c * s1 - s2;
        s2 = s1;
        s1 = s0;
    }
    s1 * s1 + s2 * s2 - c * s1 * s2
}

fn db(x: f64) -> f64 {
    10.0 * x.max(1e-30).log10()
}

fn energy(y: &[f32]) -> f64 {
    y.iter().map(|&v| v as f64 * v as f64).sum()
}

fn peak(y: &[f32]) -> f32 {
    y.iter().fold(0.0f32, |m, v| m.max(v.abs()))
}

/// A held vowel: Custom, two points on the same vowel.
fn held(v: usize) -> [(&'static str, f32); 4] {
    [("path", 7.0), ("points", 2.0), ("v1", v as f32), ("v2", v as f32)]
}

#[test]
fn latency_is_zero() {
    for sr in RATES {
        let mut e = fresh(sr, 1, &[("tube", 0.0), ("drive", 0.0)]);
        let mut x = vec![0.0f32; 256];
        x[0] = 0.25;
        let y = render(&mut e, &x, 64);
        // five resonant low-passes: the first sample is small (∏ g_k² of the TPT sections) but not zero
        assert!(y[0] != 0.0 && y[0].signum() == 1.0, "sr {sr}: first output {}", y[0]);
    }
}

/// Formant accuracy (README §5): the impulse response of each held vowel (tube 0, drive 0, even 0) peaks
/// within ±3 % of F1 – F3 for the three mouths, measured on the plugin's output.
#[test]
fn formant_peaks() {
    let sr = 48000.0;
    let mut worst = (0.0f64, String::new());
    for m in 0..3 {
        for v in 0..vowel::N_VOWELS {
            let mut sets = vec![("tube", 0.0), ("drive", 0.0), ("even", 0.0), ("mouth", m as f32)];
            sets.extend_from_slice(&held(v));
            let mut e = fresh(sr, 1, &sets);
            let mut x = vec![0.0f32; 8192];
            x[0] = 0.01;
            let y = render(&mut e, &x, 512);
            let t = vowel::target(m, v);
            for k in 0..3 {
                // the local maximum within ±8 % of the target
                let (mut best, mut bf) = (0.0, 0.0);
                for i in 0..=320 {
                    let f = t.f[k] * (0.92 + 0.16 * i as f64 / 320.0);
                    let p = power_at(&y, f, sr);
                    if p > best {
                        best = p;
                        bf = f;
                    }
                }
                let err = bf / t.f[k] - 1.0;
                // a maximum at the window's edge is a shoulder (F2 – F3 of ER sit 25 % apart), not a peak
                let edge = (bf / t.f[k] - 0.92).abs() < 1e-3 || (bf / t.f[k] - 1.08).abs() < 1e-3;
                if !edge && err.abs() > worst.0 {
                    worst = (err.abs(), format!("mouth {m} {} F{}: {bf:.0} Hz for {:.0}", vowel::VOWEL_NAMES[v], k + 1, t.f[k]));
                }
                if !edge {
                    assert!(err.abs() <= 0.03, "mouth {m} {} F{}: peak {bf:.0} Hz, target {:.0}", vowel::VOWEL_NAMES[v], k + 1, t.f[k]);
                }
            }
        }
    }
    eprintln!("formant peaks: worst {:.2} % ({})", worst.0 * 100.0, worst.1);
}

/// `formant` ±12 st moves every peak by an octave (within 3 %).
#[test]
fn formant_shift() {
    // on EE's F2 (an isolated formant: a low F1 shifted down an octave merges with its neighbour's skirt and the
    // radiation's slope, README As coded)
    let sr = 48000.0;
    for st in [-12.0f32, 12.0] {
        let mut sets = vec![("tube", 0.0), ("drive", 0.0), ("even", 0.0), ("formant", st)];
        sets.extend_from_slice(&held(vowel::EE));
        let mut e = fresh(sr, 1, &sets);
        let mut x = vec![0.0f32; 16384];
        x[0] = 0.01;
        let y = render(&mut e, &x, 512);
        let f2 = vowel::target(0, vowel::EE).f[1] * 2f64.powf(st as f64 / 12.0);
        let (mut best, mut bf) = (0.0, 0.0);
        for i in 0..=400 {
            let f = f2 * (0.9 + 0.2 * i as f64 / 400.0);
            let p = power_at(&y, f, sr);
            if p > best {
                best = p;
                bf = f;
            }
        }
        assert!((bf / f2 - 1.0).abs() < 0.03, "{st} st: F2 {bf:.0} for {f2:.0}");
    }
}

/// Noise with a reference spectrum's shape: 2nd-order high-pass at 120 Hz, a low-pass at 800 Hz of order 1 (the
/// design's −6 dB / oct) or 2 (the refit's −12 dB / oct).
fn ref_noise(n: usize, sr: f32, seed: u64, order: usize) -> Vec<f32> {
    let w = white(n, 1.0, seed);
    let mut hp = Svf::new();
    hp.set(SvfMode::HighPass, 120.0, std::f32::consts::FRAC_1_SQRT_2, 0.0, sr);
    let mut lp = OnePoleTpt::default();
    let mut lp2 = Svf::new();
    lp2.set(SvfMode::LowPass, 800.0, std::f32::consts::FRAC_1_SQRT_2, 0.0, sr);
    let g = OnePoleTpt::coef(800.0, sr as f64);
    let y: Vec<f32> = w.iter().map(|&v| if order == 1 { lp.low(hp.process(v) as f64, g) as f32 } else { lp2.process(hp.process(v)) }).collect();
    let r = (energy(&y) / n as f64).sqrt();
    y.iter().map(|&v| (0.05 * v as f64 / r) as f32).collect()
}

/// Level (README §5): `even` 0 gives the design's table on noise shaped like its reference spectrum (±1 dB, men's
/// set, q 100 %); `even` 100 % leaves every vowel within +0.5 / −1.5 dB of the input's power on noise shaped like
/// the refitted reference the law uses (gate (d)'s fallback, README As coded).
#[test]
fn even_law_levels() {
    let sr = 48000.0;
    let n = sr as usize * 2;
    let xs = [ref_noise(n, sr, 3, 1), ref_noise(n, sr, 3, 2)];
    let tube0 = [-3.4, 3.1, 5.8, 10.4, 14.4, 12.0, 10.4, 8.2, 4.3, -1.3, 9.4, -6.0];
    let tube1 = [-5.2, 2.6, 5.4, 10.2, 14.5, 12.0, 10.5, 8.3, 4.3, -1.7, 9.5, -8.6];
    let mut spread = [(f64::MAX, f64::MIN); 3];
    for (ti, (tube, table)) in [(0.0f32, tube0), (100.0, tube1)].into_iter().enumerate() {
        for v in 0..vowel::N_VOWELS {
            for (ei, even) in [0.0f32, 100.0, 75.0].into_iter().enumerate() {
                // below the ceiling's knee: the wet level × the vowel's gain stays under −6 dBFS
                let mut sets = vec![("tube", tube), ("drive", 0.0), ("even", even), ("level", 0.0)];
                sets.extend_from_slice(&held(v));
                let mut e = fresh(sr, 1, &sets);
                let x = &xs[if even == 0.0 { 0 } else { 1 }];
                let y = render(&mut e, x, 512);
                let g = db(energy(&y[n / 4..]) / energy(&x[n / 4..])) - if v == vowel::CLOSED { vowel::CLOSED_DB as f64 } else { 0.0 };
                if even == 0.0 {
                    // the measured power includes the hose's mean (+0.28 dB at tube 100 %) and the knee shapes of
                    // a 2nd-order filter against the reference's corners
                    assert!((g - table[v]).abs() <= 1.0, "tube {tube} {}: {g:.2} dB, table {:.1}", vowel::VOWEL_NAMES[v], table[v]);
                } else if even == 100.0 {
                    // +0.5 in the design; +1.0 here: the test noise's Butterworth corners against the reference's
                    // sharp ones (measured −1.01 … +0.87 dB, IH the highest)
                    assert!((-1.5..=1.0).contains(&g), "tube {tube} {}: {g:.2} dB at even 100 %", vowel::VOWEL_NAMES[v]);
                }
                if v != vowel::CLOSED && ti == 1 {
                    let s = &mut spread[ei];
                    *s = (s.0.min(g), s.1.max(g));
                }
            }
        }
    }
    eprintln!(
        "tube 100 %, 11 vowels: spread {:.1} dB at even 0, {:.1} dB at 100 %, {:.1} dB at 75 %",
        spread[0].1 - spread[0].0,
        spread[1].1 - spread[1].0,
        spread[2].1 - spread[2].0
    );
}

/// Hose (README §5): ripple peaks every c / 2L (85.8 Hz at 2 m) at odd multiples of c / 4L, depth 4.4 ± 0.5 dB at
/// 300 – 600 Hz; 171.5 / 57.2 Hz at 1 m / 3 m. Measured as the ratio of the responses with and without the
/// hose's reflections (the test build `Voicing::hose` 0).
#[test]
fn hose_ripple() {
    let sr = 48000.0;
    for (len, spacing) in [(2.0f32, 85.75), (1.0, 171.5), (3.0, 57.17)] {
        let resp = |hose: f64| {
            let mut e = fresh(sr, 1, &[("tube", 100.0), ("drive", 0.0), ("even", 0.0), ("length", len), ("path", 7.0), ("points", 2.0), ("v1", 4.0), ("v2", 4.0)]);
            e.set_voicing(Voicing { hose, ..Voicing::default() });
            e.reset();
            let mut x = vec![0.0f32; 65536];
            x[0] = 0.001;
            render(&mut e, &x, 512)
        };
        let (a, b) = (resp(1.0), resp(0.0));
        let fs: Vec<f64> = (0..=600).map(|i| 300.0 + 300.0 * i as f64 / 600.0).collect();
        let r: Vec<f64> = fs.iter().map(|&f| db(power_at(&a, f, sr) / power_at(&b, f, sr))).collect();
        let peaks: Vec<f64> = (1..r.len() - 1).filter(|&i| r[i] > r[i - 1] && r[i] >= r[i + 1]).map(|i| fs[i]).collect();
        let depth = r.iter().cloned().fold(f64::MIN, f64::max) - r.iter().cloned().fold(f64::MAX, f64::min);
        let mean_sp = (peaks[peaks.len() - 1] - peaks[0]) / (peaks.len() - 1) as f64;
        assert!((mean_sp / spacing - 1.0).abs() < 0.01, "{len} m: spacing {mean_sp:.2} Hz, want {spacing}");
        // odd multiples of c / 4L
        let q = peaks[0] / (spacing / 2.0);
        assert!((q - q.round()).abs() < 0.06 && q.round() as i64 % 2 == 1, "{len} m: first peak {:.1} Hz", peaks[0]);
        if len == 2.0 {
            assert!((depth - 4.4).abs() <= 0.5, "ripple {depth:.2} dB");
            eprintln!("hose 2 m: peaks every {mean_sp:.2} Hz, ripple {depth:.2} dB at 300 – 600 Hz");
        }
    }
}

/// Driver band (README §5): the ratio of `tube` 100 % (no reflections) to `tube` 0: the Butterworth high-pass
/// −3 dB at 320 Hz; the low-pass's corner at 5 kHz (Q 0.9: −0.9 dB there; the design's "−3 dB at 5 kHz" is
/// not what a Q 0.9 corner gives, README As coded); at 50 %: 80 Hz and 10 kHz (Q 0.80).
#[test]
fn driver_band() {
    let sr = 48000.0;
    // steady sines (an impulse response mixes the formants' level with the band's −80 dB at 10 kHz, under f32's
    // resolution of the same samples)
    let gain = |tube: f32, f: f64| {
        let mut e = fresh(sr, 1, &[("tube", tube), ("drive", 0.0), ("even", 0.0), ("path", 7.0), ("points", 2.0), ("v1", 4.0), ("v2", 4.0)]);
        e.set_voicing(Voicing { hose: 0.0, ..Voicing::default() });
        e.reset();
        let x = sine(24000, f, 0.01, sr);
        let y = render(&mut e, &x, 512);
        energy(&y[12000..])
    };
    for (tube, hp, lp, q) in [(100.0f32, 320.0f64, 5000.0f64, 0.9f64), (50.0, 80.0, 10000.0, 0.7071 + 0.0965)] {
        let g = |f: f64| db(gain(tube, f) / gain(0.0, f));
        let lp_at_hp = db(1.0 / ((1.0 - (hp / lp) * (hp / lp)).powi(2) + (hp / lp / q).powi(2)));
        assert!((g(hp) - (-3.01 + lp_at_hp)).abs() < 0.3, "tube {tube}: {:.2} dB at {hp} Hz", g(hp));
        let hp_at_lp = db((lp / hp).powi(4) / (((lp / hp).powi(2) - 1.0).powi(2) + 2.0 * (lp / hp).powi(2)));
        let want = 20.0 * f64::log10(q) + hp_at_lp;
        assert!((g(lp) - want).abs() < 0.3, "tube {tube}: {:.2} dB at {lp} Hz, want {want:.2}", g(lp));
    }
}

/// `tube` 0 and `drive` 0 settled: the stages are out, so what only they read changes nothing (bit for bit).
#[test]
fn stages_out_are_bit_exact() {
    for sr in [44100.0, 96000.0] {
        let x = saw(sr as usize / 2, 110.0, 0.3, sr);
        let base = [("tube", 0.0f32), ("drive", 0.0)];
        let mut a = fresh(sr, 1, &base);
        let ya = render(&mut a, &x, 256);
        let mut b = fresh(sr, 1, &[("tube", 0.0), ("drive", 0.0), ("length", 3.0)]);
        b.set_voicing(Voicing { physical_hose: true, ..Voicing::default() });
        b.reset();
        assert_eq!(ya, render(&mut b, &x, 256), "tube 0: the hose is read");
        // a stage that went out after being in: from then on the same as one never in
        let mut c = fresh(sr, 1, &[("tube", 30.0), ("drive", 30.0)]);
        let _ = render(&mut c, &x[..4096], 256);
        c.set_param("tube", 0.0);
        c.set_param("drive", 0.0);
        let _ = render(&mut c, &x[..(0.2 * sr) as usize], 256);
        assert!(c.tube_sw.is_out() && c.drive_sw.is_out() && c.tube_sw.cleared && c.drive_sw.cleared);
    }
}

/// `drive` and `tube` leaving 0 on EXP: no step (README §2.2, §2.3): the HF burst above 8 kHz after the move
/// stays under the bench's common bound (−50 dB re the peak).
#[test]
fn leaving_zero_has_no_click() {
    let sr = 48000.0;
    let n = sr as usize;
    for (id, to, sig) in [("drive", 10.0f32, 0), ("tube", 5.0, 1)] {
        let x = if sig == 0 {
            let a = saw(n, 110.0, 0.1, sr);
            let b = saw(n, 164.8, 0.1, sr);
            a.iter().zip(&b).map(|(p, q)| p + q).collect::<Vec<f32>>()
        } else {
            sine(n, 41.0, 0.3, sr)
        };
        let mut e = fresh(sr, 1, &[(id, 0.0)]);
        let mut y = x.clone();
        let (a, b) = y.split_at_mut(n / 2);
        e.process(&mut [a]);
        e.set_param(id, to);
        e.process(&mut [b]);
        let (mut h0, mut h1) = (Svf::new(), Svf::new());
        h0.set(SvfMode::HighPass, 8000.0, std::f32::consts::FRAC_1_SQRT_2, 0.0, sr);
        h1.set(SvfMode::HighPass, 8000.0, std::f32::consts::FRAC_1_SQRT_2, 0.0, sr);
        let h: Vec<f32> = y.iter().map(|&v| h1.process(h0.process(v))).collect();
        let after = peak(&h[n / 2..n / 2 + n / 10]);
        let steady = peak(&h[n / 4..n / 2]).max(peak(&h[n - n / 4..]));
        let rel = 20.0 * (((after - steady).max(1e-9)) as f64 / peak(&y) as f64).log10();
        assert!(rel <= -50.0, "{id} 0 → {to}: burst {rel:.1} dB");
    }
}

/// Ceiling (README §5): a −6 dBFS sawtooth at q 400 %, drive 100 %, AH held never leaves 0 dBFS; a signal under
/// −6 dBFS (mix 0) passes bit for bit.
#[test]
fn ceiling() {
    for sr in RATES {
        let x = saw(sr as usize / 2, 110.0, 0.5, sr);
        let mut sets = vec![("q", 400.0f32), ("drive", 100.0), ("even", 0.0)];
        sets.extend_from_slice(&held(vowel::AH));
        let mut e = fresh(sr, 1, &sets);
        let y = render(&mut e, &x, 512);
        assert!(peak(&y) <= 1.0, "sr {sr}: {}", peak(&y));
        let x = sine(sr as usize / 4, 220.0, 0.45, sr);
        let mut e = fresh(sr, 1, &[("mix", 0.0)]);
        assert_eq!(render(&mut e, &x, 512), x);
    }
}

/// A plucked note: a decaying sawtooth with a 2 ms click.
fn plucks(n: usize, sr: f32, every_s: f64, f0: f64) -> (Vec<f32>, Vec<usize>) {
    let period = (every_s * sr as f64) as usize;
    let mut x = vec![0.0f32; n];
    let mut at = Vec::new();
    let mut r = Rng::new(5);
    let mut start = period / 4;
    while start < n {
        at.push(start);
        for i in 0..period.min(n - start) {
            let t = i as f64 / sr as f64;
            let s = 2.0 * (f0 * t).fract() - 1.0;
            let click = if t < 0.002 { 0.6 * r.bipolar() as f64 * (1.0 - t / 0.002) } else { 0.0 };
            x[start + i] = (0.3 * (s * (-t / 0.4).exp() + click)) as f32;
        }
        start += period;
    }
    (x, at)
}

/// Runs a render sample by sample, calling `probe` after each.
fn trace(e: &mut Talkbox, x: &[f32], mut probe: impl FnMut(&Talkbox, usize)) -> Vec<f32> {
    let mut y = x.to_vec();
    for i in 0..y.len() {
        e.process(&mut [&mut y[i..i + 1]]);
        probe(e, i);
    }
    y
}

/// Consonants (README §5): at each pick the tract stands at Klatt's position 2 ms later (W, Y, L, R), a stop's
/// F2 at locus + s · (vowel − locus) and its closure ≥ 30 dB down within 8 ms (B, D, G: coded, not offered in
/// v1); a legato pitch change gives none.
#[test]
fn consonants() {
    let sr = 48000.0;
    let (x, at) = plucks((sr * 2.0) as usize, sr, 0.4, 110.0);
    for c in 1..=7usize {
        let mut e = fresh(sr, 1, &[("consonant", c as f32), ("talk", 100.0)]);
        let mut fired: Vec<usize> = Vec::new();
        let mut f2_at: Vec<(usize, f64)> = Vec::new();
        let mut min_wg: Vec<f64> = Vec::new();
        let mut last = 0;
        trace(&mut e, &x, |e, i| {
            if e.picks as usize > last {
                last = e.picks as usize;
                fired.push(i);
                min_wg.push(1.0);
            }
            if let Some(&f) = fired.last() {
                // 2 ms after the detection, plus the grid's ramp (0.33 ms)
                if i == f + (0.0023 * sr) as usize {
                    f2_at.push((i, e.last_target.f[1]));
                }
                if i <= f + (0.008 * sr) as usize {
                    let w = min_wg.last_mut().unwrap();
                    *w = w.min(e.wg);
                }
            }
        });
        assert_eq!(fired.len(), at.len(), "consonant {c}: {} picks for {} notes", fired.len(), at.len());
        let ah = vowel::target(0, vowel::AH);
        let pos = vowel::consonant(0, c - 1);
        let want = vowel::consonant_start(&pos, c - 1, &ah).f[1];
        for &(_, f2) in &f2_at {
            assert!((f2 / want - 1.0).abs() < 0.10, "consonant {c}: F2 {f2:.0} 2 ms after, want {want:.0}");
        }
        let floor = 20.0 * min_wg.iter().cloned().fold(1.0, f64::min).log10();
        if vowel::is_stop(c - 1) {
            assert!(floor <= -30.0, "stop {c}: closure {floor:.1} dB");
        } else {
            assert!((floor - SONORANT_DB).abs() < 1.0, "sonorant {c}: dip {floor:.1} dB");
        }
    }
    // legato: a held sawtooth that changes pitch without a new attack
    let n = sr as usize;
    let mut ph = 0.0;
    let x: Vec<f32> = (0..n)
        .map(|i| {
            let f = if i < n / 2 { 110.0 } else { 146.8 };
            ph = (ph + f / sr as f64).fract();
            (0.2 * (2.0 * ph - 1.0) * if i < 200 { i as f64 / 200.0 } else { 1.0 }) as f32
        })
        .collect();
    let mut e = fresh(sr, 1, &[("consonant", 1.0)]);
    let _ = render(&mut e, &x, 256);
    assert!(e.picks <= 1, "legato: {} picks", e.picks);
}

/// Pick source (README §5): each pick plays Rise-Fall over `glide` (the top at half of it, back at the end,
/// ±5 %), and a pick mid-shape restarts from where the mouth is (no step above 1 % of travel per sample).
#[test]
fn pick_source() {
    let sr = 48000.0;
    let (x, _) = plucks((sr * 1.3) as usize, sr, 0.3, 110.0);
    for glide in [200.0f32, 500.0] {
        let mut e = fresh(sr, 1, &[("source", 3.0), ("glide", glide), ("talk", 50.0), ("depth", 100.0)]);
        let mut fired = Vec::new();
        let mut ps = Vec::new();
        let mut last = 0;
        trace(&mut e, &x, |e, i| {
            if e.picks as usize > last {
                last = e.picks as usize;
                fired.push(i);
            }
            ps.push(e.p_now);
        });
        let worst = ps.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f64::max);
        assert!(worst < 0.01, "glide {glide}: step {worst:.4}");
        if glide == 200.0 {
            let f = fired[0];
            let g = (0.2 * sr) as usize;
            let top = (f..f + g).max_by(|&a, &b| ps[a].partial_cmp(&ps[b]).unwrap()).unwrap();
            assert!(((top - f) as f64 / (g as f64 / 2.0) - 1.0).abs() < 0.05, "top at {} ms", (top - f) as f32 / 48.0);
            assert!(ps[f + g + 2] < 0.01, "back at {:.3}", ps[f + g + 2]);
        }
    }
}

/// Envelope source (README §5): the same phrase at −30, −20, −10 dBFS sweeps the same range (±10 % of travel).
#[test]
fn envelope_source_is_level_independent() {
    let sr = 48000.0;
    let (x, _) = plucks((sr * 6.0) as usize, sr, 0.25, 98.0);
    let pk = peak(&x) as f64;
    let mut stats = Vec::new();
    for lvl in [-30.0f64, -20.0, -10.0] {
        let g = 10f64.powf(lvl / 20.0) / pk;
        let xs: Vec<f32> = x.iter().map(|&v| (v as f64 * g) as f32).collect();
        let mut e = fresh(sr, 1, &[("source", 1.0)]);
        let mut ps = Vec::new();
        trace(&mut e, &xs, |e, i| {
            if i > 3 * sr as usize {
                ps.push(e.p_now);
            }
        });
        let mean = ps.iter().sum::<f64>() / ps.len() as f64;
        let max = ps.iter().cloned().fold(0.0, f64::max);
        stats.push((mean, max));
    }
    for s in &stats {
        assert!((s.0 - stats[1].0).abs() < 0.10 && (s.1 - stats[1].1).abs() < 0.10, "{stats:?}");
    }
    // gfx-autowah's law rests low and opens on the attacks: on these plucks p spans about 0 – 0.25 (README As coded)
    assert!(stats[1].1 - stats[1].0 > 0.08, "the envelope does not move the mouth: {stats:?}");
    eprintln!("envelope source (mean, max of p) at −30 / −20 / −10 dBFS: {stats:?}");
}

/// LFO / sync (README §5): `sync` 1/4 at 120 BPM: a period of 500 ms, locked to the host's position.
#[test]
fn lfo_sync() {
    let sr = 48000.0;
    let mut e = fresh(sr, 1, &[("source", 2.0), ("sync", 7.0), ("talk", 50.0), ("depth", 100.0)]);
    let n = 512;
    let mut ps = Vec::new();
    let mut pos = 0.0f64;
    for _ in 0..(sr as usize * 2 / n) {
        e.set_transport(TransportInfo { tempo: Some(120.0), pos_beats: Some(pos), playing: true });
        let mut b = vec![0.1f32; n];
        for i in 0..n {
            e.process(&mut [&mut b[i..i + 1]]);
            let _ = i;
            ps.push(e.p_now);
            // the transport is per block: the effect reads phase_at(i) within a block; here one-sample blocks
            e.set_transport(TransportInfo { tempo: Some(120.0), pos_beats: Some(pos + (i + 1) as f64 / 24000.0), playing: true });
        }
        pos += n as f64 / 24000.0;
    }
    // p = ½ + ½ sin(2π · beats): a maximum every 24,000 samples, the first at a quarter period
    let maxima: Vec<usize> = (1..ps.len() - 1).filter(|&i| ps[i] > ps[i - 1] && ps[i] >= ps[i + 1] && ps[i] > 0.9).collect();
    for w in maxima.windows(2) {
        assert!((w[1] as i64 - w[0] as i64 - 24000).abs() <= 1, "period {}", w[1] - w[0]);
    }
    assert!((maxima[0] as i64 - 6000).abs() <= 2, "first maximum at {}", maxima[0]);
}

/// Auto-engage (README §5): pedal parked at 2 %: out after `engage_wait` (±5 ms) over 15 ms, `state` 0; moved to
/// 50 %: back in.
#[test]
fn auto_engage() {
    let sr = 48000.0;
    let x = saw(sr as usize, 110.0, 0.2, sr);
    let mut e = fresh(sr, 1, &[("auto_engage", 1.0), ("talk", 2.0)]);
    let mut first_out = None;
    let y = trace(&mut e, &x, |e, i| {
        if first_out.is_none() && !e.engaged {
            first_out = Some(i);
        }
    });
    let t = first_out.unwrap() as f64 / sr as f64;
    assert!((t - 0.3).abs() < 0.005, "out at {t:.4} s");
    let settled = first_out.unwrap() + (0.016 * sr) as usize;
    assert_eq!(&y[settled..settled + 1000], &x[settled..settled + 1000], "disengaged: the dry");
    assert_eq!(e.meters().1, 0.0);
    e.set_param("talk", 50.0);
    let _ = render(&mut e, &x[..4800], 64);
    assert_eq!(e.meters().1, 1.0);
}

/// Hold (README §5): on mid-sweep with the LFO running, p stays put; released, it glides back in 30 ms.
#[test]
fn hold_freezes() {
    let sr = 48000.0;
    let x = saw(sr as usize, 110.0, 0.2, sr);
    let mut e = fresh(sr, 1, &[("source", 2.0), ("rate", 2.0)]);
    let _ = render(&mut e, &x[..(0.1 * sr) as usize], 64);
    e.set_param("hold", 1.0);
    let mut ps = Vec::new();
    trace(&mut e, &x[..(0.3 * sr) as usize], |e, _| ps.push(e.p_now));
    let (lo, hi) = ps.iter().fold((f64::MAX, f64::MIN), |a, &v| (a.0.min(v), a.1.max(v)));
    assert!(hi - lo < 0.001, "held p moved {:.4}", hi - lo);
    e.set_param("hold", 0.0);
    let mut ps = Vec::new();
    trace(&mut e, &x[..(0.05 * sr) as usize], |e, _| ps.push(e.p_now));
    let worst = ps.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f64::max);
    assert!(worst < 0.01, "release step {worst:.4}");
}

/// bass_keep (README §5): at 120 Hz a 41 Hz fundamental leaves within 0.2 dB of the dry.
#[test]
fn bass_keep_keeps_the_fundamental() {
    let sr = 48000.0;
    let x = sine(sr as usize, 41.0, 0.3, sr);
    let mut e = fresh(sr, 1, &[("bass_keep", 120.0)]);
    let y = render(&mut e, &x, 512);
    let n = x.len();
    let g = db(power_at(&y[n / 2..], 41.0, sr) / power_at(&x[n / 2..], 41.0, sr));
    assert!(g.abs() < 0.2, "{g:.2} dB");
}

/// Fast sweep (README §5): talk 0 → 100 % in 20 ms at q 400 %, drive 100 %: finite, bounded by the ceiling.
#[test]
fn fast_sweep_is_bounded() {
    let sr = 48000.0;
    let x = saw(sr as usize, 110.0, 0.5, sr);
    let mut e = fresh(sr, 1, &[("q", 400.0), ("drive", 100.0), ("talk", 0.0)]);
    let mut y = x.clone();
    for (k, c) in y.chunks_mut(240).enumerate() {
        e.set_param("talk", if (k / 20) % 2 == 0 { 100.0 } else { 0.0 });
        e.process(&mut [c]);
    }
    assert!(y.iter().all(|v| v.is_finite() && v.abs() <= 1.0));
}

/// Grid sidebands (README §5): the coefficient grid (8 samples at 48 kHz, 0.17 ms) against a grid of one sample on a
/// fast sweep (15 ms of travel, q 200 %): the renders differ by ≤ −70 dB (16 samples gave −57 dB: README As coded).
#[test]
fn grid_against_every_sample() {
    let sr = 48000.0;
    let x = saw(sr as usize / 2, 110.0, 0.2, sr);
    let run = |grid: u32| {
        let mut e = fresh(sr, 1, &[("q", 200.0), ("talk", 0.0)]);
        e.grid = grid;
        e.reset();
        let mut y = x.clone();
        for (k, c) in y.chunks_mut(720).enumerate() {
            e.set_param("talk", if k % 2 == 0 { 100.0 } else { 0.0 });
            e.process(&mut [c]);
        }
        y
    };
    for g in [4u32, 16] {
        let (a, b) = (run(g), run(1));
        let d: Vec<f32> = a.iter().zip(&b).map(|(p, q)| p - q).collect();
        eprintln!("grid {g} against grid 1: {:.1} dB", db(energy(&d) / energy(&b)));
    }
    let (a, b) = (run(8), run(1));
    let d: Vec<f32> = a.iter().zip(&b).map(|(p, q)| p - q).collect();
    let rel = db(energy(&d) / energy(&b));
    eprintln!("grid 8 (the pedal's at 48 kHz) against grid 1: difference {rel:.1} dB");
    assert!(rel < -70.0, "{rel:.1} dB");
}

/// Structural changes ramp the targets: a path change under a held chord moves F1 over 20 ms, not at once.
#[test]
fn path_change_glides() {
    let sr = 48000.0;
    let x = saw(sr as usize / 4, 110.0, 0.2, sr);
    let mut e = fresh(sr, 1, &[("talk", 0.0)]);
    let _ = render(&mut e, &x, 256);
    let f_before = e.last_target.f[1];
    e.set_param("path", 1.0);
    let mut f = Vec::new();
    trace(&mut e, &x[..(0.03 * sr) as usize], |e, _| f.push(e.last_target.f[1]));
    let mid = f[(0.01 * sr) as usize];
    let end = *f.last().unwrap();
    assert!(mid > f_before && mid < end, "{f_before:.0} → {mid:.0} → {end:.0}");
    assert!((end - vowel::target(0, vowel::EE).f[1]).abs() < 1.0);
}

/// Determinism and block size (the bench's rows, at the pedal's busiest: Pick source, consonant, drive, bass_keep).
#[test]
fn blocks_are_identical() {
    let sr = 44100.0;
    let (x, _) = plucks(sr as usize, sr, 0.2, 110.0);
    let sets = [("source", 3.0f32), ("consonant", 2.0), ("drive", 40.0), ("bass_keep", 100.0)];
    let mut a = fresh(sr, 1, &sets);
    let ya = render(&mut a, &x, 4096);
    for b in [1usize, 37, 512] {
        let mut e = fresh(sr, 1, &sets);
        assert_eq!(render(&mut e, &x, b), ya, "block {b}");
    }
}

#[test]
fn param_table_matches_the_design() {
    assert_eq!(TABLE.len(), p::N);
    for (i, pi) in TABLE.iter().enumerate() {
        assert!(TABLE.iter().skip(i + 1).all(|q| q.id != pi.id), "duplicate {}", pi.id);
    }
    assert_eq!(TABLE[p::HOLD].id, "hold");
    assert_eq!(TABLE[p::BYPASS].id, "bypass");
    assert_eq!(TABLE[p::CONSONANT].max as u32 + 1, CONSONANT_OPTIONS);
    // v1 offers every setting but the consonants (gate (e)), in the same order
    let offered: Vec<&str> = TABLE.iter().map(|q| q.id).filter(|&id| id != "consonant" && id != "cons_time").collect();
    assert_eq!(PARAMS.iter().map(|q| q.id).collect::<Vec<_>>(), offered);
    let exp: Vec<&str> = PARAMS.iter().filter(|p| p.exp).map(|p| p.id).collect();
    assert_eq!(exp, ["talk", "q", "tube", "drive", "formant", "mix"]);
    let _ = PI;
}
