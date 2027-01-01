// SPDX-License-Identifier: GPL-3.0-or-later
//! The arpeggiator's own bench (README §3.9 gates, §9). Gates that print their numbers are `#[ignore]`d
//! benches: `cargo test -p gfx-arp --release -- --ignored --nocapture gate_`.

use super::*;
use gfx_dsp::svf::{Svf, SvfMode};

const SR: f32 = 48000.0;

fn arp_at(s: Settings, sr: f32, nch: usize) -> Arp {
    let mut a = Arp::new();
    a.prepare(sr, 512, nch);
    a.set(s);
    a.set_transport(TransportInfo { tempo: Some(120.0), pos_beats: None, playing: false });
    a.reset();
    a
}

fn arp(s: Settings) -> Arp {
    arp_at(s, SR, 1)
}

fn run(a: &mut Arp, x: &[f32]) -> Vec<f32> {
    let mut y = x.to_vec();
    for c in y.chunks_mut(256) {
        a.process(&mut [c]);
    }
    y
}

fn sine(f: f64, n: usize, sr: f32) -> Vec<f32> {
    (0..n).map(|i| (0.5 * (std::f64::consts::TAU * f * i as f64 / sr as f64).sin()) as f32).collect()
}

/// A Karplus-Strong-like pluck at `f`, struck at `at` (a sharp attack, a decaying string).
fn pluck(f: f64, n: usize, at: usize, sr: f32) -> Vec<f32> {
    let mut y = vec![0.0f32; n];
    let per = sr as f64 / f;
    let mut seed = 0x2545_f491u32;
    for i in at..n {
        let t = (i - at) as f64;
        let mut s = 0.0;
        for h in 1..12 {
            let fh = f * h as f64;
            if fh > 0.4 * sr as f64 {
                break;
            }
            s += (std::f64::consts::TAU * t / per * h as f64).sin() / h as f64 * (-t / sr as f64 * (6.0 + 2.0 * h as f64)).exp();
        }
        // the pick's click: 2 ms of noise
        let click = if t < 0.002 * sr as f64 {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            (seed as f64 / u32::MAX as f64 - 0.5) * 2.0 * (1.0 - t / (0.002 * sr as f64))
        } else {
            0.0
        };
        y[i] = (0.4 * s + click) as f32;
    }
    y
}

fn custom(steps: &[i32]) -> Settings {
    let mut s = Settings::default().with(p::FIGURE, CUSTOM as f32).with(p::STEPS, steps.len() as f32).with(p::TRIGGER, trig::ENGAGE as f32);
    for (k, v) in steps.iter().enumerate() {
        s = s.with(p::S1 + k, *v as f32);
    }
    s
}

fn hp10k(y: &[f32], sr: f32) -> Vec<f32> {
    let (mut a, mut b) = (Svf::new(), Svf::new());
    a.set(SvfMode::HighPass, 10000.0, 0.541_196, 0.0, sr);
    b.set(SvfMode::HighPass, 10000.0, 1.306_563, 0.0, sr);
    y.iter().map(|&v| b.process(a.process(v))).collect()
}

fn peak(s: &[f32]) -> f64 {
    s.iter().fold(0.0f32, |m, v| m.max(v.abs())) as f64
}

fn rms(s: &[f32]) -> f64 {
    (s.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / s.len().max(1) as f64).sqrt()
}

fn db(x: f64) -> f64 {
    20.0 * x.max(1e-12).log10()
}

/// The frequency of the strongest component near `f` in `y` (Hann-windowed DTFT, golden-section search
/// over ±60 cents).
fn freq_near(y: &[f32], f: f64, sr: f32) -> f64 {
    let n = y.len();
    let w: Vec<f64> = (0..n).map(|i| 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos()).collect();
    let mag = |fr: f64| {
        let (mut re, mut im) = (0.0, 0.0);
        let k = std::f64::consts::TAU * fr / sr as f64;
        for i in 0..n {
            let a = w[i] * y[i] as f64;
            re += a * (k * i as f64).cos();
            im -= a * (k * i as f64).sin();
        }
        re * re + im * im
    };
    let (mut lo, mut hi) = (f * 2f64.powf(-0.05), f * 2f64.powf(0.05));
    let g = 0.618_033_988_75;
    for _ in 0..60 {
        let a = hi - g * (hi - lo);
        let b = lo + g * (hi - lo);
        if mag(a) > mag(b) {
            hi = b;
        } else {
            lo = a;
        }
    }
    0.5 * (lo + hi)
}

fn cents(a: f64, b: f64) -> f64 {
    1200.0 * (a / b).log2()
}

// ---------------------------------------------------------------- behaviour

#[test]
fn identity_when_every_step_is_unison_and_tied() {
    let _g = shared();
    let s = custom(&[0, 0, 0, 0]).with(p::TIES, 65535.0).with(p::LENGTH, 100.0).with(p::MIX, 100.0);
    let x = sine(220.0, 48000, SR);
    let y = run(&mut arp(s), &x);
    // after step 1's opening edge
    let err: Vec<f32> = y[1000..].iter().zip(&x[1000..]).map(|(a, b)| a - b).collect();
    let null = db(peak(&err) / peak(&x));
    assert!(null <= -120.0, "identity null {null:.1} dB");
}

#[test]
fn zero_latency_and_dry_at_mix_zero() {
    let _g = shared();
    let a = arp(Settings::default());
    assert_eq!(a.latency(), 0);
    let x = pluck(196.0, 24000, 100, SR);
    let y = run(&mut arp(Settings::default().with(p::MIX, 0.0)), &x);
    let err: Vec<f32> = y.iter().zip(&x).map(|(a, b)| a - b).collect();
    assert!(peak(&err) < 1e-6, "dry at mix 0: {}", peak(&err));
    for (e, r) in [(0usize, 0usize), (0, 1), (1, 0)] {
        let a = arp(Settings::default().with(p::ALIGN, 1.0).with(p::ENGINE, e as f32).with(p::RANGE, r as f32));
        assert_eq!(a.latency(), engine_latency(e, r, SR));
    }
}

