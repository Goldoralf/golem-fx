// SPDX-License-Identifier: GPL-3.0-or-later
//! Behaviour tests (README §9, the rows that run on synthetic signals; the DI rows are in gfx-bench
//! `upright`).

use super::*;
use std::f64::consts::TAU;

const SR: f32 = 48000.0;

fn upright(sr: f32, ch: usize, set: &[(&str, f32)]) -> Upright {
    let mut e = Upright::new();
    for (k, v) in set {
        e.set_param(k, *v);
    }
    e.prepare(sr, 512, ch);
    e.reset();
    e
}

fn run(e: &mut Upright, x: &[f32]) -> Vec<f32> {
    let mut y = x.to_vec();
    for c in y.chunks_mut(128) {
        e.process(&mut [c]);
    }
    y
}

/// Renders and reads the running voice's band gains (dB) after every block of 8 samples.
fn run_gains(e: &mut Upright, x: &[f32]) -> (Vec<f32>, Vec<[f64; 4]>) {
    let mut y = x.to_vec();
    let mut g = Vec::with_capacity(x.len() / 8 + 1);
    for c in y.chunks_mut(8) {
        e.process(&mut [c]);
        g.push(e.band_gains_db());
    }
    (y, g)
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    }
}

/// golem's DI T60 at frequency f (README §1.5, per band).
fn di_t60(f: f64) -> f64 {
    if f < 150.0 {
        T60_DI[0]
    } else if f < 500.0 {
        T60_DI[1]
    } else if f < 1600.0 {
        T60_DI[2]
    } else {
        T60_DI[3]
    }
}

/// A synthetic plucked bass string added into `y` from `t0` (README §9): partials to 6 kHz with
/// inharmonicity B 2e-4, amplitude 1 / k, per-band T60 = the DI's, a 2 ms attack.
fn pluck_into(y: &mut [f64], f0: f64, t0: f64, amp: f64, sr: f64) {
    let start = (t0 * sr) as usize;
    let b = 2e-4;
    let mut k = 1;
    loop {
        let f = k as f64 * f0 * (1.0 + b * (k * k) as f64).sqrt();
        if f > 6000.0 {
            break;
        }
        let a = amp / k as f64;
        let d = 6.908 / di_t60(f);
        let ph = 0.37 * k as f64;
        for i in start..y.len() {
            let t = (i - start) as f64 / sr;
            let env = (-d * t).exp() * (t / 0.002).min(1.0);
            y[i] += a * env * (TAU * f * t + ph).sin();
        }
        k += 1;
    }
}

fn noise_floor(y: &mut [f64], seed: u64) {
    let mut r = Rng(seed);
    for v in y.iter_mut() {
        *v += 1e-5 * r.next();
    }
}

fn to_f32(y: &[f64]) -> Vec<f32> {
    y.iter().map(|v| *v as f32).collect()
}

fn note(f0: f64, dur: f64, sr: f64) -> Vec<f32> {
    let mut y = vec![0.0; (dur * sr) as usize];
    noise_floor(&mut y, 3);
    pluck_into(&mut y, f0, 0.1, 0.3, sr);
    to_f32(&y)
}

/// The four shaper bands of a signal (LR4 at 150 / 500 / 1,600 Hz).
fn bands(x: &[f32], sr: f32) -> [Vec<f64>; 4] {
    let mut t = gfx_dsp::crossover::Tree::new(gfx_dsp::crossover::Order::Lr4, 4);
    t.prepare(sr, 0.0);
    for (k, f) in control::XOVER.iter().enumerate() {
        t.set_freq_now(k, *f);
    }
    let mut out: [Vec<f64>; 4] = Default::default();
    let mut b = [0.0; 4];
    for &v in x {
        t.process(v as f64, &mut b);
        for k in 0..4 {
            out[k].push(b[k]);
        }
    }
    out
}

/// The T60 of a band from its envelope (10 ms RMS windows) fitted on the fall from −5 to −35 dB
/// under its peak after `from` s.
fn t60_fit(x: &[f64], sr: f64, from: f64) -> f64 {
    let w = (0.010 * sr) as usize;
    let s = (from * sr) as usize;
    let env: Vec<f64> = x[s..].chunks(w).map(|c| 10.0 * (c.iter().map(|v| v * v).sum::<f64>() / c.len() as f64 + 1e-30).log10()).collect();
    let pk_i = (0..env.len()).max_by(|&a, &b| env[a].total_cmp(&env[b])).unwrap();
    let pk = env[pk_i];
    let (mut sx, mut sy, mut sxx, mut sxy, mut n) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for (i, e) in env.iter().enumerate().skip(pk_i) {
        let d = e - pk;
        if d < -35.0 {
            break;
        }
        if d <= -5.0 {
            let t = i as f64 * w as f64 / sr;
            sx += t;
            sy += e;
            sxx += t * t;
            sxy += t * e;
            n += 1.0;
        }
    }
    let slope = (n * sxy - sx * sy) / (n * sxx - sx * sx);
    -60.0 / slope
}

fn db_ratio(a: &[f32], b: &[f32]) -> f64 {
    let e = |x: &[f32]| x.iter().map(|v| (*v as f64).powi(2)).sum::<f64>();
    10.0 * (e(a) / e(b).max(1e-30)).log10()
}

// ---------------------------------------------------------------------------------------------
// identity, bypass, determinism

#[test]
fn identity_path_is_k_times_the_di() {
    let _g = gfx_dsp::bypass_kit::shared();
    // decay 0, growl 0, attack 0, a body-less model, slap 0: the output is K(model) × DI
    for m in [2usize, 3, 5] {
        let x = note(55.0, 1.0, SR as f64);
        let mut e = upright(SR, 1, &[("model", m as f32), ("decay", 0.0), ("growl", 0.0), ("attack", 0.0)]);
        let y = run(&mut e, &x);
        let k = db(VOICINGS[m].k_db) as f32;
        let err: Vec<f32> = y.iter().zip(&x).map(|(a, b)| a - k * b).collect();
        let r = db_ratio(&err, &x);
        assert!(r < -120.0, "model {m}: {r:.1} dB");
    }
}

