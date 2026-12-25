// SPDX-License-Identifier: GPL-3.0-or-later
//! The sequenced filter's own bench (README §2.10 row 4, §9). Gates that print their numbers are
//! `#[ignore]`d: `cargo test -p gfx-seqfilter -- --ignored --nocapture`.

use super::*;
use gfx_dsp::svf::{Svf, SvfMode};

const RATES: [f32; 4] = [44100.0, 48000.0, 96000.0, 192000.0];

fn sf_at(sr: f32, nch: usize, set: &[(usize, f32)]) -> SeqFilter {
    let mut f = SeqFilter::new();
    f.prepare(sr, 512, nch);
    let mut s = Settings::default();
    for &(i, v) in set {
        s = s.with(i, v);
    }
    f.set(s);
    f.reset();
    f
}

fn run(f: &mut SeqFilter, x: &[f32]) -> Vec<f32> {
    let mut y = x.to_vec();
    for c in y.chunks_mut(256) {
        f.process(&mut [c]);
    }
    y
}

fn run2(f: &mut SeqFilter, l: &[f32], r: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let (mut a, mut b) = (l.to_vec(), r.to_vec());
    for (ca, cb) in a.chunks_mut(256).zip(b.chunks_mut(256)) {
        f.process(&mut [ca, cb]);
    }
    (a, b)
}

fn sine(f: f64, amp: f64, n: usize, sr: f32) -> Vec<f32> {
    (0..n).map(|i| (amp * (std::f64::consts::TAU * f * i as f64 / sr as f64).sin()) as f32).collect()
}

fn saw(f: f64, amp: f64, n: usize, sr: f32) -> Vec<f32> {
    (0..n).map(|i| (amp * (2.0 * (f * i as f64 / sr as f64).fract() - 1.0)) as f32).collect()
}

fn peak(y: &[f32]) -> f64 {
    y.iter().fold(0.0f64, |m, v| m.max(v.abs() as f64))
}

fn db(x: f64) -> f64 {
    20.0 * x.max(1e-15).log10()
}

/// Complex amplitude of the component at `f` (Hann window over the slice).
fn phasor(y: &[f32], f: f64, sr: f32) -> (f64, f64) {
    let n = y.len();
    let (mut re, mut im, mut ws) = (0.0, 0.0, 0.0);
    for (i, v) in y.iter().enumerate() {
        let w = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos();
        let a = std::f64::consts::TAU * f * i as f64 / sr as f64;
        re += *v as f64 * w * a.cos();
        im -= *v as f64 * w * a.sin();
        ws += w;
    }
    (2.0 * re / ws, 2.0 * im / ws)
}

fn amp_at(y: &[f32], f: f64, sr: f32) -> f64 {
    let (re, im) = phasor(y, f, sr);
    (re * re + im * im).sqrt()
}

fn freq(y: &[f32], sr: f32) -> f64 {
    let mut first = None;
    let (mut last, mut count) = (0.0, 0usize);
    for i in 0..y.len() - 1 {
        if y[i] < 0.0 && y[i + 1] >= 0.0 {
            let t = i as f64 + y[i] as f64 / (y[i] - y[i + 1]) as f64;
            if first.is_none() {
                first = Some(t);
            } else {
                count += 1;
            }
            last = t;
        }
    }
    first.map_or(f64::NAN, |f| sr as f64 * count as f64 / (last - f))
}

fn hp10k(y: &[f32], sr: f32) -> Vec<f32> {
    let mut a = Svf::new();
    let mut b = Svf::new();
    let fc = 10000.0f32.min(sr * 0.4);
    a.set(SvfMode::HighPass, fc, 0.541_196, 0.0, sr);
    b.set(SvfMode::HighPass, fc, 1.306_563, 0.0, sr);
    y.iter().map(|&v| b.process(a.process(v))).collect()
}

/// A static filter: no clock movement, no contour.
fn still() -> Vec<(usize, f32)> {
    vec![(p::SOURCE, src::OFF as f32), (p::CONTOUR, 0.0)]
}