#[test]
fn tied_unison_steps_null_against_the_input() {
    let _g = shared();
    // Custom 0 +7 0 +7, all tied, mix 50 %: each unison step nulls from 5 ms after its boundary (no comb)
    let s = custom(&[0, 7, 0, 7]).with(p::TIES, 65535.0).with(p::MIX, 50.0);
    let x = pluck(220.0, 96000, 0, SR);
    let y = run(&mut arp(s), &x);
    let step = 6000;
    let mut worst = f64::MIN;
    for k in [2usize, 4, 6, 8, 10, 12] {
        let (a, b) = (k * step + 240, (k + 1) * step - 300);
        let err: Vec<f32> = y[a..b].iter().zip(&x[a..b]).map(|(p, q)| p - q).collect();
        worst = worst.max(db(rms(&err) / rms(&x[a..b])));
    }
    assert!(worst <= -90.0, "tied unison steps: worst null {worst:.1} dB");
}

#[test]
fn scale_mode_on_d_in_c_major_plays_d_f_a_d() {
    let _g = shared();
    // Up, Harmony Scale, C major, a held D: D F A D' (pitch classes on the output, ±15 ¢)
    let s = Settings::default().with(p::HARMONY, 1.0).with(p::MIX, 100.0).with(p::TRIGGER, trig::ENGAGE as f32).with(p::SYNC, 10.0).with(p::LENGTH, 100.0);
    let d = 146.83;
    let x = sine(d, 48000 * 3, SR);
    let y = run(&mut arp(s), &x);
    let step = 12000; // 1/8 at 120 BPM
    let want = [0.0, 3.0, 7.0, 12.0];
    for k in 4..8 {
        let seg = &y[k * step + 1200..(k + 1) * step - 1200];
        let f = freq_near(seg, d * 2f64.powf(want[k % 4] / 12.0), SR);
        let c = cents(f, d * 2f64.powf(want[k % 4] / 12.0));
        assert!(c.abs() < 15.0, "step {}: {c:.1} ¢", k % 4 + 1);
    }
}

#[test]
fn unison_and_shifted_steps_keep_the_same_loudness() {
    let _g = shared();
    // README §9 "Unison coherence": a unison step and a +7 step within ±0.5 dB RMS at 25 / 50 / 75 %
    for mix in [25.0, 50.0, 75.0] {
        let s = custom(&[0, 7]).with(p::MIX, mix).with(p::SYNC, 10.0).with(p::LENGTH, 100.0);
        let x = sine(196.0, 48000 * 2, SR);
        let y = run(&mut arp(s), &x);
        let step = 12000;
        let (u, sft) = (rms(&y[4 * step + 1500..5 * step - 1500]), rms(&y[5 * step + 1500..6 * step - 1500]));
        let d = db(sft / u);
        assert!(d.abs() <= 0.5, "mix {mix}: shifted − unison {d:.2} dB");
    }
}

#[test]
fn repeats_stop_the_wet_after_n_passes() {
    let _g = shared();
    for reps in [1.0f32, 3.0] {
        let s = Settings::default().with(p::REPEATS, reps).with(p::MIX, 100.0).with(p::TRIGGER, trig::ENGAGE as f32);
        let mut a = arp(s);
        let x = sine(220.0, 48000 * 3, SR);
        let y = run(&mut a, &x);
        let step = 6000;
        let end = reps as usize * 4 * step;
        assert!(rms(&y[end + 600..end + 24000]) < 1e-5, "repeats {reps}: wet after the passes");
        assert!(rms(&y[end - step + 600..end - 1500]) > 0.05, "repeats {reps}: the last step sounds");
        assert_eq!(a.meters().0, 0.0);
    }
}

#[test]
fn pick_restarts_the_pattern_once_per_pick() {
    let _g = shared();
    let mut x = vec![0.0f32; 48000 * 2];
    for at in [4800usize, 30000, 61000] {
        for (i, v) in pluck(110.0, 48000 * 2, at, SR).iter().enumerate() {
            x[i] += v;
        }
    }
    let mut a = arp(Settings::default());
    run(&mut a, &x);
    let (restarts, picks) = a.counters();
    assert_eq!(picks, 3, "one pick each, none on the low string's ripple");
    assert_eq!(restarts, 3, "one per pick");
}

#[test]
fn every_rate_is_deterministic_and_finite() {
    let _g = shared();
    for sr in [44100.0f32, 48000.0, 96000.0, 192000.0] {
        for (e, artic) in [(0.0f32, 0.0f32), (0.0, 1.0), (1.0, 0.0)] {
            let s = Settings::default().with(p::ENGINE, e).with(p::ARTIC, artic).with(p::HARMONY, 1.0);
            let x = pluck(147.0, (sr * 0.6) as usize, 200, sr);
            let y1 = run(&mut arp_at(s, sr, 1), &x);
            let y2 = run(&mut arp_at(s, sr, 1), &x);
            assert!(y1.iter().all(|v| v.is_finite()));
            assert!(y1 == y2, "sr {sr} engine {e}: two renders differ");
        }
    }
}

#[test]
fn hold_freezes_the_step_and_the_clock_runs_on() {
    let _g = shared();
    let s = custom(&[0, 12, 7, 12]).with(p::MIX, 100.0).with(p::LENGTH, 50.0);
    let x = sine(220.0, 48000 * 2, SR);
    let mut a = arp(s);
    let mut y = x.clone();
    let mut sh = vec![];
    for (k, c) in y.chunks_mut(256).enumerate() {
        if k == 60 {
            a.set(a.settings().with(p::HOLD, 1.0));
        }
        if k == 150 {
            a.set(a.settings().with(p::HOLD, 0.0));
        }
        a.process(&mut [c]);
        sh.push(a.path_state().0);
    }
    // held from block 60 (sample 15360: step 3, +7) through 150: the interval stays
    assert!(sh[62..150].iter().all(|v| *v == sh[62]), "frozen interval");
    // the gate stays open (length 50 % would close it half the step)
    assert!(rms(&y[16000 * 1 + 9000..16000 * 1 + 11000]) > 0.1 || rms(&y[24000..26000]) > 0.1);
    // after release the pattern is back on the clock: step boundaries every 6000 samples from 0
    let k_after = 160 * 256 / 6000 + 1;
    let st = a.meters().0;
    assert!(st >= 1.0, "a step sounds after release ({st}, step {k_after})");
}

// ---------------------------------------------------------------- gates (README §3.9)