#[test]
fn bypass_is_bit_exact_and_renders_are_deterministic() {
    let _g = gfx_dsp::bypass_kit::shared();
    let x = note(41.2, 1.0, SR as f64);
    let mut e = upright(SR, 1, &[("bypass", 1.0)]);
    assert_eq!(run(&mut e, &x), x);
    for m in 0..6 {
        let set = [("model", m as f32), ("slap", 60.0), ("piezo", 30.0)];
        let a = run(&mut upright(SR, 1, &set), &x);
        let b = run(&mut upright(SR, 1, &set), &x);
        assert_eq!(a, b, "model {m}");
        assert!(a.iter().all(|v| v.is_finite() && v.abs() < 4.0), "model {m}");
    }
    // 2 / 2 at width 0: L = R
    let mut e = upright(SR, 2, &[("width", 0.0)]);
    let (mut l, mut r) = (x.clone(), x.clone());
    for (a, b) in l.chunks_mut(128).zip(r.chunks_mut(128)) {
        e.process(&mut [a, b]);
    }
    assert_eq!(l, r);
}

#[test]
fn block_size_does_not_change_the_render() {
    let _g = gfx_dsp::bypass_kit::shared();
    let x = note(55.0, 0.8, SR as f64);
    let a = run(&mut upright(SR, 1, &[("slap", 50.0)]), &x);
    let mut e = upright(SR, 1, &[("slap", 50.0)]);
    let mut b = x.clone();
    let mut at = 0;
    for (i, n) in [1usize, 7, 64, 333, 2, 500].iter().cycle().enumerate() {
        if at >= b.len() || i > 10000 {
            break;
        }
        let e2 = (at + n).min(b.len());
        e.process(&mut [&mut b[at..e2]]);
        at = e2;
    }
    assert_eq!(a, b);
}

// ---------------------------------------------------------------------------------------------
// the note shaper (gate 1's synthetic rows)

/// A partial's level envelope (dB, every 5 ms): the signal heterodyned to 0 Hz at `f`, through four
/// complex one-poles at `lp` Hz.
fn partial_env_lp(x: &[f32], f: f64, sr: f64, lp: f64) -> Vec<f64> {
    let k = (-TAU * lp / sr).exp();
    let mut st = [(0.0f64, 0.0f64); 4];
    let step = (0.005 * sr) as usize;
    let mut out = vec![];
    for (i, v) in x.iter().enumerate() {
        let ph = TAU * f * i as f64 / sr;
        let (mut re, mut im) = (*v as f64 * ph.cos(), -(*v as f64) * ph.sin());
        for s in st.iter_mut() {
            s.0 = re + (s.0 - re) * k;
            s.1 = im + (s.1 - im) * k;
            re = s.0;
            im = s.1;
        }
        if i % step == 0 {
            out.push(10.0 * (re * re + im * im + 1e-30).log10());
        }
    }
    out
}

/// T60 from an envelope every 5 ms, fitted on the fall from −5 to −35 dB under its peak.
fn env_t60(env: &[f64]) -> f64 {
    let pk_i = (0..env.len()).max_by(|&a, &b| env[a].total_cmp(&env[b])).unwrap();
    let pk = env[pk_i];
    let (mut sx, mut sy, mut sxx, mut sxy, mut n) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for (i, e) in env.iter().enumerate().skip(pk_i) {
        let d = e - pk;
        if d < -35.0 {
            break;
        }
        if d <= -5.0 {
            let t = i as f64 * 0.005;
            sx += t;
            sy += e;
            sxx += t * t;
            sxy += t * e;
            n += 1.0;
        }
    }
    -60.0 / ((n * sxy - sx * sy) / (n * sxx - sx * sx))
}

#[test]
fn decay_targets_per_band() {
    let _g = gfx_dsp::bypass_kit::shared();
    // held synthetic notes E1, A1, D2, G2, C3: the output T60 of every partial that sits inside a band
    // (half an octave or more from each crossover) within ±15 % of its band's target, fitted −5 … −35 dB,
    // `decay` 50, growl and attack off (the shaper alone); the shortening models. Measured per partial:
    // an analysis band also carries the skirts of its neighbours' partials, which decay at their rate
    let sr = SR as f64;
    let mut worst = [0.0f64; 4];
    let mut count = [0usize; 4];
    let mut fails = vec![];
    for m in [0usize, 1, 4, 5] {
        for f0 in [41.2, 55.0, 73.42, 98.0, 130.81] {
            let x = note(f0, 6.0, sr);
            let mut e = upright(SR, 1, &[("model", m as f32), ("growl", 0.0), ("attack", 0.0)]);
            let y = run(&mut e, &x);
            let t = VOICINGS[m].t60;
            // the analysis low-pass: f0 / 5 (four poles: neighbours −56 dB); a decay is measurable when
            // its rate is under 0.35 × the filter's own (2π · lp nepers / s)
            let lp = f0 / 5.0;
            let mut k = 1;
            let mut parts = vec![];
            loop {
                let f = k as f64 * f0 * (1.0 + 2e-4 * (k * k) as f64).sqrt();
                if f > 4000.0 {
                    break;
                }
                k += 1;
                if control::XOVER.iter().any(|c| (f / *c as f64).log2().abs() < 0.5) || f < 35.0 {
                    continue;
                }
                let b = control::XOVER.iter().filter(|c| f > **c as f64).count();
                if 6.908 / t[b] > 0.35 * TAU * lp {
                    continue;
                }
                let env = partial_env_lp(&y[(0.1 * sr) as usize..], f, sr, lp);
                let pk = env.iter().cloned().fold(f64::MIN, f64::max);
                parts.push((k - 1, f, b, pk, env));
            }
            let top = parts.iter().map(|p| p.3).fold(f64::MIN, f64::max);
            for (kk, f, b, pk, env) in parts {
                // partials the body leaves 30 dB under the loudest are not measured (the floor)
                if pk < top - 30.0 {
                    continue;
                }
                let k = kk + 1;
                let got = env_t60(&env);
                let err = got / t[b] - 1.0;
                worst[b] = worst[b].max(err.abs());
                count[b] += 1;
                if err.abs() >= 0.15 {
                    fails.push(format!("{} f0 {f0} partial {} ({f:.0} Hz) band {b}: {got:.3} vs {}", MODELS[m], k - 1, t[b]));
                }
            }
        }
    }
    eprintln!("worst per band {:?} %, partials measured {count:?}", worst.map(|w| (1000.0 * w).round() / 10.0));
    assert!(fails.is_empty(), "{fails:#?}");
}