#[test]
fn clean_is_vcf_bit_identical_at_1x() {
    for sr in [176400.0f32, 192000.0] {
        for ty in 0..3usize {
            for four in [false, true] {
                for drive in [0.0f32, 50.0] {
                    let mut set = still();
                    set.extend([(p::VOICE, voice::CLEAN as f32), (p::TYPE, ty as f32), (p::POLES, four as u8 as f32), (p::DRIVE, drive), (p::CUTOFF, 900.0), (p::RESO, 60.0)]);
                    let mut f = sf_at(sr, 1, &set);
                    let mut rng = gfx_dsp::lfo::Rng::new(9);
                    let x: Vec<f32> = (0..20000).map(|i| 0.5 * rng.bipolar() + 0.3 * (i as f32 * 0.02).sin()).collect();
                    let y = run(&mut f, &x);
                    let mut v = Vcf::new();
                    let drive_db = drive * 0.24;
                    v.set(900.0, clean_q(0.6), VcfType::from_index(ty), four, sr);
                    for (i, (a, b)) in x.iter().zip(&y).enumerate() {
                        let r = v.process(*a, drive_db);
                        assert_eq!(r.to_bits(), b.to_bits(), "sr {sr} type {ty} four {four} drive {drive} at {i}");
                    }
                }
            }
        }
    }
}

#[test]
fn zero_latency_and_mix_does_not_comb() {
    for sr in RATES {
        for vc in [voice::LADDER, voice::SVF, voice::CLEAN] {
            let n = (sr * 0.5) as usize;
            let x = sine(1000.0, 0.1, n, sr);
            let mut set = still();
            set.extend([(p::VOICE, vc as f32), (p::CUTOFF, 3000.0), (p::RESO, 20.0)]);
            let tail = |m: f32| {
                let mut s = set.clone();
                s.push((p::MIX, m));
                let mut f = sf_at(sr, 1, &s);
                let y = run(&mut f, &x);
                phasor(&y[n / 2..], 1000.0, sr)
            };
            let (w, d, h) = (tail(100.0), tail(0.0), tail(50.0));
            let want = ((0.5 * (w.0 + d.0)).powi(2) + (0.5 * (w.1 + d.1)).powi(2)).sqrt();
            let got = (h.0 * h.0 + h.1 * h.1).sqrt();
            assert!((db(got) - db(want)).abs() < 0.1, "sr {sr} voice {vc}: {:.3} vs {:.3} dB", db(got), db(want));
            // the dry path at mix 0 is the input within the half-band's ripple, its phase a small lag
            assert!((db((d.0 * d.0 + d.1 * d.1).sqrt()) - db(0.1)).abs() < 0.01);
        }
    }
    // no delay line: the dry path's group delay at 1 kHz is the half-band cascade's phase, < 0.2 ms
    for sr in RATES {
        let n = (sr * 0.5) as usize;
        let x = sine(1000.0, 0.1, n, sr);
        let mut f = sf_at(sr, 1, &[(p::MIX, 0.0)]);
        let y = run(&mut f, &x);
        let (a, b) = (phasor(&x[n / 2..], 1000.0, sr), phasor(&y[n / 2..], 1000.0, sr));
        let lag = (a.1.atan2(a.0) - b.1.atan2(b.0)).rem_euclid(std::f64::consts::TAU) / std::f64::consts::TAU;
        assert!(lag < 0.2, "sr {sr}: group delay {:.3} ms at 1 kHz", lag);
    }
}

#[test]
fn beat_sync_lands_step_one_on_the_grid() {
    let sr = 48000.0;
    let mut f = sf_at(sr, 1, &[(p::STEPS, 4.0)]);
    // 120 BPM, playing from beat 9 (bar 3.2): 1/16 steps, 4 steps = one beat: step 1 on every beat
    let spb = sr as f64 / 2.0;
    let n = (sr * 3.0) as usize;
    let mut y = vec![0.0f32; n];
    let mut meters = Vec::new();
    for (i, c) in y.chunks_mut(64).enumerate() {
        f.set_transport(TransportInfo { tempo: Some(120.0), pos_beats: Some(9.0 + (i * 64) as f64 / spb), playing: true });
        f.process(&mut [c]);
        meters.push(f.meters().0);
    }
    // each block of 64 that starts on a beat (every 24000 samples = 375 blocks) reads step 1
    for k in 0..6 {
        let b = k * 375;
        assert_eq!(meters[b], 1.0, "beat {k}");
        assert_eq!(meters[b + 94], 2.0, "beat {k} + 1/16");
    }
}