/// G1: step changes on a sustained note. Untied boundaries (length 75 % and 100 %), ties (instant ratio
/// jumps between shifted steps, 6 ms path crossfades unison ↔ shifted), every order; HF burst re the peak
/// (gfx-pitch's measure); pitch on target from 5 ms after each boundary.
fn g1_case(f: f64, steps: &[i32], order: usize, length: f32, tied: bool) -> (f64, f64) {
    let s = custom(steps).with(p::ORDER, order as f32).with(p::LENGTH, length).with(p::MIX, 100.0).with(p::TIES, if tied { 65535.0 } else { 0.0 });
    let n = 48000 * 3;
    let x = sine(f, n, SR);
    let y = run(&mut arp(s), &x);
    let hp = hp10k(&y, SR);
    let pk = peak(&y);
    let step = 6000usize;
    let mut worst = f64::MIN;
    for b in (2..(n / step - 1)).map(|k| k * step) {
        // the boundary ±(the edge + 3 ms) against the steady middle of the two neighbouring steps
        let burst = peak(&hp[b - 300..b + 600]);
        let steady = peak(&hp[b - step / 2 - 1200..b - step / 2 + 1200]).max(peak(&hp[b + step / 2 - 1200..b + step / 2 + 1200]));
        worst = worst.max(db((burst - steady).max(1e-12) / pk));
    }
    // pitch from 5 ms after each boundary (Forward, untied or tied: the step's interval)
    let mut wc: f64 = 0.0;
    if order == 0 {
        for k in 2..(n / step - 1) {
            let iv = steps[k % steps.len()] as f64;
            let fo = f * 2f64.powf(iv / 12.0);
            let a = k * step + 240;
            let open = if tied { step - 300 } else { (length as f64 * 0.01 * step as f64) as usize - 200 };
            let seg = &y[a..k * step + open];
            // below 4 periods in the open part the estimator, not the shifter, sets the error (20.6 Hz
            // outputs of the 82 Hz sine at −24 st): the Tuning bench holds those notes for 0.7 s
            if (seg.len() as f64) < 4.0 * SR as f64 / fo {
                continue;
            }
            wc = wc.max(cents(freq_near(seg, fo, SR), fo).abs());
        }
    }
    (worst, wc)
}

#[test]
#[ignore]
fn gate_g1_step_changes() {
    let _g = shared();
    let steps = [0, 12, -12, 24, -24, 7];
    println!("== G1: HF burst re the peak (untied ≤ −60 dB, ties ≤ −50 dB); pitch from 5 ms (≤ 5 ¢)");
    let mut worst = [f64::MIN; 3];
    let mut wcents: f64 = 0.0;
    for f in [82.41, 110.0, 220.0, 440.0, 880.0] {
        for order in 0..6 {
            let (u75, c1) = g1_case(f, &steps, order, 75.0, false);
            let (u100, c2) = g1_case(f, &steps, order, 100.0, false);
            let (t, c3) = g1_case(f, &steps, order, 100.0, true);
            if order == 0 {
                println!("  {f:6.1} Hz: untied 75 % {u75:6.1} dB, untied 100 % {u100:6.1} dB, tied {t:6.1} dB; pitch worst {:.2} / {:.2} / {:.2} ¢", c1, c2, c3);
            }
            worst[0] = worst[0].max(u75);
            worst[1] = worst[1].max(u100);
            worst[2] = worst[2].max(t);
            wcents = wcents.max(c1).max(c2).max(c3);
        }
    }
    println!("  worst over every order: untied 75 % {:.1} dB, untied 100 % {:.1} dB, tied {:.1} dB; pitch {wcents:.2} ¢", worst[0], worst[1], worst[2]);
    assert!(worst[0] <= -60.0 && worst[1] <= -60.0, "untied boundaries");
    assert!(worst[2] <= -50.0, "ties");
    assert!(wcents <= 5.0, "pitch");
}

/// G1, the unison ↔ shifted tie crossfade on golem's `lead-clean` DI: the 10 ms RMS across each crossfade
/// within 4 dB of its neighbours.
#[test]
#[ignore]
fn gate_g1_tie_crossfade_on_lead_clean() {
    let _g = shared();
    let Some(x) = read_di("lead-clean.wav") else {
        println!("golem's DIs are not on this machine: skipped");
        return;
    };
    let x = &x[..x.len().min(48000 * 20)];
    let s = custom(&[0, 7, 0, 12]).with(p::TIES, 65535.0).with(p::MIX, 100.0);
    let y = run(&mut arp(s), x);
    let step = 6000usize;
    let w = 480usize;
    let mut devs = vec![];
    for b in (2..(x.len() / step - 1)).map(|k| k * step) {
        let mid = rms(&y[b - w / 2..b + w / 2]);
        let nb = 0.5 * (rms(&y[b - 3 * w / 2 - 240..b - w / 2 - 240]) + rms(&y[b + w / 2 + 240..b + 3 * w / 2 + 240]));
        let inp = rms(&x[b - w..b + w]);
        if inp < 0.003 || nb < 1e-4 {
            continue;
        }
        devs.push(db(mid / nb));
    }
    devs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let worst = devs.iter().fold(0.0f64, |m, d| m.max(d.abs()));
    let med = devs[devs.len() / 2];
    let within = devs.iter().filter(|d| d.abs() <= 4.0).count();
    println!("== G1 tie crossfade on lead-clean: {} ties, median {med:+.2} dB, worst {worst:.2} dB, {within} within ±4 dB", devs.len());
    assert!(within as f64 >= 0.95 * devs.len() as f64, "crossfades within 4 dB");
}