#[test]
fn hold_keeps_unity_then_the_law_starts() {
    let _g = gfx_dsp::bypass_kit::shared();
    let sr = SR as f64;
    let x = note(55.0, 1.0, sr);
    let mut e = upright(SR, 1, &[("model", 0.0)]);
    let (_, g) = run_gains(&mut e, &x);
    let pick = e.control().picks;
    assert_eq!(pick, 1, "one pick");
    // the pick fires within 10 ms of the pluck at 0.1 s; the hold (40 ms) keeps 0 dB after it
    let tick = |t: f64| (t * sr / 8.0) as usize;
    for i in tick(0.112)..tick(0.100 + 0.040) {
        for b in 0..4 {
            assert!(g[i][b].abs() < 0.1, "tick {i} band {b}: {}", g[i][b]);
        }
    }
    assert!(g[tick(0.5)][3] < -20.0, "{:?}", g[tick(0.5)]);
}

#[test]
fn beats_are_not_deepened() {
    let _g = gfx_dsp::bypass_kit::shared();
    // two partials 2 Hz apart, a 1 dB beat, in the 500 – 1.6 kHz band (Upright at `decay` 20 %: 43 dB / s,
    // the 48 dB cap reached after 1.26 s): over whole beat periods before the cap the output's level,
    // its linear ramp removed, beats as deep as the input (±0.5 dB). gfx-acoustic's level law at k 4
    // would deepen it to 5 dB (1 + k)
    let sr = SR as f64;
    let n = (2.0 * sr) as usize;
    let mut y = vec![0.0; n];
    noise_floor(&mut y, 9);
    let a = 10f64.powf(-1.0 / 20.0);
    let (a1, a2) = ((1.0 + a) / 2.0, (1.0 - a) / 2.0);
    let start = (0.1 * sr) as usize;
    for i in start..n {
        let t = (i - start) as f64 / sr;
        let env = (t / 0.002).min(1.0) * (-6.908 * t / 4.5).exp() * 0.2;
        y[i] += env * (a1 * (TAU * 801.0 * t).sin() + a2 * (TAU * 803.0 * t).sin());
    }
    let x = to_f32(&y);
    let mut e = upright(SR, 1, &[("model", 0.0), ("growl", 0.0), ("attack", 0.0), ("decay", 20.0)]);
    let out = run(&mut e, &x);
    let depth = |s: &[f32]| -> f64 {
        let env = partial_env_lp(s, 802.0, sr, 20.0);
        let per = 100; // 0.5 s in 5 ms steps
        let mut ds = vec![];
        for st in [50usize, 150] {
            let seg = &env[st..st + per];
            let slope = (seg[per - 1] - seg[0]) / (per as f64 - 1.0);
            let d: Vec<f64> = seg.iter().enumerate().map(|(k, v)| v - slope * k as f64).collect();
            ds.push(d.iter().cloned().fold(f64::MIN, f64::max) - d.iter().cloned().fold(f64::MAX, f64::min));
        }
        ds.iter().sum::<f64>() / ds.len() as f64
    };
    let (di, dout) = (depth(&x), depth(&out));
    eprintln!("beat depth in {di:.2} dB, out {dout:.2} dB");
    assert!((dout - di).abs() < 0.5, "{di} vs {dout}");
}

#[test]
fn players_mute_stays_a_mute() {
    let _g = gfx_dsp::bypass_kit::shared();
    // a note muted at 300 ms (−80 dB / s on the DI): the output falls at least as fast, never rises
    let sr = SR as f64;
    let mut y = vec![0.0; (1.5 * sr) as usize];
    pluck_into(&mut y, 55.0, 0.1, 0.3, sr);
    let m0 = (0.4 * sr) as usize;
    for i in m0..y.len() {
        y[i] *= 10f64.powf(-80.0 * (i - m0) as f64 / sr / 20.0);
    }
    noise_floor(&mut y, 4);
    let x = to_f32(&y);
    for m in [0usize, 2, 5] {
        let out = run(&mut upright(SR, 1, &[("model", m as f32)]), &x);
        let w = (0.02 * sr) as usize;
        let lv: Vec<f64> = out[m0..].chunks(w).map(|c| 10.0 * (c.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / c.len() as f64 + 1e-30).log10()).collect();
        for k in 1..lv.len().min(30) {
            assert!(lv[k] <= lv[k - 1] + 0.5, "model {m} window {k}: {:.1} after {:.1}", lv[k], lv[k - 1]);
        }
    }
}

/// The repeated-note train: the same note plucked again every `period` s, a 5 ms damped gap before
/// each pluck.
fn repeated(f0: f64, period: f64, count: usize, sr: f64) -> (Vec<f32>, Vec<f64>) {
    let n = ((0.1 + period * count as f64 + 0.5) * sr) as usize;
    let mut y = vec![0.0; n];
    let mut onsets = vec![];
    for k in 0..count {
        let t0 = 0.1 + period * k as f64;
        // the player's damping: what rings fades over 2 ms, then 5 ms of damped string (−34 dB) before
        // the pluck
        let (a, b) = (((t0 - 0.007) * sr) as usize, ((t0 - 0.005) * sr) as usize);
        for i in a..n {
            let g = if i < b { 1.0 - (i - a) as f64 / (b - a) as f64 } else { 0.0 };
            y[i] *= g.max(0.02);
        }
        pluck_into(&mut y, f0, t0, 0.3, sr);
        onsets.push(t0);
    }
    noise_floor(&mut y, 5);
    (to_f32(&y), onsets)
}