#[test]
fn glide_floor_slew_slide_and_contour() {
    let sr = 48000.0;
    let n = (sr * 0.6) as usize;
    let x = vec![0.0f32; n];
    // sync Off at 10 steps / s: 4800 samples per step; steps 0 / +12
    let mut set = vec![(p::SYNC, 0.0), (p::RATE, 10.0), (p::TRIGGER, 0.0), (p::CUTOFF, 400.0)];
    for i in 0..16 {
        set.push((p::S1 + i, if i % 2 == 0 { 0.0 } else { 12.0 }));
    }
    let fc_trace = |set: &[(usize, f32)]| {
        let mut f = sf_at(sr, 1, set);
        let mut out = Vec::new();
        let mut y = x.clone();
        for c in y.chunks_mut(1) {
            f.process(&mut [c]);
            out.push(f.meters().1 as f64);
        }
        out
    };
    // slew 0: the step from 400 to 800 Hz takes the 1 ms floor (48 samples) give or take a control block
    let t = fc_trace(&set);
    let (b, e) = (4800usize, 4800 + 200);
    let rising: Vec<usize> = (b..e).filter(|&i| t[i] > 401.0 && t[i] < 799.0).collect();
    let dur = rising.len() as f64 / sr as f64 * 1000.0;
    assert!((0.9..=1.25).contains(&dur), "slew 0: transition {dur:.3} ms");
    // slew 100 %: linear in semitones across the whole step
    let mut s2 = set.clone();
    s2.push((p::SLEW, 100.0));
    let t = fc_trace(&s2);
    let mid = 12.0 * (t[4800 + 2400] / 400.0).log2();
    assert!((mid - 6.0).abs() < 0.1, "slew 100 %: half-way at {mid:.2} st");
    // a slide bit on step 2 (outgoing): step 3 glides over its whole length and the contour does not fire
    let mut s3 = set.clone();
    s3.extend([(p::SLIDE, 2.0), (p::CONTOUR, 50.0), (p::DECAY, 50.0)]);
    let t = fc_trace(&s3);
    let at = |i: usize| 12.0 * (t[i] / 400.0).log2();
    // step 3 (from 9600): half-way through it the glide from 12 to 0 st is half done; no contour bump
    assert!((at(9600 + 2400) - 6.0).abs() < 0.3, "slide: {:.2} st half-way", at(9600 + 2400));
    // contour: on step 1 the peak is 24 st (50 %), 1 ms after the boundary; 1 % of it at the decay
    let peak_st = at(48 + 2);
    assert!((peak_st - 24.0).abs() < 1.2, "contour peak {peak_st:.2} st");
    let at_decay = at(48 + 2400);
    assert!(at_decay.abs() < 0.24 * 1.05 + 0.05, "contour after its decay {at_decay:.3} st");
    // accent: + accent_depth (50 % → 12 st) and half the decay
    let mut s4 = set.clone();
    s4.extend([(p::ACCENT, 1.0), (p::CONTOUR, 50.0), (p::DECAY, 100.0), (p::ACCENT_DEPTH, 50.0)]);
    let t = fc_trace(&s4);
    let at = |i: usize| 12.0 * (t[i] / 400.0).log2();
    assert!((at(50) - 36.0).abs() < 1.8, "accent peak {:.2}", at(50));
    assert!((at(48 + 2400) - 0.36).abs() < 0.1, "accent decay {:.3}", at(48 + 2400));
}

#[test]
fn quantize_rounds_to_semitones() {
    let sr = 48000.0;
    let mut set = vec![(p::SYNC, 0.0), (p::RATE, 10.0), (p::TRIGGER, 0.0), (p::QUANTIZE, 1.0), (p::DEPTH, 63.0)];
    for i in 0..16 {
        set.push((p::S1 + i, 7.0 + i as f32 * 0.37));
    }
    let mut f = sf_at(sr, 1, &set);
    let mut y = vec![0.0f32; 48000];
    for (k, c) in y.chunks_mut(1).enumerate() {
        f.process(&mut [c]);
        if k % 4800 == 4000 {
            let st = 12.0 * (f.meters().1 as f64 / 400.0).log2();
            assert!((st - st.round()).abs() < 1e-3, "{st}");
        }
    }
}