/// G5: Re-pick. Each replayed step's first 20 ms (1 ms RMS envelope) against the original attack's:
/// correlation ≥ 0.9, rise (−20 dB → peak) ≤ the original's + 3 ms, onset within ±2 ms of the boundary when
/// the tap could change λ early (else within λ + 2 ms), pitch on the interval within 10 ¢ from 30 ms on.
fn g5_case(f: f64, figure: usize, sync: usize, length: f32, range: usize) -> (f64, f64, f64, f64, usize, f64) {
    let sr = SR;
    let at = 4800usize;
    let n = 48000 * 2;
    let x = pluck(f, n, at, sr);
    let s = Settings::default()
        .with(p::FIGURE, figure as f32)
        .with(p::SYNC, sync as f32)
        .with(p::ARTIC, 1.0)
        .with(p::MIX, 100.0)
        .with(p::LENGTH, length)
        .with(p::RANGE, range as f32)
        .with(p::TRIGGER, trig::PICK as f32);
    let mut a = arp(s);
    let mut y = x.clone();
    let mut steps = vec![];
    let mut last = 0.0;
    let mut r0 = None;
    for (i, c) in y.chunks_mut(1).enumerate() {
        a.process(&mut [c]);
        if r0.is_none() && a.counters().0 >= 1 {
            r0 = Some(i);
        }
        let st = a.meters().0;
        if st != last && st > 0.0 && r0.is_some() {
            steps.push((i, st as usize));
        }
        last = st;
    }
    let r0 = r0.expect("the pick restarts the pattern") as f64;
    // the design's 1 ms RMS ripples at twice the note below 1 kHz, at a different rate on every shifted step;
    // the window is one period of the lowest pitch played (at least 1 ms), centred, for input and output
    let min_iv = FIGURES[figure].steps.iter().cloned().min().unwrap_or(0).min(0) as f64;
    let w = ((sr as f64 / (f * 2f64.powf(min_iv / 12.0))).ceil() as usize).max(48);
    let env = move |s: &[f32]| -> Vec<f64> { (w / 2..s.len().saturating_sub(w / 2)).step_by(12).map(|i| rms(&s[i - w / 2..i + w / 2])).collect() };
    let ein = env(&x[at - 240 - w / 2..at + 2400 + w / 2]);
    let pk_in = ein.iter().cloned().fold(0.0, f64::max);
    let cross = |e: &[f64], pk: f64| e.iter().position(|v| *v >= 0.1 * pk).unwrap_or(0);
    let peak_at = |e: &[f64]| e.iter().enumerate().fold((0, 0.0), |m, (i, v)| if *v > m.1 { (i, *v) } else { m }).0;
    let rise_in = (peak_at(&ein) as f64 - cross(&ein, pk_in) as f64) * 0.25;
    let on_in = cross(&ein, pk_in);
    let (mut wcorr, mut wrise, mut wonset, mut wc, mut wgap) = (1.0f64, f64::MIN, 0.0f64, 0.0f64, 0.0f64);
    let fig = &FIGURES[figure];
    let mut count = 0;
    let step_n = Sync::from_index(sync).beats().unwrap() * 24000.0;
    for (b0, st) in steps.iter().skip(1) {
        let iv = fig.steps[st - 1] as f64;
        let b = *b0;
        if b + 2400 + 600 + w > n {
            break;
        }
        // the true boundary: a multiple of the step length after the pick's restart
        let k = ((b as f64 - r0) / step_n).round();
        let bt = (r0 + k * step_n).round() as usize;
        let eo = env(&y[bt - 240 - w / 2..(bt + 2400 + w / 2).min(n)]);
        let pk = eo.iter().cloned().fold(0.0, f64::max);
        if pk < 1e-4 {
            continue;
        }
        // onset: the −20 dB crossing, re the boundary, against the original's re its onset (both windows
        // start 5 ms early; the original's true onset is `at`)
        let on = cross(&eo, pk) as f64 * 0.25 - on_in as f64 * 0.25;
        let rise = (peak_at(&eo) as f64 - cross(&eo, pk) as f64) * 0.25 - rise_in;
        // correlation of the first 20 ms (80 envelope points), best lag within ±2 ms
        let mut best = -1.0f64;
        // from 1 ms before the onset (the boundary) on: the attack's rise is part of its shape
        let mut best_lag = 16;
        for lag in 8..=24usize {
            let o = &eo[lag..lag + 80];
            let i = &ein[16..96];
            let (mo, mi) = (o.iter().sum::<f64>() / 80.0, i.iter().sum::<f64>() / 80.0);
            let (mut sxy, mut sxx, mut syy) = (0.0, 0.0, 0.0);
            for j in 0..80 {
                sxy += (o[j] - mo) * (i[j] - mi);
                sxx += (o[j] - mo).powi(2);
                syy += (i[j] - mi).powi(2);
            }
            let r = sxy / (sxx * syy).sqrt().max(1e-12);
            if r > best {
                best = r;
                best_lag = lag;
            }
        }
        // the envelope in dB, aligned: the largest gap over the 20 ms where the original is within 20 dB of
        // its peak
        let mut gap = 0.0f64;
        for j in 0..80 {
            let (o, i) = (eo[best_lag + j], ein[16 + j]);
            if i >= 0.1 * pk_in {
                gap = gap.max((db(o) - db(i)).abs());
            }
        }
        wgap = wgap.max(gap);
        let fo = f * 2f64.powf(iv / 12.0);
        let seg_end = bt + (length as f64 * 0.01 * step_n) as usize - 400;
        let seg = &y[bt + 1440..seg_end.max(bt + 2400).min(n)];
        let c = cents(freq_near(seg, fo, sr), fo).abs();
        wcorr = wcorr.min(best);
        wrise = wrise.max(rise);
        wonset = wonset.max(on.abs());
        wc = wc.max(c);
        count += 1;
    }
    (wcorr, wrise, wonset, wc, count, wgap)
}