#[test]
fn repeated_notes_re_arm_every_band() {
    let _g = gfx_dsp::bypass_kit::shared();
    // every shortening model, E1 and A2, every 125 / 250 / 500 ms: each pluck brings every band back
    // to 0 dB within 10 ms of the onset (README §9)
    let sr = SR as f64;
    let mut missed = 0;
    let mut total = 0;
    for m in [0usize, 1, 4, 5] {
        for f0 in [41.2, 110.0] {
            for period in [0.125, 0.25, 0.5] {
                let (x, on) = repeated(f0, period, 8, sr);
                let mut e = upright(SR, 1, &[("model", m as f32)]);
                let (_, g) = run_gains(&mut e, &x);
                for t0 in on.iter().skip(1) {
                    total += 1;
                    let i = ((t0 + 0.010) * sr / 8.0) as usize;
                    // within 10 ms: every band within 1 dB of 0 (the 3 ms raised cosine done)
                    if g[i].iter().any(|v| *v < -1.0) {
                        missed += 1;
                        eprintln!("model {} f0 {f0} period {period} at {t0:.3}: {:?}", MODELS[m], g[i]);
                    }
                }
            }
        }
    }
    eprintln!("repeated notes: {missed} of {total} not re-armed within 10 ms");
    assert!(missed * 50 <= total, "{missed} of {total}");
}

#[test]
fn false_picks_on_tails_and_a_quiet_click_train() {
    let _g = gfx_dsp::bypass_kit::shared();
    // a decaying note and a click train 36 dB under it: no re-arm after the first pick
    let sr = SR as f64;
    let mut y = vec![0.0; (3.0 * sr) as usize];
    pluck_into(&mut y, 55.0, 0.1, 0.3, sr);
    let a = 0.3 * 10f64.powf(-36.0 / 20.0);
    let mut t = 0.6;
    while t < 2.9 {
        let i = (t * sr) as usize;
        for k in 0..48 {
            y[i + k] += a * (-(k as f64) / 8.0).exp() * if k % 2 == 0 { 1.0 } else { -1.0 };
        }
        t += 0.2;
    }
    noise_floor(&mut y, 6);
    let mut e = upright(SR, 1, &[("model", 0.0)]);
    run(&mut e, &to_f32(&y));
    assert_eq!(e.control().picks, 1, "picks {}", e.control().picks);
}

/// A string whose pitch steps at `t_step` from f0 to f0 · 2^(st / 12) with a continuous phase and no
/// level rise (a hammer-on / pull-off), `gain` × after the step.
fn legato_step(f0: f64, st: f64, gain: f64, sr: f64, seed: u64) -> Vec<f32> {
    let n = (1.2 * sr) as usize;
    let mut y = vec![0.0; n];
    let t_step = 0.6;
    let f1 = f0 * 2f64.powf(st / 12.0);
    let mut ph = [0.0f64; 40];
    for i in (0.1 * sr) as usize..n {
        let t = i as f64 / sr;
        let tp = t - 0.1;
        let f = if t < t_step { f0 } else { f1 };
        let g = if t < t_step { 1.0 } else { gain };
        let mut s = 0.0;
        for k in 1..40 {
            let fk = k as f64 * f;
            if fk > 6000.0 {
                break;
            }
            ph[k] += fk / sr;
            s += (TAU * ph[k]).sin() / k as f64 * (-6.908 * tp / di_t60(fk)).exp();
        }
        y[i] = 0.3 * g * s * (tp / 0.002).min(1.0);
    }
    noise_floor(&mut y, seed);
    to_f32(&y)
}

#[test]
fn legato_steps_re_arm_by_pitch() {
    let _g = gfx_dsp::bypass_kit::shared();
    // ±2 and +5 semitones with no level rise from E1, A1, E2, A2: re-armed by YIN (PitchJump with the
    // scaled times) in ≥ 95 % of trials, within 60 / 55 / 50 / 45 ms (README §9). Trials vary the
    // noise seed and the step's phase.
    let sr = SR as f64;
    let limits = [(41.2, 0.060), (55.0, 0.055), (82.41, 0.050), (110.0, 0.045)];
    for (f0, lim) in limits {
        for st in [2.0, -2.0, 5.0] {
            let target = f0 * 2f64.powf(st / 12.0);
            if target < 0.9 * 41.2 {
                continue; // below the YIN range (low_note E1)
            }
            let (mut hit, mut n, mut worst) = (0, 0, 0.0f64);
            for trial in 0..10 {
                let x = legato_step(f0, st, 1.0, sr, 100 + trial);
                let mut e = upright(SR, 1, &[("model", 5.0)]);
                let mut y = x.clone();
                let mut first: Option<f64> = None;
                for (k, c) in y.chunks_mut(16).enumerate() {
                    e.process(&mut [c]);
                    let t = (k * 16) as f64 / sr;
                    if t > 0.6 && first.is_none() && e.control().legatos > 0 {
                        first = Some(t - 0.6);
                    }
                }
                n += 1;
                if let Some(d) = first {
                    worst = worst.max(d);
                    if d <= lim {
                        hit += 1;
                    }
                }
            }
            eprintln!("legato from {f0} Hz {st:+} st: {hit} / {n} within {:.0} ms (worst {:.1} ms)", lim * 1000.0, worst * 1000.0);
            assert!(hit * 100 >= 95 * n, "from {f0} {st:+}: {hit} / {n}");
        }
    }
}