#[test]
fn pick_restarts_once_per_pick() {
    let sr = 48000.0;
    let n = (sr * 2.0) as usize;
    // plucks every 0.4 s: a decaying 196 Hz tone with a noisy attack
    let mut rng = gfx_dsp::lfo::Rng::new(4);
    let x: Vec<f32> = (0..n)
        .map(|i| {
            let t = (i % 19200) as f32 / sr;
            let a = (-t * 8.0).exp();
            a * (0.4 * (std::f32::consts::TAU * 196.0 * i as f32 / sr).sin() + 0.2 * rng.bipolar() * (-t * 300.0).exp())
        })
        .collect();
    let mut f = sf_at(sr, 1, &[(p::TRIGGER, trig::PICK as f32)]);
    let _ = run(&mut f, &x);
    let (restarts, picks) = f.counters();
    assert_eq!(picks, 5, "picks");
    assert_eq!(restarts, 5);
}

#[test]
fn stereo_phase_zero_is_mono_and_180_reads_half_a_pattern_ahead() {
    let sr = 48000.0;
    let n = 30000;
    let x = saw(110.0, 0.3, n, sr);
    let mut f = sf_at(sr, 2, &[]);
    let (l, r) = run2(&mut f, &x, &x);
    assert_eq!(l, r);
    // 180°: steps 16, R reads step k + 8; with s = 0 everywhere but step 9, L's step 9 is R's step 1
    let mut set = vec![(p::STEREO_PHASE, 180.0), (p::TRIGGER, 0.0)];
    for i in 0..16 {
        set.push((p::S1 + i, if i == 8 { 24.0 } else { 0.0 }));
    }
    let mut f = sf_at(sr, 2, &set);
    let (l, r) = run2(&mut f, &x, &x);
    // step 1 of L (0 st, dark) is step 9 of R (24 st, bright): R has more HF in the first step
    let step = (sr as f64 / 8.0) as usize;
    let hf = |y: &[f32]| peak(&hp10k(y, sr)[step / 4..step - 100]);
    assert!(hf(&r) > 4.0 * hf(&l), "R {:.2e} L {:.2e}", hf(&r), hf(&l));
}

#[test]
fn bass_keep_leaves_the_fundamental() {
    let sr = 48000.0;
    let n = (sr * 1.0) as usize;
    let x = sine(41.2, 0.3, n, sr);
    // a transparent filter: the bands sum to an all-pass, the fundamental within 0.2 dB
    let mut f = sf_at(sr, 1, &[(p::BASS_KEEP, 80.0), (p::CUTOFF, 18000.0), (p::RESO, 0.0), (p::VOICE, 2.0), (p::SOURCE, 3.0)]);
    let y = run(&mut f, &x);
    let g = db(amp_at(&y[n / 2..], 41.2, sr) / 0.3);
    assert!(g.abs() < 0.2, "41 Hz under bass_keep 80 Hz, open filter: {g:.2} dB");
    // the filter removes the highs entirely (a high-pass at 2 kHz): the low band alone, LR4's
    // 1 / (1 + (f / fc)⁴) = −0.58 dB at 41 Hz
    let mut f = sf_at(sr, 1, &[(p::BASS_KEEP, 80.0), (p::CUTOFF, 2000.0), (p::TYPE, 2.0)]);
    let y = run(&mut f, &x);
    let g = db(amp_at(&y[n / 2..], 41.2, sr) / 0.3);
    assert!((g + 0.58).abs() < 0.1, "41 Hz under bass_keep 80 Hz through a high-pass at 2 kHz: {g:.2} dB");
}