#[test]
#[ignore]
fn gate_g5_repick() {
    let _g = shared();
    println!("== G5 Re-pick: corr ≥ 0.9, rise ≤ original + 3 ms, onset ±2 ms (early tap), pitch ≤ 10 ¢ from 30 ms");
    let mut all = (1.0f64, f64::MIN, 0.0f64, 0.0f64);
    let mut all_gap = 0.0f64;
    for (f, range) in [(110.0, 0usize), (196.0, 0), (330.0, 0), (659.0, 0), (55.0, 1), (98.0, 1)] {
        for (figure, sync, length) in [(0usize, 13usize, 75.0f32), (2, 10, 75.0), (9, 13, 60.0), (4, 10, 80.0)] {
            let (c, r, o, pc, k, gap) = g5_case(f, figure, sync, length, range);
            all_gap = all_gap.max(gap);
            println!("  {f:5.0} Hz {} {:<8} {}: {k:2} steps, corr {c:.3}, envelope gap {gap:.2} dB, rise {r:+.2} ms, onset ±{o:.2} ms, pitch {pc:.2} ¢", ["Guitar", "Bass"][range], FIGURE_NAMES[figure], ["", "", "", "", "", "", "", "", "", "", "1/8", "", "", "1/16"][sync]);
            all = (all.0.min(c), all.1.max(r), all.2.max(o), all.3.max(pc));
        }
    }
    println!("  worst: corr {:.3}, envelope gap {all_gap:.2} dB, rise {:+.2} ms, onset ±{:.2} ms, pitch {:.2} ¢", all.0, all.1, all.2, all.3);
    // 2026-12-25: FAILS on the envelope correlation for every interval but the octave (a delay-line shifter
    // reads a transient at the ratio's speed: the click is shortened and the heads' beating ripples the
    // envelope), with the design's fallback (`CenteredShifter::retrigger`) applied. The design's rule: v1
    // ships `artic` = Sustain only; Re-pick is appended later (README, As coded). The numbers are printed.
    let pass = all.0 >= 0.9 && all.1 <= 3.0 && all.2 <= 2.0 && all.3 <= 10.0;
    println!("  G5 {}", if pass { "PASSES" } else { "FAILS: Re-pick stays out of v1" });
}

/// golem's guitar DIs (PCM 16 / 24 or float 32, first channel), None when absent.
fn read_di(name: &str) -> Option<Vec<f32>> {
    let dir = std::path::Path::new(env!("HOME")).join("golem/library/di-refs/guitar");
    let d = std::fs::read(dir.join(name)).ok()?;
    let mut pos = 12;
    let (mut ch, mut bits, mut fmt) = (1usize, 16usize, 1u16);
    while pos + 8 <= d.len() {
        let size = u32::from_le_bytes(d[pos + 4..pos + 8].try_into().ok()?) as usize;
        let body = &d[pos + 8..(pos + 8 + size).min(d.len())];
        if &d[pos..pos + 4] == b"fmt " {
            fmt = u16::from_le_bytes([body[0], body[1]]);
            ch = u16::from_le_bytes([body[2], body[3]]) as usize;
            bits = u16::from_le_bytes([body[14], body[15]]) as usize;
        } else if &d[pos..pos + 4] == b"data" {
            let w = bits / 8;
            let n = body.len() / (w * ch);
            return Some(
                (0..n)
                    .map(|i| {
                        let s = &body[i * w * ch..i * w * ch + w];
                        match (fmt, bits) {
                            (3, 32) | (0xFFFE, 32) => f32::from_le_bytes([s[0], s[1], s[2], s[3]]),
                            (_, 24) => (i32::from_le_bytes([0, s[0], s[1], s[2]]) >> 8) as f32 / 8_388_608.0,
                            (_, 32) => i32::from_le_bytes([s[0], s[1], s[2], s[3]]) as f32 / 2_147_483_648.0,
                            _ => i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.0,
                        }
                    })
                    .collect(),
            );
        }
        pos += 8 + size + (size & 1);
    }
    None
}

/// README §9 "Tuning": every interval −24 … +24 st held (one tied step, mix 100 %) on sines: Guitar 82 – 880 Hz,
/// Bass (centre 24 ms, search 12 ms: never measured before) 41 – 330 Hz.
#[test]
#[ignore]
fn bench_tuning() {
    let _g = shared();
    for (range, freqs) in [(0usize, [82.41, 220.0, 880.0]), (1, [41.2, 110.0, 330.0])] {
        let mut worst: f64 = 0.0;
        let mut at = (0.0, 0);
        for f in freqs {
            for iv in -24..=24 {
                let s = custom(&[iv]).with(p::TIES, 65535.0).with(p::LENGTH, 100.0).with(p::MIX, 100.0).with(p::RANGE, range as f32);
                let x = sine(f, 48000, SR);
                let y = run(&mut arp(s), &x);
                let fo = f * 2f64.powf(iv as f64 / 12.0);
                let c = cents(freq_near(&y[14400..48000], fo, SR), fo).abs();
                if c > worst {
                    worst = c;
                    at = (f, iv);
                }
            }
        }
        println!("== Tuning {}: worst {worst:.3} ¢ ({} Hz, {:+} st) over −24 … +24 st on {freqs:?} Hz", ["Guitar", "Bass"][range], at.0, at.1);
    }
}

/// Amplitude of the component at `f` in `y` (4-term Blackman-Harris window: side lobes −92 dB, so a chord's
/// neighbours outside ±4 / T do not leak into the reading).
fn probe_bh(y: &[f32], f: f64, sr: f32) -> f64 {
    let n = y.len();
    let k = std::f64::consts::TAU * f / sr as f64;
    let (mut re, mut im, mut ws) = (0.0, 0.0, 0.0);
    for (i, &v) in y.iter().enumerate() {
        let t = std::f64::consts::TAU * i as f64 / n as f64;
        let w = 0.35875 - 0.48829 * t.cos() + 0.14128 * (2.0 * t).cos() - 0.01168 * (3.0 * t).cos();
        re += w * v as f64 * (k * i as f64).cos();
        im -= w * v as f64 * (k * i as f64).sin();
        ws += w;
    }
    2.0 * (re * re + im * im).sqrt() / ws
}