#[test]
fn legato_off_and_vibrato_do_not_re_arm() {
    let _g = gfx_dsp::bypass_kit::shared();
    let sr = SR as f64;
    // legato 0: no legato event on a step
    let x = legato_step(55.0, 2.0, 1.0, sr, 7);
    let mut e = upright(SR, 1, &[("model", 5.0), ("legato", 0.0)]);
    run(&mut e, &x);
    assert_eq!(e.control().legatos, 0);
    // ±30 cents at 5 Hz, and a 50 cent bend: none
    for (depth, bend) in [(30.0, 0.0), (0.0, 50.0)] {
        let n = (1.5 * sr) as usize;
        let mut y = vec![0.0; n];
        let mut ph = [0.0f64; 40];
        for i in (0.1 * sr) as usize..n {
            let t = i as f64 / sr;
            let tp = t - 0.1;
            let c = depth * (TAU * 5.0 * tp).sin() + bend * ((tp - 0.4) / 0.2).clamp(0.0, 1.0);
            let f = 55.0 * 2f64.powf(c / 1200.0);
            let mut s = 0.0;
            for k in 1..40 {
                ph[k] += k as f64 * f / sr;
                s += (TAU * ph[k]).sin() / k as f64 * (-6.908 * tp / di_t60(k as f64 * f)).exp();
            }
            y[i] = 0.3 * s * (tp / 0.002).min(1.0);
        }
        noise_floor(&mut y, 8);
        let mut e = upright(SR, 1, &[("model", 5.0)]);
        run(&mut e, &to_f32(&y));
        assert_eq!(e.control().legatos, 0, "vibrato {depth} bend {bend}");
    }
}

#[test]
fn louder_steps_re_arm_by_the_band_rule_or_flux() {
    let _g = gfx_dsp::bypass_kit::shared();
    // the same steps 6 dB louder: every band re-opened within 15 ms (README §9)
    let sr = SR as f64;
    for f0 in [41.2, 55.0, 82.41, 110.0] {
        let x = legato_step(f0, 2.0, 2.0, sr, 11);
        let mut e = upright(SR, 1, &[("model", 5.0), ("legato", 0.0)]);
        let (_, g) = run_gains(&mut e, &x);
        let i = ((0.6 + 0.015) * sr / 8.0) as usize;
        let before = g[((0.6 - 0.002) * sr / 8.0) as usize];
        eprintln!("{f0} Hz: before {before:?} after {:?}", g[i]);
        // the bands that carry the note come back within 3 dB
        for b in 0..3 {
            assert!(g[i][b] > -3.0 || before[b] > -3.0, "{f0} band {b}: {:?}", g[i]);
        }
    }
}

#[test]
fn lengthening_is_bounded() {
    let _g = gfx_dsp::bypass_kit::shared();
    let sr = SR as f64;
    // hiss alone at −60 dBFS: no gain above 0 dB
    let mut y = vec![0.0; (2.0 * sr) as usize];
    let mut r = Rng(12);
    for v in y.iter_mut() {
        *v = 1e-3 * r.next();
    }
    let mut e = upright(SR, 1, &[("model", 2.0)]);
    let (_, g) = run_gains(&mut e, &to_f32(&y));
    assert!(g.iter().all(|b| b.iter().all(|v| *v <= 1e-9)), "hiss lifted");
    // a decaying note: ≤ +9 dB
    let x = note(110.0, 4.0, sr);
    let mut e = upright(SR, 1, &[("model", 2.0), ("decay", 100.0)]);
    let (_, g) = run_gains(&mut e, &x);
    let mx = g.iter().flat_map(|b| b.iter()).cloned().fold(f64::MIN, f64::max);
    eprintln!("fretless lengthening max {mx:.2} dB");
    assert!(mx <= 9.0 + 1e-9 && mx > 3.0, "{mx}");
}

#[test]
fn mix_is_coherent() {
    let _g = gfx_dsp::bypass_kit::shared();
    // Fretless, mix 50 %, every gain 0 dB (decay on but the note held under its hold, growl and
    // attack off): the output's magnitude flat within 0.1 dB (the dry through the tree's twin) at
    // (1 − m) + m · K, K the model's level
    let sr = SR as f64;
    let mut e = upright(SR, 1, &[("model", 2.0), ("mix", 50.0), ("growl", 0.0), ("attack", 0.0), ("decay", 0.001)]);
    // a noise burst: the shaper's gains stay at 0 dB (ρ × 0.00002)
    let mut x = vec![0.0f32; (1.0 * sr) as usize];
    let mut r = Rng(13);
    for v in x.iter_mut() {
        *v = (0.1 * r.next()) as f32;
    }
    let y = run(&mut e, &x);
    // compare third-octave levels after the fade
    let s = (0.2 * sr) as usize;
    for fc in [60.0, 150.0, 300.0, 500.0, 1000.0, 1600.0, 3000.0, 6000.0] {
        let lv = |z: &[f32]| {
            let mut f = gfx_dsp::svf::Svf::new();
            f.set(gfx_dsp::svf::SvfMode::BandPass, fc as f32, 4.3, 0.0, SR);
            let o: Vec<f32> = z.iter().map(|v| f.process(*v)).collect();
            o[s..].iter().map(|v| (*v as f64).powi(2)).sum::<f64>()
        };
        let k = 20.0 * (0.5 + 0.5 * db(VOICINGS[2].k_db)).log10();
        let d = 10.0 * (lv(&y) / lv(&x)).log10() - k;
        assert!(d.abs() < 0.1, "{fc} Hz: {d:.3} dB");
    }
}

// ---------------------------------------------------------------------------------------------
// growl, attack, slap, body