#[test]
fn every_source_order_and_rate_is_deterministic_and_finite() {
    for sr in RATES {
        let n = (sr * 0.4) as usize;
        let x = saw(98.0, 0.4, n, sr);
        for source in 0..4 {
            for order in 0..6 {
                let set = [(p::SOURCE, source as f32), (p::ORDER, order as f32), (p::CONTOUR, 30.0), (p::ACCENT, 0x1111 as f32), (p::SLIDE, 0x0404 as f32), (p::SWING, 30.0), (p::STEPS, 7.0)];
                let mut a = sf_at(sr, 1, &set);
                let ya = run(&mut a, &x);
                a.reset();
                let yb = run(&mut a, &x);
                assert_eq!(ya, yb, "sr {sr} source {source} order {order}");
                assert!(ya.iter().all(|v| v.is_finite()));
            }
        }
    }
}

/// Free self-oscillation of the plugin (source Off), from silence: the output.
fn sing(sr: f32, vc: usize, ty: usize, reso: f32, cutoff: f32, secs: f32) -> Vec<f32> {
    let mut set = still();
    set.extend([(p::VOICE, vc as f32), (p::TYPE, ty as f32), (p::RESO, reso), (p::CUTOFF, cutoff), (p::SING, 1.0)]);
    let mut f = sf_at(sr, 1, &set);
    let mut x = vec![0.0f32; (sr * secs) as usize];
    x[0] = 0.3;
    run(&mut f, &x)
}

#[test]
fn self_oscillation_level_per_type() {
    // README §2.4 item 4: between −18 and −6 dBFS at drive 0, level 0, reso 100 %; Notch does not sing
    let sr = 48000.0;
    for vc in [voice::LADDER, voice::SVF] {
        let mut lp = 0.0;
        for ty in 0..5usize {
            let y = sing(sr, vc, ty, 100.0, 500.0, 3.0);
            let pk = db(peak(&y[y.len() - 4800..]));
            if ty == 0 {
                lp = amp_at(&y[y.len() - 24000..], freq(&y[y.len() - 24000..], sr), sr);
            }
            if ty == 3 {
                let f0 = 500.0;
                let a = amp_at(&y[y.len() - 24000..], f0, sr);
                assert!(db(a) < db(lp) - 30.0, "voice {vc} Notch fundamental {:.1} dB vs LP {:.1}", db(a), db(lp));
            } else {
                assert!((-18.0..=-6.0).contains(&pk), "voice {vc} type {ty}: {pk:.1} dBFS");
            }
        }
    }
}

#[test]
fn tuned_self_oscillation_through_the_oversampler() {
    // the tuning column applied: within ±5 c of `cutoff`, 80 Hz – 5 kHz, 92 – 100 %
    for sr in RATES {
        for vc in [voice::LADDER, voice::SVF] {
            for reso in [94.0f32, 100.0] {
                for fc in [110.0f32, 1000.0, 4000.0] {
                    let y = sing(sr, vc, 0, reso, fc, if fc < 200.0 { 5.0 } else { 2.5 });
                    let f = freq(&y[y.len() * 3 / 4..], sr);
                    let c = 1200.0 * (f / fc as f64).log2();
                    assert!(c.abs() <= 5.0, "sr {sr} voice {vc} reso {reso} fc {fc}: {c:+.2} c");
                }
            }
        }
    }
}

#[test]
fn gated_tail_dies_and_free_keeps_singing() {
    let sr = 48000.0;
    for vc in [voice::LADDER, voice::SVF] {
        for fc in [80.0f32, 1000.0] {
            let n = (sr * 3.0) as usize;
            let on = (sr * 1.0) as usize;
            let x: Vec<f32> = saw(55.0, 0.2, n, sr).iter().enumerate().map(|(i, v)| if i < on { *v } else { 0.0 }).collect();
            let mut set = still();
            set.extend([(p::VOICE, vc as f32), (p::RESO, 100.0), (p::CUTOFF, fc)]);
            let mut f = sf_at(sr, 1, &set);
            let y = run(&mut f, &x);
            let tail = db(peak(&y[on + sr as usize..on + sr as usize + 4800]));
            assert!(tail <= -90.0, "voice {vc} fc {fc}: Gated tail {tail:.1} dBFS 1 s after");
            set.push((p::SING, 1.0));
            let mut f = sf_at(sr, 1, &set);
            let y = run(&mut f, &x);
            let a = db(peak(&y[n - 9600..n - 4800]));
            let b = db(peak(&y[n - 4800..]));
            assert!(a > -30.0 && (a - b).abs() < 1.0, "voice {vc} fc {fc}: Free {a:.1} / {b:.1} dBFS");
        }
    }
}