/// G6 (README §3.9): ten held chords stepping 0 / +7 / +12 / +5 at 1/16, 120 and 180 BPM through Poly, every
/// step tied (the chord moves, the gate stays open), `mix` 100 %. Prints: target partials re the input from
/// 15 ms after each boundary (mean, worst), the previous step's partials 20 ms after it (worst; partials within
/// the window's main lobe of a target are skipped), the HF burst at the boundary re the peak.
#[test]
#[ignore]
fn gate_g6_poly_chords() {
    let _g = shared();
    let midi = |m: f64| 440.0 * ((m - 69.0) / 12.0).exp2();
    let chords: [&[f64]; 10] = [
        &[40.0, 47.0, 52.0], &[45.0, 52.0, 57.0], &[50.0, 57.0, 62.0], &[43.0, 47.0, 50.0, 55.0],
        &[48.0, 52.0, 55.0, 60.0], &[52.0, 56.0, 59.0, 64.0], &[57.0, 60.0, 64.0], &[60.0, 64.0, 67.0, 72.0],
        &[64.0, 67.0, 71.0], &[69.0, 72.0, 76.0, 81.0],
    ];
    let steps = [0, 7, 12, 5];
    println!("== G6: Poly chord steps (targets ≥ −3 dB mean from 15 ms; previous ≤ −30 dB at 20 ms; burst ≤ −50 dB)");
    for bpm in [120.0f64, 180.0] {
        let step = (SR as f64 * 60.0 / bpm / 4.0).round() as usize;
        let (mut sum, mut cnt, mut worst_t, mut worst_p, mut worst_b, mut skipped) = (0.0, 0usize, 0.0f64, f64::MIN, f64::MIN, 0usize);
        for ch in chords.iter() {
            let n = 48000 * 3;
            let mut x = vec![0.0f32; n];
            for &m in ch.iter() {
                for (i, v) in sine(midi(m), n, SR).iter().enumerate() {
                    x[i] += v / ch.len() as f32;
                }
            }
            let s = custom(&steps).with(p::ENGINE, 1.0).with(p::MIX, 100.0).with(p::LENGTH, 100.0).with(p::TIES, 65535.0);
            let mut a = arp(s);
            a.set_transport(TransportInfo { tempo: Some(bpm), pos_beats: None, playing: false });
            a.reset();
            let y = run(&mut a, &x);
            let hp = hp10k(&y, SR);
            let pk = peak(&y);
            for k in 4..(n / step - 1) {
                let b = k * step;
                let iv = steps[k % 4] as f64;
                let ivp = steps[(k + 3) % 4] as f64;
                let w = &y[b + (0.015 * SR) as usize..b + step];
                let wx = &x[b + (0.015 * SR) as usize..b + step];
                let wp = &y[b + (0.020 * SR) as usize..b + step];
                let lobe = 4.0 * SR as f64 / wp.len() as f64 + 5.0;
                let targets: Vec<f64> = ch.iter().map(|&m| midi(m) * (iv / 12.0).exp2()).collect();
                for &m in ch.iter() {
                    let f = midi(m);
                    let t = db(probe_bh(w, f * (iv / 12.0).exp2(), SR) / probe_bh(wx, f, SR));
                    sum += t;
                    cnt += 1;
                    worst_t = worst_t.min(t);
                    let fp = f * (ivp / 12.0).exp2();
                    if targets.iter().any(|&ft| (ft - fp).abs() < lobe) {
                        skipped += 1;
                        continue;
                    }
                    worst_p = worst_p.max(db(probe_bh(wp, fp, SR) / probe_bh(wx, f, SR)));
                }
                let burst = peak(&hp[b - 300..b + 600]);
                let steady = peak(&hp[b - step / 2 - 600..b - step / 2 + 600]).max(peak(&hp[b + step / 2 - 600..b + step / 2 + 600]));
                worst_b = worst_b.max(db((burst - steady).max(1e-12) / pk));
            }
        }
        println!(
            "  {bpm:.0} BPM: targets mean {:+.2} dB, worst {:+.2} dB; previous worst {:+.1} dB ({skipped} partials in a target's lobe skipped); burst worst {:.1} dB",
            sum / cnt as f64,
            worst_t,
            worst_p,
            worst_b
        );
    }
}

/// G6's previous-step decay over time (diagnostic): per chord, the worst previous-step partial in 40 ms windows
/// starting 20 / 30 / 45 / 60 / 80 ms after the boundary, 120 BPM.
#[test]
#[ignore]
fn gate_g6_decay_profile() {
    let _g = shared();
    let midi = |m: f64| 440.0 * ((m - 69.0) / 12.0).exp2();
    let chords: [&[f64]; 10] = [
        &[40.0, 47.0, 52.0], &[45.0, 52.0, 57.0], &[50.0, 57.0, 62.0], &[43.0, 47.0, 50.0, 55.0],
        &[48.0, 52.0, 55.0, 60.0], &[52.0, 56.0, 59.0, 64.0], &[57.0, 60.0, 64.0], &[60.0, 64.0, 67.0, 72.0],
        &[64.0, 67.0, 71.0], &[69.0, 72.0, 76.0, 81.0],
    ];
    let steps = [0, 7, 12, 5];
    let bpm = 60.0f64;
    let step = (SR as f64 * 60.0 / bpm / 4.0).round() as usize;
    let offs = [20.0, 30.0, 45.0, 60.0, 80.0, 120.0];
    for ch in chords.iter() {
        let n = 48000 * 4;
        let mut x = vec![0.0f32; n];
        for &m in ch.iter() {
            for (i, v) in sine(midi(m), n, SR).iter().enumerate() {
                x[i] += v / ch.len() as f32;
            }
        }
        let s = custom(&steps).with(p::ENGINE, 1.0).with(p::MIX, 100.0).with(p::LENGTH, 100.0).with(p::TIES, 65535.0);
        let mut a = arp(s);
        a.set_transport(TransportInfo { tempo: Some(bpm), pos_beats: None, playing: false });
        a.reset();
        let y = run(&mut a, &x);
        let wl = (0.040 * SR) as usize;
        let mut row = format!("  {:?}:", ch);
        for &o in offs.iter() {
            let mut worst = f64::MIN;
            for k in 4..(n / step - 1) {
                let b = k * step;
                let (iv, ivp) = (steps[k % 4] as f64, steps[(k + 3) % 4] as f64);
                let a0 = b + (o * 0.001 * SR as f64) as usize;
                let wp = &y[a0..a0 + wl];
                let wx = &x[a0..a0 + wl];
                let lobe = 4.0 * SR as f64 / wl as f64 + 5.0;
                let targets: Vec<f64> = ch.iter().map(|&m| midi(m) * (iv / 12.0).exp2()).collect();
                for &m in ch.iter() {
                    let fp = midi(m) * (ivp / 12.0).exp2();
                    if targets.iter().any(|&ft| (ft - fp).abs() < lobe) {
                        continue;
                    }
                    worst = worst.max(db(probe_bh(wp, fp, SR) / probe_bh(wx, midi(m), SR)));
                }
            }
            row += &format!(" {o:.0} ms {worst:+6.1}");
        }
        println!("{row}");
    }
}