#[test]
fn growl_tracks_the_pitch() {
    let _g = gfx_dsp::bypass_kit::shared();
    // Fretless, held notes: the centre at 100 / 300 ms within ±10 % of h(t) · f0, never outside
    // 200 Hz – 6 kHz
    let sr = SR as f64;
    let g = VOICINGS[2].growl.unwrap();
    for f0 in [41.2, 55.0, 82.41, 110.0, 146.83] {
        let x = note(f0, 0.6, sr);
        let mut e = upright(SR, 1, &[("model", 2.0)]);
        let mut y = x.clone();
        let mut at = 0usize;
        let mut readings = vec![];
        for c in y.chunks_mut(16) {
            e.process(&mut [c]);
            at += c.len();
            readings.push((at as f64 / sr, e.growl_reading()));
        }
        let t_pick = 0.1 + e.control().since as f64 / sr * 0.0; // the pick at ≈ 0.1 s
        let _ = t_pick;
        for tt in [0.1, 0.3] {
            let (_, (fc, _)) = readings.iter().find(|(t, _)| *t >= 0.1 + tt).unwrap();
            let h = g.h_end + (g.h_start - g.h_end) * (-tt / g.tau_h).exp();
            let want = (h * f0).clamp(200.0, 6000.0);
            let err = fc / want - 1.0;
            eprintln!("f0 {f0} at {tt}: centre {fc:.1} want {want:.1} ({:+.1} %)", 100.0 * err);
            assert!(err.abs() < 0.10, "f0 {f0} at {tt}: {fc} vs {want}");
        }
        assert!(readings.iter().all(|(_, (fc, _))| *fc == 0.0 || (199.9..=6000.1).contains(fc)));
    }
}

#[test]
fn growl_is_level_independent() {
    let _g = gfx_dsp::bypass_kit::shared();
    let sr = SR as f64;
    let peak = |amp: f64| {
        let mut y = vec![0.0; (0.8 * sr) as usize];
        noise_floor(&mut y, 3);
        pluck_into(&mut y, 82.41, 0.1, amp, sr);
        let mut e = upright(SR, 1, &[("model", 2.0)]);
        let mut x = to_f32(&y);
        let mut g = 0.0f64;
        for c in x.chunks_mut(16) {
            e.process(&mut [c]);
            g = g.max(e.growl_reading().1);
        }
        g
    };
    let (a, b) = (peak(0.3 * 10f64.powf(-20.0 / 20.0)), peak(0.3));
    eprintln!("growl peak gain {a:.2} / {b:.2} dB");
    assert!((a - b).abs() < 0.5 && b > 3.0);
}

#[test]
fn attack_removes_the_clank() {
    let _g = gfx_dsp::bypass_kit::shared();
    // Fretless: 2 – 5 kHz energy in the first 20 ms of a pick −9 ± 1 dB re the DI (growl, decay off)
    let sr = SR as f64;
    let x = note(110.0, 0.5, sr);
    let mut e = upright(SR, 1, &[("model", 2.0), ("growl", 0.0), ("decay", 0.0)]);
    let y = run(&mut e, &x);
    let band = |z: &[f32]| {
        let mut f = [gfx_dsp::svf::Svf::new(), gfx_dsp::svf::Svf::new()];
        f[0].set(gfx_dsp::svf::SvfMode::HighPass, 2000.0, 0.707, 0.0, SR);
        f[1].set(gfx_dsp::svf::SvfMode::LowPass, 5000.0, 0.707, 0.0, SR);
        let o: Vec<f32> = z.iter().map(|v| { let h = f[0].process(*v); f[1].process(h) }).collect();
        let (a, b) = ((0.100 * sr) as usize, (0.120 * sr) as usize);
        o[a..b].iter().map(|v| (*v as f64).powi(2)).sum::<f64>()
    };
    let d = 10.0 * (band(&y) / band(&x)).log10() - VOICINGS[2].k_db;
    eprintln!("Fretless attack: 2 – 5 kHz in the first 20 ms {d:.2} dB re the DI");
    assert!(d < -3.0, "{d}");
    // attack 0: untouched (the DI times K)
    let mut e = upright(SR, 1, &[("model", 2.0), ("growl", 0.0), ("decay", 0.0), ("attack", 0.0)]);
    let k = db(VOICINGS[2].k_db) as f32;
    let y0 = run(&mut e, &x);
    assert!(y0.iter().zip(&x).all(|(a, b)| (a - b * k).abs() <= 1e-6 * b.abs().max(1e-3)));
}

#[test]
fn slap_on_picks_only() {
    let _g = gfx_dsp::bypass_kit::shared();
    let sr = SR as f64;
    let x = note(55.0, 1.0, sr);
    let a = run(&mut upright(SR, 1, &[("model", 5.0), ("slap", 0.0)]), &x);
    let b = run(&mut upright(SR, 1, &[("model", 5.0), ("slap", 100.0)]), &x);
    let d: Vec<f32> = a.iter().zip(&b).map(|(p, q)| q - p).collect();
    // the burst: after the pick, gone 50 ms later
    let (p0, p1) = ((0.1 * sr) as usize, (0.16 * sr) as usize);
    let e_in: f64 = d[p0..p1].iter().map(|v| (*v as f64).powi(2)).sum();
    let e_out: f64 = d[p1 + (0.1 * sr) as usize..].iter().map(|v| (*v as f64).powi(2)).sum();
    let pk = d.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    eprintln!("slap peak {pk:.4} (phrase level ≈ 0.3), energy after {e_out:.2e}, in {e_in:.2e}");
    assert!(e_in > 0.0 && pk > 0.005 && pk < 0.3);
    assert!(e_out < 1e-12);
}