#[test]
fn envelope_is_level_independent() {
    let sr = 48000.0;
    // after the slow level has settled (1.5 s one-pole from −40 dB): the last 4 s of 12
    let n = (sr * 12.0) as usize;
    let mean_e = |amp: f32| {
        let x: Vec<f32> = (0..n)
            .map(|i| {
                let t = (i % 12000) as f32 / sr;
                amp * (-t * 9.0).exp() * (std::f32::consts::TAU * 220.0 * i as f32 / sr).sin()
            })
            .collect();
        let mut f = sf_at(sr, 1, &[(p::ENV_AMT, 100.0)]);
        let mut acc = 0.0f64;
        let mut cnt = 0;
        let mut y = x.clone();
        for (k, c) in y.chunks_mut(64).enumerate() {
            f.process(&mut [c]);
            if k * 64 > n * 2 / 3 {
                acc += f.env_pos as f64;
                cnt += 1;
            }
        }
        acc / cnt as f64
    };
    let e = [mean_e(0.0316), mean_e(0.1), mean_e(0.316)];
    let m = (e[0] + e[1] + e[2]) / 3.0;
    assert!(e.iter().all(|v| (v - m).abs() <= 0.1 * m.max(0.05)), "{e:?}");
}

#[test]
fn structural_changes_do_not_click() {
    // type / poles / voice under a held chord at reso 85 %: HF burst ≤ −50 dB re the peak
    let sr = 48000.0;
    let n = (sr * 0.6) as usize;
    let x: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f32 / sr;
            0.15 * ((std::f32::consts::TAU * 110.0 * t).sin() + (std::f32::consts::TAU * 164.8 * t).sin() + (std::f32::consts::TAU * 220.0 * t).sin())
        })
        .collect();
    let mut worst = (f64::MIN, String::new());
    for (pi, from, to) in [(p::TYPE, 0.0, 1.0), (p::TYPE, 0.0, 2.0), (p::TYPE, 1.0, 4.0), (p::POLES, 1.0, 0.0), (p::VOICE, 0.0, 1.0), (p::VOICE, 1.0, 2.0), (p::VOICE, 2.0, 0.0)] {
        let mut set = still();
        set.extend([(p::RESO, 85.0), (p::CUTOFF, 900.0), (pi, from)]);
        let mut f = sf_at(sr, 1, &set);
        let mut y = x.clone();
        let half = n / 2;
        {
            let (a, b) = y.split_at_mut(half);
            for c in a.chunks_mut(256) {
                f.process(&mut [c]);
            }
            f.set(f.settings().with(pi, to));
            for c in b.chunks_mut(256) {
                f.process(&mut [c]);
            }
        }
        let hp = hp10k(&y, sr);
        let after = peak(&hp[half..half + n / 10]);
        let steady = peak(&hp[n / 4..half]).max(peak(&hp[n - n / 4..]));
        let rel = db((after - steady).max(0.0)) - db(peak(&y));
        if rel > worst.0 {
            worst = (rel, format!("{} {from} → {to}", PARAMS[pi].id));
        }
    }
    assert!(worst.0 <= -50.0, "{worst:?}");
}

#[test]
fn hold_freezes_the_lfo_and_the_clock_runs_on() {
    // 1/16 at 120 BPM (6000 samples a step), Engage from reset
    let sr = 48000.0;
    let mut f = sf_at(sr, 1, &[(p::SOURCE, src::LFO as f32), (p::TRIGGER, 0.0)]);
    let mut y = vec![0.0f32; 4800];
    run(&mut f, &y);
    f.set(f.settings().with(p::HOLD, 1.0));
    f.process(&mut [&mut y[..64]]);
    let fc0 = f.meters().1;
    let step0 = f.meters().0;
    let mut y = vec![0.0f32; 9600];
    for c in y.chunks_mut(64) {
        f.process(&mut [c]);
        assert!((f.meters().1 - fc0).abs() < 1e-3 * fc0, "held");
        assert_eq!(f.meters().0, step0, "the sounding step stays");
    }
    // released: at the next boundary it plays the clock's step, not the one after the frozen step
    f.set(f.settings().with(p::HOLD, 0.0));
    let mut y = vec![0.0f32; 6100];
    run(&mut f, &y[..]);
    y.clear();
    let total = 4800 + 64 + 9600 + 6100;
    assert_eq!(f.meters().0 as usize, total / 6000 % 16 + 1);
}