/// G6's reference (diagnostic): the same chords held on one interval (no step), read at the frequencies the
/// previous step would leave: the Poly engine's stationary floor there.
#[test]
#[ignore]
fn gate_g6_stationary_floor() {
    let _g = shared();
    let midi = |m: f64| 440.0 * ((m - 69.0) / 12.0).exp2();
    let chords: [&[f64]; 10] = [
        &[40.0, 47.0, 52.0], &[45.0, 52.0, 57.0], &[50.0, 57.0, 62.0], &[43.0, 47.0, 50.0, 55.0],
        &[48.0, 52.0, 55.0, 60.0], &[52.0, 56.0, 59.0, 64.0], &[57.0, 60.0, 64.0], &[60.0, 64.0, 67.0, 72.0],
        &[64.0, 67.0, 71.0], &[69.0, 72.0, 76.0, 81.0],
    ];
    let pairs: [(f64, f64); 4] = [(7.0, 0.0), (12.0, 7.0), (5.0, 12.0), (0.0, 5.0)];
    for ch in chords.iter() {
        let n = 48000 * 2;
        let mut x = vec![0.0f32; n];
        for &m in ch.iter() {
            for (i, v) in sine(midi(m), n, SR).iter().enumerate() {
                x[i] += v / ch.len() as f32;
            }
        }
        let mut row = format!("  {:?}:", ch);
        let mut worst = f64::MIN;
        for &(iv, ivp) in pairs.iter() {
            let s = custom(&[iv as i32]).with(p::ENGINE, 1.0).with(p::MIX, 100.0).with(p::LENGTH, 100.0).with(p::TIES, 65535.0);
            let y = run(&mut arp(s), &x);
            let (wp, wx) = (&y[48000..48000 + 1920], &x[48000..48000 + 1920]);
            let lobe = 4.0 * SR as f64 / 1920.0 + 5.0;
            let targets: Vec<f64> = ch.iter().map(|&m| midi(m) * (iv / 12.0).exp2()).collect();
            for &m in ch.iter() {
                let fp = midi(m) * (ivp / 12.0).exp2();
                if targets.iter().any(|&ft| (ft - fp).abs() < lobe) {
                    continue;
                }
                worst = worst.max(db(probe_bh(wp, fp, SR) / probe_bh(wx, midi(m), SR)));
            }
        }
        row += &format!(" stationary worst {worst:+6.1} dB");
        println!("{row}");
    }
}

// ---- dormant bypass and arrival (golem-rack, 2027-01-01; gfx-dsp `bypass_kit`) --------------------

/// Timing tests (cost, arrival) run alone: every other test of the crate holds this shared, a timing
/// test holds it exclusive, so the default parallel `cargo test` measures nothing but the pedal.
static TIMING: std::sync::RwLock<()> = std::sync::RwLock::new(());

fn timing() -> std::sync::RwLockWriteGuard<'static, ()> {
    TIMING.write().unwrap_or_else(|e| e.into_inner())
}

fn shared() -> std::sync::RwLockReadGuard<'static, ()> {
    TIMING.read().unwrap_or_else(|e| e.into_inner())
}

mod dormant {
    use super::*;
    use gfx_dsp::bypass_kit as kit;

    /// The defaults: `trigger` Pick, the first figure, 1/16 at 120 bpm.
    const PICKED: [(&str, f32); 1] = [("mix", 60.0)];
    /// `trigger` Engage, Poly engine, `harmony` on, a fifth up.
    const ENGAGED: [(&str, f32); 4] = [("trigger", 0.0), ("engine", 1.0), ("harmony", 1.0), ("shift", 7.0)];
    /// `align` on: the dry delayed by the engine's λ (the reported latency).
    const ALIGNED: [(&str, f32); 2] = [("trigger", 0.0), ("align", 1.0)];