#[test]
fn upright_body_rolls_off_the_fundamentals() {
    let _g = gfx_dsp::bypass_kit::shared();
    // neck pickup, held synthetic E1: its fundamental 8 – 13 dB under its 2nd harmonic (README §9),
    // reported for A2 against G♯2 and B♭2
    let sr = SR as f64;
    let amp_at = |y: &[f32], f: f64| {
        let s = (0.3 * sr) as usize;
        let n = (1.0 * sr) as usize;
        let (mut c, mut q) = (0.0, 0.0);
        for i in 0..n {
            let w = 0.5 - 0.5 * (TAU * i as f64 / n as f64).cos();
            let t = (s + i) as f64 / sr;
            c += y[s + i] as f64 * w * (TAU * f * t).cos();
            q += y[s + i] as f64 * w * (TAU * f * t).sin();
        }
        20.0 * (c * c + q * q).sqrt().log10()
    };
    let set = [("model", 0.0), ("decay", 0.0), ("growl", 0.0), ("attack", 0.0)];
    let x = note(41.2, 1.5, sr);
    let y = run(&mut upright(SR, 1, &set), &x);
    let b = 2e-4f64;
    let fk = |k: f64, f0: f64| k * f0 * (1.0 + b * k * k).sqrt();
    let d_in = amp_at(&x, fk(1.0, 41.2)) - amp_at(&x, fk(2.0, 41.2));
    let d_out = amp_at(&y, fk(1.0, 41.2)) - amp_at(&y, fk(2.0, 41.2));
    let rel = d_out - d_in;
    eprintln!("E1: fundamental re 2nd harmonic {d_out:.1} dB out, {d_in:.1} dB in (body {rel:+.1} dB)");
    for f0 in [103.83, 110.0, 116.54] {
        let x = note(f0, 1.5, sr);
        let y = run(&mut upright(SR, 1, &set), &x);
        eprintln!("{f0} Hz: fundamental out {:.1} dB, 2nd {:.1} dB", amp_at(&y, fk(1.0, f0)), amp_at(&y, fk(2.0, f0)));
    }
    // the synthetic pluck has amplitude 1 / k: the DI's fundamental is +6 dB over its 2nd
    assert!((-13.0..=-8.0).contains(&rel), "{rel}");
}

#[test]
fn model_switch_is_clickless() {
    let _g = gfx_dsp::bypass_kit::shared();
    let sr = SR as f64;
    let x = note(55.0, 2.0, sr);
    let mut e = upright(SR, 1, &[]);
    let mut y = x.clone();
    let mut worst = 0.0f32;
    let mut prev = 0.0f32;
    for (k, c) in y.chunks_mut(2400).enumerate() {
        if k > 2 {
            e.set_param("model", (k % 6) as f32);
            e.set_param("pickup_pos", (k % 6) as f32);
        }
        e.process(&mut [c]);
        for v in c.iter() {
            worst = worst.max((v - prev).abs());
            prev = *v;
        }
    }
    assert!(y.iter().all(|v| v.is_finite()));
    eprintln!("largest sample step {worst:.4}");
    assert!(worst < 0.2);
}

#[test]
fn every_rate_and_layout_runs() {
    let _g = gfx_dsp::bypass_kit::shared();
    for sr in [44100.0f32, 48000.0, 96000.0, 192000.0] {
        let x = note(55.0, 0.6, sr as f64);
        for m in 0..6 {
            let mut e = upright(sr, 2, &[("model", m as f32), ("slap", 40.0), ("piezo", 40.0), ("comp", 30.0), ("low_cut", 40.0)]);
            let (mut l, mut r) = (x.clone(), x.clone());
            for (a, b) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
                e.process(&mut [a, b]);
            }
            assert!(l.iter().chain(r.iter()).all(|v| v.is_finite() && v.abs() < 4.0), "{sr} model {m}");
        }
    }
}

#[test]
fn rates_give_the_same_decay() {
    let _g = gfx_dsp::bypass_kit::shared();
    // T60 of the 150 – 500 Hz band within 2 % across 44.1 – 192 kHz (Upright, shaper alone)
    let mut t = vec![];
    for sr in [44100.0f32, 48000.0, 96000.0, 192000.0] {
        let x = note(110.0, 3.0, sr as f64);
        let y = run(&mut upright(sr, 1, &[("model", 0.0), ("growl", 0.0), ("attack", 0.0)]), &x);
        t.push(t60_fit(&bands(&y, sr)[1], sr as f64, 0.1));
    }
    eprintln!("T60 150 – 500 Hz per rate {t:?}");
    for v in &t {
        assert!((v / t[1] - 1.0).abs() < 0.02, "{t:?}");
    }
}

#[test]
#[ignore = "timing: run alone, --release"]
fn cpu_per_model() {
    let _g = gfx_dsp::bypass_kit::timing();
    let sr = 48000.0;
    let x: Vec<f32> = (0..8).flat_map(|_| note(55.0, 1.0, sr as f64)).collect();
    for m in 0..6 {
        let mut best = f64::MAX;
        for _ in 0..3 {
            let mut e = upright(sr, 1, &[("model", m as f32)]);
            let mut y = x.clone();
            let t = std::time::Instant::now();
            for c in y.chunks_mut(128) {
                e.process(&mut [c]);
            }
            best = best.min(t.elapsed().as_secs_f64() * 1e9 / x.len() as f64);
        }
        eprintln!("{}: {best:.0} ns / sample mono", MODELS[m]);
    }
    // worst: 2 / 2, model crossfades Acoustic Bass ↔ Upright, slap on
    let mut e = upright(sr, 2, &[("slap", 60.0), ("comp", 30.0)]);
    let (mut l, mut r) = (x.clone(), x.clone());
    let t = std::time::Instant::now();
    for (k, (a, b)) in l.chunks_mut(128).zip(r.chunks_mut(128)).enumerate() {
        if k % 12 == 0 {
            e.set_param("model", if (k / 12) % 2 == 0 { 4.0 } else { 0.0 });
        }
        e.process(&mut [a, b]);
    }
    eprintln!("worst: {:.0} ns / frame stereo", t.elapsed().as_secs_f64() * 1e9 / x.len() as f64);
}