// ------------------------------------------------------------------------------------------------
// Gate row 4: clicks at step edges at full resonance

/// The row's HF measure at every step edge, worst over the edges (dB re the output peak).
fn row4_case(sr: f32, vc: usize, reso: f32, bpm: f64) -> f64 {
    let render = |slew: f32| {
        let mut set = vec![(p::VOICE, vc as f32), (p::SYNC, 16.0), (p::TRIGGER, 0.0), (p::CUTOFF, 400.0), (p::RESO, reso), (p::SLEW, slew), (p::TYPE, 0.0)];
        for i in 0..16 {
            set.push((p::S1 + i, if i % 2 == 0 { 0.0 } else { 36.0 }));
        }
        let mut f = sf_at(sr, 1, &set);
        f.set_transport(TransportInfo { tempo: Some(bpm), pos_beats: None, playing: false });
        let x = saw(110.0, 0.3, (sr * 1.2) as usize, sr);
        run(&mut f, &x)
    };
    let a = render(0.0);
    let b = render(50.0);
    let (ha, hb) = (hp10k(&a, sr), hp10k(&b, sr));
    let out_peak = peak(&a);
    // the steady peak of the same pattern at slew 50 %, past the first 100 ms
    let steady = peak(&hb[(0.1 * sr) as usize..]);
    let step = sr as f64 * 60.0 / bpm * 0.125;
    let win = (0.005 * sr) as usize;
    let mut worst = f64::MIN;
    let mut k = 4;
    loop {
        let e = (k as f64 * step).round() as usize;
        if e + win >= a.len() {
            break;
        }
        let excess = (peak(&ha[e..e + win]) - steady).max(0.0);
        worst = worst.max(db(excess) - db(out_peak));
        k += 1;
    }
    worst
}

#[test]
#[ignore]
fn gate_row4_step_clicks() {
    println!("== Row 4: HF burst at each step edge re the output peak (≤ −50 dB): steps 0 / +36 st from 400 Hz, Low-pass 4, slew 0 vs 50 %, 110 Hz saw");
    let mut all = f64::MIN;
    for sr in RATES {
        for vc in [voice::LADDER, voice::SVF, voice::CLEAN] {
            for reso in [89.0f32, 100.0] {
                for bpm in [200.0, 800.0] {
                    let w = row4_case(sr, vc, reso, bpm);
                    all = all.max(w);
                    println!("  {sr:6.0} {} reso {reso:3.0} % 1/32 at {bpm:3.0} BPM ({:4.1} ms): worst {w:6.1} dB", ["Ladder", "SVF   ", "Clean "][vc], 60000.0 / bpm * 0.125);
                }
            }
        }
    }
    println!("  worst {all:.1} dB");
    assert!(all <= -50.0, "row 4 fails");
}

/// CPU per sample (ns), mono, at 48 kHz, per voice: printed (the bench's `check` times the defaults).
#[test]
#[ignore]
fn cpu_per_voice() {
    let sr = 48000.0;
    let x = saw(110.0, 0.3, (sr * 5.0) as usize, sr);
    for vc in [voice::LADDER, voice::SVF, voice::CLEAN] {
        for sr in [48000.0f32, 96000.0, 192000.0] {
            let mut f = sf_at(sr, 1, &[(p::VOICE, vc as f32)]);
            let t = std::time::Instant::now();
            let _ = run(&mut f, &x);
            println!("  {} at {sr:6.0}: {:.0} ns / sample", ["Ladder", "SVF", "Clean"][vc], t.elapsed().as_secs_f64() * 1e9 / x.len() as f64);
        }
    }
}