    fn maker(scene: &'static [(&'static str, f32)]) -> impl Fn(usize, &[(&str, f32)]) -> Arp {
        move |block, extra| {
            let mut e = Arp::new();
            for &(k, v) in scene.iter().chain(extra) {
                e.set_param(k, v);
            }
            e.prepare(kit::SR, block, 2);
            e.reset();
            e
        }
    }

    fn mk_default(block: usize) -> Arp {
        let mut e = Arp::new();
        e.prepare(kit::SR, block, 2);
        e.reset();
        e
    }

    /// Bypassed (loaded so, and switched while playing): the input delayed by the reported latency, bit
    /// for bit, L = R and L ≠ R, every block of the kit.
    fn bit_for_bit_delayed(scene: &'static [(&'static str, f32)], moves: &[(&str, f32)]) -> f64 {
        let mk = maker(scene);
        let n = 24000;
        let x = kit::pink(n, 0.1, 21);
        let d = kit::pink(n, 0.02, 22);
        let r: Vec<f32> = x.iter().zip(&d).map(|(a, b)| a + b).collect();
        let mut worst: f64 = 0.0;
        for block in kit::BLOCKS {
            for right in [&x, &r] {
                let mut e = mk(block, &[("bypass", 1.0)]);
                let lat = e.latency();
                let ev: Vec<(usize, &str, f32)> = moves.iter().enumerate().map(|(k, &(id, v))| (4800 * (k + 1), id, v)).collect();
                let (l, rr, _) = kit::render2(&mut e, &x, right, block, &ev);
                assert_eq!(e.latency(), lat);
                for k in lat..n {
                    assert_eq!(l[k].to_bits(), x[k - lat].to_bits(), "block {block}: L at {k}");
                    assert_eq!(rr[k].to_bits(), right[k - lat].to_bits(), "block {block}: R at {k}");
                }
                let mut e = mk(block, &[]);
                let (l, rr, _) = kit::render2(&mut e, &x, right, block, &[(4800, "bypass", 1.0)]);
                let sw = 4800usize.div_ceil(block) * block;
                let bad = (sw..n).rev().find(|&k| l[k].to_bits() != x[k - lat].to_bits() || rr[k].to_bits() != right[k - lat].to_bits());
                let ms = bad.map_or(0.0, |k| (k + 1 - sw) as f64 / 48.0);
                assert!(ms <= 10.5, "block {block}: the delayed input bit for bit {ms} ms after the switch");
                worst = worst.max(ms);
            }
        }
        worst
    }

    #[test]
    fn bypassed_output_is_the_input_bit_for_bit() {
        let _g = shared();
        // a structural change bypassed without a latency change waits for the wake
        let moves = [("figure", 5.0), ("engine", 1.0), ("range", 1.0), ("shift", -5.0)];
        let ms = kit::assert_bit_for_bit(&maker(&PICKED), &moves, 10.5);
        eprintln!("arp Pick: the input bit for bit {ms} ms after the switch");
        let ms = kit::assert_bit_for_bit(&maker(&ENGAGED), &moves, 10.5);
        eprintln!("arp Engage, Poly: the input bit for bit {ms} ms after the switch");
        let ms = bit_for_bit_delayed(&ALIGNED, &[("figure", 3.0), ("mix", 100.0)]);
        eprintln!("arp align: the input delayed by λ bit for bit {ms} ms after the switch");
    }

    /// Dormant with `align`, the dry's latency changed (the engine, or `align` itself): the dry dips as
    /// it does on, the new latency is reported at once and the input delayed by it comes back bit for
    /// bit, then dormant again.
    #[test]
    fn a_latency_change_while_dormant() {
        let _g = shared();
        let n = 48000;
        let x = kit::pink(n, 0.1, 5);
        for (id, v) in [("engine", 1.0f32), ("align", 0.0)] {
            for block in kit::BLOCKS {
                let mut e = maker(&ALIGNED)(block, &[("bypass", 1.0)]);
                let lat0 = e.latency();
                let t = 9600usize.div_ceil(block) * block;
                let (y, _, _) = kit::render2(&mut e, &x, &x, block, &[(t, id, v)]);
                let lat1 = e.latency();
                assert_ne!(lat0, lat1);
                assert!(e.is_dormant(), "{id} block {block}: not dormant again");
                for k in lat0..t {
                    assert_eq!(y[k].to_bits(), x[k - lat0].to_bits());
                }
                let back = (t..n).rev().find(|&k| y[k].to_bits() != x[k - lat1].to_bits()).map_or(t, |k| k + 1);
                let ms = (back - t) as f64 / 48.0;
                assert!(ms <= 200.0, "{id} block {block}: the new latency's input after {ms} ms");
                let pk = y[t..back].iter().fold(0.0f32, |m, v| m.max(v.abs()));
                assert!(pk <= 1.05 * x.iter().fold(0.0f32, |m, v| m.max(v.abs())));
                if block == 128 {
                    eprintln!("arp dormant, {id} → {v}: latency {lat0} → {lat1}, the delayed input bit for bit {ms:.1} ms after");
                }
            }
        }
    }

    #[test]
    fn bypassed_costs_nothing() {
        let _g = timing();
        kit::assert_cheap("arp pick", &maker(&PICKED));
        kit::assert_cheap("arp engage poly", &maker(&ENGAGED));
        kit::assert_cheap("arp align", &maker(&ALIGNED));
    }

    /// Rule 7: woken while the host plays, a `trigger` Beat pattern is where the transport says, the
    /// same step as an arp that was on all along, from the wake's first step boundary.
    #[test]
    fn a_synced_pattern_wakes_on_the_transport() {
        let _g = shared();
        let n = 4 * 48000;
        let x = kit::held_note(n, 146.83);
        for sync in [13.0f32, 10.0] {
            let scene = [("trigger", 2.0), ("sync", sync)];
            let mk = |byp: f32| {
                let mut e = Arp::new();
                for &(k, v) in scene.iter() {
                    e.set_param(k, v);
                }
                e.set_param("bypass", byp);
                e.prepare(kit::SR, 64, 1);
                e.reset();
                e
            };
            let (mut on, mut woken) = (mk(0.0), mk(1.0));
            let t_w = 96000 + 1000 / 64 * 64;
            let (mut a, mut b) = (x.clone(), x.clone());
            let mut diverged = Vec::new();
            let mut dormant_before = false;
            for i in (0..n).step_by(64) {
                let tr = TransportInfo { tempo: Some(120.0), pos_beats: Some(3.25 + i as f64 / 24000.0), playing: true };
                on.set_transport(tr);
                woken.set_transport(tr);
                if i == t_w {
                    dormant_before = woken.is_dormant();
                    woken.set_param("bypass", 0.0);
                }
                on.process(&mut [&mut a[i..i + 64]]);
                woken.process(&mut [&mut b[i..i + 64]]);
                if i > t_w && on.meters().0 != woken.meters().0 {
                    diverged.push(i);
                }
            }
            assert!(dormant_before);
            let last = diverged.last().map_or(0.0, |&i| (i + 64 - t_w) as f64 / 48.0);
            eprintln!("arp Beat, sync {sync}: the woken pattern on the on-all-along's step {last:.1} ms after the wake");
            // the first step after the wake may be the pick-less restart's, the next boundary is the grid's
            assert!(last <= 130.0, "sync {sync}: still off the transport {last} ms after the wake");
        }
    }

    /// Un-bypass on a held note: `trigger` Engage restarts the pattern at step 1 (as engaging always
    /// did), so the reference is the pattern engaged at the switch: a note from silence.
    #[test]
    fn unbypass_and_bypass_on_a_held_note() {
        let _g = shared();
        let x = kit::held_note(96000, 146.83);
        for (name, scene) in [("engage poly", &ENGAGED[..]), ("engage mono", &[("trigger", 0.0), ("shift", 7.0)][..]), ("engage mono low", &[("trigger", 0.0), ("range", 1.0), ("shift", 7.0)][..])] {
            let mk = move |block: usize, extra: &[(&str, f32)]| {
                let mut e = Arp::new();
                for &(k, v) in scene.iter().chain(extra) {
                    e.set_param(k, v);
                }
                e.prepare(kit::SR, block, 2);
                e.reset();
                e
            };
            let s = kit::assert_switches_vs_onset(name, &mk, &x, 40.0);
            eprintln!("arp {name} worst: {s}");
        }
    }

    #[test]
    fn arrival_in_a_chain() {
        let _g = timing();
        let x = kit::held_note(48000, 146.83);
        for scene in [&PICKED[..], &ENGAGED[..]] {
            let r = kit::assert_arrival_best("arp", &mk_default, scene, &x, &|e: &Arp| e.is_dormant(), 10.0, 200.0);
            eprintln!("arp arrival: {r:?}");
        }
    }
}