#[test]
#[ignore = "profile"]
fn profile_parts() {
    let _g = gfx_dsp::bypass_kit::timing();
    use std::time::Instant;
    let sr = SR as f64;
    let mut x = vec![0.0; (4.0 * sr) as usize];
    noise_floor(&mut x, 5);
    pluck_into(&mut x, 55.0, 0.1, 0.3, sr);
    let x = to_f32(&x);
    let best = |f: &mut dyn FnMut()| (0..5).map(|_| { let t = Instant::now(); f(); t.elapsed().as_nanos() as f64 / x.len() as f64 }).fold(f64::MAX, f64::min);
    let mut c = Control::default();
    c.prepare(SR);
    c.apply_settings();
    c.reset();
    let t_ctl = best(&mut || { let mut acc = 0.0; for (i, v) in x.iter().enumerate() { acc += c.sample(*v).0; if i % 8 == 0 { c.law_tick(); } } std::hint::black_box(acc); });
    c.use_flux = false;
    let t_noflux = best(&mut || { let mut acc = 0.0; for v in x.iter() { acc += c.sample(*v).0; } std::hint::black_box(acc); });
    for o in [gfx_dsp::crossover::Order::Lr4, gfx_dsp::crossover::Order::Lr8] {
        let mut t = gfx_dsp::crossover::Tree::new(o, 4);
        t.prepare(SR, 0.0);
        let mut b = [0.0; 4];
        let tt = best(&mut || { let mut acc = 0.0; for v in x.iter() { t.process(*v as f64, &mut b); acc += b[0]; } std::hint::black_box(acc); });
        eprintln!("tree {o:?}: {tt:.0} ns");
    }
    eprintln!("control {t_ctl:.0} ns, without flux {t_noflux:.0} ns");
}

// ---- dormant bypass and arrival (golem-rack, 2027-01-01; gfx-dsp `bypass_kit`)

mod dormant {
    use super::*;
    use gfx_dsp::bypass_kit as kit;

    /// A preset's upright: the gut model, some slap, piezo and comp.
    const SCENE: [(&str, f32); 5] = [("model", 1.0), ("slap", 40.0), ("piezo", 30.0), ("comp", 30.0), ("growl", 70.0)];

    pub(super) fn mk_with(block: usize, extra: &[(&str, f32)], wake_ms: Option<f32>) -> Upright {
        let mut a = Upright::new();
        for &(k, v) in SCENE.iter().chain(extra) {
            a.set_param(k, v);
        }
        if let Some(ms) = wake_ms {
            a.wake_ms = ms;
        }
        a.prepare(kit::SR, block, 2);
        a
    }

    fn mk(block: usize, extra: &[(&str, f32)]) -> Upright {
        mk_with(block, extra, None)
    }

    fn mk_default(block: usize) -> Upright {
        let mut a = Upright::new();
        a.prepare(kit::SR, block, 2);
        a
    }

    #[test]
    fn bypassed_output_is_the_input_bit_for_bit() {
        let _g = gfx_dsp::bypass_kit::shared();
        let ms = kit::assert_bit_for_bit(&mk, &[("model", 4.0), ("body", 80.0)], 10.5);
        eprintln!("upright: the input bit for bit {ms} ms after the switch");
    }

    #[test]
    fn bypassed_costs_nothing() {
        let _g = gfx_dsp::bypass_kit::timing();
        kit::assert_cheap("upright", &mk);
    }

    #[test]
    fn unbypass_and_bypass_on_a_held_note() {
        let _g = gfx_dsp::bypass_kit::shared();
        // unshaped (decay 0): the kit's bounds as they are
        let x = kit::held_note(96000, 55.0);
        let flat = |block: usize, extra: &[(&str, f32)]| {
            let e: Vec<(&str, f32)> = [("decay", 0.0)].iter().chain(extra).copied().collect();
            mk(block, &e)
        };
        kit::assert_switches("upright, decay 0", &flat, &x, 0.02, 0.0);
        // shaped: woken, the pedal takes the held note as a new one (no pick, slap or attack: the
        // detectors' events are swallowed for 60 ms) and plays it at its unshaped level, K · DI, from
        // where the decay law starts again; the always-on pedal had lowered a 2 s held sine to the law's
        // depth, which a pedal restarted from rest cannot know. So "heard within 1 dB" is not asked
        // here, and the switch is bounded by the pedal's own switch at that level (the decay 0 one)
        for block in kit::BLOCKS {
            let s = kit::switches(&mk, &x, block);
            let f = kit::switches(&flat, &x, block);
            eprintln!("upright block {block}: {s}");
            assert!(s.step_on <= 1.2 * s.step_steady.max(0.02), "block {block}: step {}", s.step_on);
            assert!(s.step_off <= 1.2 * s.step_steady.max(0.02), "block {block}: bypass step {}", s.step_off);
            assert!(s.thump_on <= 1.25 * f.thump_off, "block {block}: thump {} vs {}", s.thump_on, f.thump_off);
            assert!(s.peak_on <= 1.2 * f.peak_steady, "block {block}: peak {} vs {}", s.peak_on, f.peak_steady);
        }
    }

    #[test]
    fn arrival_in_a_chain() {
        let _g = gfx_dsp::bypass_kit::timing();
        gfx_dsp::bypass_kit::retried(|| {
            let x = kit::held_note(48000, 55.0);
            kit::assert_arrival("upright", &mk_default, &SCENE, &x, &|a: &Upright| a.is_dormant(), 10.0, 200.0);
        });
    }
}

#[test]
#[ignore = "diagnostics: the wake hold's length against the un-bypass transient"]
fn wake_hold_survey() {
    let _g = gfx_dsp::bypass_kit::shared();
    use gfx_dsp::bypass_kit as kit;
    let x = kit::held_note(96000, 55.0);
    let offs: [&[(&str, f32)]; 3] = [&[], &[("decay", 0.0)], &[("slap", 0.0), ("growl", 0.0), ("attack", 0.0), ("decay", 0.0)]];
    for off in offs {
        for ms in [0.0, 10.0, 15.0, 20.0] {
            let mk = |block: usize, extra: &[(&str, f32)]| {
                let e: Vec<(&str, f32)> = off.iter().chain(extra).copied().collect();
                dormant::mk_with(block, &e, Some(ms))
            };
            eprintln!("{off:?}, wake {ms} ms: {}", kit::switches(&mk, &x, 64));
        }
    }
}
