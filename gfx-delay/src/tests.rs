// SPDX-License-Identifier: GPL-3.0-or-later
//! The delay's own bench suite (README.md §5).

use super::*;

const SR: f32 = 48000.0;

fn dl(s: Settings) -> Delay {
    let mut d = Delay::new();
    d.prepare(SR, 4800, 2);
    d.set(s);
    d.set_transport(TransportInfo { tempo: Some(120.0), pos_beats: None, playing: false });
    d.reset();
    d
}

fn run(d: &mut Delay, l: &mut [f32], r: &mut [f32]) {
    for (a, b) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
        d.process(&mut [a, b]);
    }
}

/// A wet-only, flat digital delay with no feedback, to measure the line itself.
fn plain() -> Settings {
    Settings::default().with(p::FEEDBACK, 0.0).with(p::MIX, 100.0).with(p::KILL_DRY, 1.0).with(p::MOD, 0.0).with(p::LOW_CUT, 20.0)
}

fn first_peak(v: &[f32]) -> usize {
    v.iter().enumerate().fold((0, 0.0f32), |(bi, bv), (i, x)| if x.abs() > bv { (i, x.abs()) } else { (bi, bv) }).0
}

#[test]
fn sync_lands_on_the_sample() {
    let _g = crate::dormant_kit::shared();
    for t in 0..9 {
        let mut d = dl(plain().with(p::TIME, t as f32));
        let n = 4 * 48000;
        let mut l = vec![0.0f32; n];
        l[100] = 1.0;
        let mut r = l.clone();
        run(&mut d, &mut l, &mut r);
        let want = 100.0 + NOTES[t] * 24000.0; // 120 BPM: 24,000 samples per beat
        let got = first_peak(&l) as f64;
        assert!((got - want).abs() <= 1.0, "time {t}: peak at {got}, want {want}");
    }
}

#[test]
fn self_oscillation_is_bounded_and_recovers() {
    let _g = crate::dormant_kit::shared();
    let mut d = dl(Settings::default().with(p::FEEDBACK, 110.0).with(p::MIX, 100.0).with(p::TIME, 9.0).with(p::TIME_MS, 50.0));
    let mut r = Rng::new(1);
    let mut l: Vec<f32> = (0..48000 * 10).map(|i| if i < 4800 { 0.5 * r.bipolar() } else { 0.0 }).collect();
    let mut rr = l.clone();
    run(&mut d, &mut l, &mut rr);
    let pk = l[48000 * 8..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(pk.is_finite() && pk < 2.0 && pk > 0.01, "level {pk}");
    d.set(d.settings().with(p::FEEDBACK, 30.0));
    let mut l2 = vec![0.0f32; 48000 * 3];
    let mut r2 = l2.clone();
    run(&mut d, &mut l2, &mut r2);
    let tail = l2[48000 * 2..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(tail < 1e-3, "does not recover: {tail}");
}

#[test]
fn hold_sustains_flat() {
    let _g = crate::dormant_kit::shared();
    let mut d = dl(Settings::default().with(p::FEEDBACK, 50.0).with(p::MIX, 100.0).with(p::KILL_DRY, 1.0).with(p::TIME, 9.0).with(p::TIME_MS, 300.0));
    let n = 48000;
    let mut l: Vec<f32> = (0..n).map(|i| 0.3 * (TAU as f32 * 440.0 * i as f32 / SR).sin()).collect();
    let mut r = l.clone();
    run(&mut d, &mut l, &mut r);
    d.set(d.settings().with(p::HOLD, 1.0));
    let mut l: Vec<f32> = (0..48000 * 30).map(|i| 0.3 * (TAU as f32 * 440.0 * i as f32 / SR).sin()).collect();
    let mut r = l.clone();
    run(&mut d, &mut l, &mut r);
    let rms = |v: &[f32]| (v.iter().map(|s| (*s as f64).powi(2)).sum::<f64>() / v.len() as f64).sqrt();
    let (a, b) = (rms(&l[48000..48000 * 3]), rms(&l[48000 * 27..48000 * 29]));
    assert!((20.0 * (b / a).log10()).abs() < 0.5, "hold drifts {:.2} dB", 20.0 * (b / a).log10());
}

#[test]
fn mono_mode_is_mono() {
    let _g = crate::dormant_kit::shared();
    let mut d = dl(Settings::default());
    let mut r0 = Rng::new(2);
    let mut l: Vec<f32> = (0..48000).map(|_| 0.3 * r0.bipolar()).collect();
    let mut r: Vec<f32> = (0..48000).map(|_| 0.3 * r0.bipolar()).collect();
    let (dl_, dr_) = (l.clone(), r.clone());
    run(&mut d, &mut l, &mut r);
    // wet identical on both sides: out − dry is the same
    for i in 0..48000 {
        assert!(((l[i] - dl_[i]) - (r[i] - dr_[i])).abs() < 1e-6);
    }
}

#[test]
fn ducking_holds_the_repeats_down_while_playing() {
    let _g = crate::dormant_kit::shared();
    let s = Settings::default().with(p::DUCK, 12.0).with(p::FEEDBACK, 50.0).with(p::MIX, 100.0).with(p::KILL_DRY, 1.0).with(p::TIME, 9.0).with(p::TIME_MS, 100.0);
    let level = |duck: f32| {
        let mut d = dl(s.with(p::DUCK, duck));
        let mut l: Vec<f32> = (0..48000).map(|i| 0.3 * (TAU as f32 * 330.0 * i as f32 / SR).sin()).collect();
        let mut r = l.clone();
        run(&mut d, &mut l, &mut r);
        l[24000..].iter().fold(0.0f32, |m, v| m.max(v.abs()))
    };
    let db = 20.0 * (level(12.0) / level(0.0)).log10();
    assert!((db + 12.0).abs() < 1.0, "{db:.2} dB");
}

#[test]
fn reverse_plays_windows_backwards() {
    let _g = crate::dormant_kit::shared();
    // a rising ramp comes back falling
    let mut d = dl(plain().with(p::DIRECTION, 1.0).with(p::TIME, 9.0).with(p::TIME_MS, 200.0));
    let n = 48000;
    let mut l: Vec<f32> = (0..n).map(|i| ((i % 9600) as f32 / 9600.0) * 0.5).collect();
    let mut r = l.clone();
    run(&mut d, &mut l, &mut r);
    let slope: f32 = l[24000..40000].windows(2).map(|w| (w[1] - w[0]).signum()).sum();
    assert!(slope < 0.0, "mostly falling: {slope}");
}

#[test]
fn loop_pitch_climbs_each_repeat() {
    let _g = crate::dormant_kit::shared();
    let mut d = dl(plain().with(p::LOOP_PITCH, 12.0).with(p::FEEDBACK, 60.0).with(p::TIME, 9.0).with(p::TIME_MS, 250.0).with(p::HIGH_CUT, 20000.0));
    let n = 48000;
    let mut l: Vec<f32> = (0..n).map(|i| if i < 4800 { 0.3 * (TAU as f32 * 220.0 * i as f32 / SR).sin() } else { 0.0 }).collect();
    let mut r = l.clone();
    run(&mut d, &mut l, &mut r);
    // the 2nd repeat (≈ 500 ms + the shifter's window) is near 880 Hz: count zero crossings
    let seg = &l[26400..29000];
    let zc = seg.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count() as f32;
    let f = zc / (seg.len() as f32 / SR);
    assert!((f / 880.0 - 1.0).abs() < 0.05, "{f} Hz");
}

#[test]
fn bypassed_it_is_its_input_whatever_the_dry() {
    let _g = crate::dormant_kit::shared();
    // a scene that turns the block off must hear the guitar, even with `kill_dry` on (golem, 2026-12-14: silent scenes)
    for trails in [0.0, 1.0] {
        for (kill, mix) in [(1.0, 100.0), (0.0, 100.0), (0.0, 30.0)] {
            let on = Settings::default().with(p::KILL_DRY, kill).with(p::MIX, mix).with(p::TRAILS, trails);
            let x: Vec<f32> = (0..24000).map(|i| 0.3 * (i as f32 * 0.05).sin()).collect();
            // loaded bypassed: the input from the first sample
            let mut e = dl(on.with(p::BYPASS, 1.0));
            let (mut l, mut r) = (x.clone(), x.clone());
            run(&mut e, &mut l, &mut r);
            let d = l.iter().zip(&x).fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
            assert!(d < 1e-5, "trails {trails} kill {kill} mix {mix}: {d} off the input");
            // switched off while playing a silent line: back to the input, then `kill_dry` again once on
            let mut e = dl(on);
            let mut z = vec![0.0f32; 4800];
            run(&mut e, &mut z.clone(), &mut z);
            e.set(on.with(p::BYPASS, 1.0));
            run(&mut e, &mut z.clone(), &mut z); // the input gate's fade: with trails on, what enters it still echoes
            let (mut l, mut r) = (x.clone(), x.clone());
            run(&mut e, &mut l, &mut r);
            let d = l[4800..].iter().zip(&x[4800..]).fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
            assert!(d < 1e-4, "switched off, trails {trails} kill {kill} mix {mix}: {d} off the input");
            if kill > 0.5 {
                e.set(on);
                let mut z = vec![0.0f32; 48000];
                run(&mut e, &mut z.clone(), &mut z);
                let mut l = vec![0.0f32; 64];
                l[0] = 1.0;
                let mut r = l.clone();
                run(&mut e, &mut l, &mut r);
                assert!(l[0].abs() < 1e-3, "kill_dry lost after a bypass: {}", l[0]);
            }
        }
    }
}

#[test]
fn trails_off_the_bypass_is_cheap_and_leaves_no_old_tail() {
    let _t = crate::dormant_kit::timing();
    // until 0.8.3 the lines were cleared on every sample of such a bypass: 16× real time. Once is enough.
    let base = Settings::default().with(p::KILL_DRY, 1.0).with(p::MIX, 100.0).with(p::TRAILS, 0.0);
    let x: Vec<f32> = (0..48000).map(|i| 0.3 * (i as f32 * 0.05).sin()).collect();
    let time = |s: Settings| {
        let mut e = dl(s);
        let (mut l, mut r) = (x.clone(), x.clone());
        let t = std::time::Instant::now();
        run(&mut e, &mut l, &mut r);
        t.elapsed()
    };
    let (playing, bypassed) = (time(base), time(base.with(p::BYPASS, 1.0)));
    assert!(bypassed < playing * 5 + std::time::Duration::from_millis(50), "bypassed {bypassed:?}, playing {playing:?}");
    // played, switched off for a second of playing, then on: nothing of before the bypass comes back
    let mut e = dl(base);
    let (mut l, mut r) = (x.clone(), x.clone());
    run(&mut e, &mut l, &mut r);
    e.set(base.with(p::BYPASS, 1.0));
    let (mut l, mut r) = (x.clone(), x.clone());
    run(&mut e, &mut l, &mut r);
    let d = l[4800..].iter().zip(&x[4800..]).fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
    assert!(d < 1e-4, "bypassed: {d} off the input");
    e.set(base);
    let mut l = vec![0.0f32; 24000];
    let mut r = l.clone();
    run(&mut e, &mut l, &mut r);
    let pk = l.iter().chain(&r).fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(pk < 1e-4, "an old tail after the bypass: {pk}");
}

// ---- dormant bypass and golem's arrival of a patch (golem-rack, 2027-01-01; gfx-fuzz the reference)

use crate::dormant_kit as dk;

/// Dotted quarter cascade (factory): Digital, 1/4, Dotted + Quarter, Ping-Pong; trails off unless asked.
const CASCADE: [(&str, f32); 9] = [("model", 0.0), ("time", 1.0), ("taps", 4.0), ("feedback", 35.0), ("mix", 40.0), ("stereo", 2.0), ("high_cut", 7000.0), ("low_cut", 150.0), ("trails", 0.0)];
/// Echoplex single repeat with `kill_dry` (Tape, 330 ms, 100 %).
const KILL: [(&str, f32); 6] = [("model", 1.0), ("time", 9.0), ("time_ms", 330.0), ("mix", 100.0), ("kill_dry", 1.0), ("trails", 0.0)];

fn make(set: &[(&str, f32)], block: usize) -> Delay {
    let mut e = Delay::new();
    for &(k, v) in set {
        e.set_param(k, v);
    }
    e.prepare(48000.0, block, 2);
    e.reset();
    e
}

#[test]
fn bypassed_output_is_the_input_bit_for_bit() {
    let _g = crate::dormant_kit::shared();
    let ev = [(4800, "model", 1.0), (9600, "time_ms", 900.0), (12000, "stereo", 3.0)];
    dk::bit_for_bit(make, &CASCADE, &ev, 960, 0);
    dk::bit_for_bit(make, &KILL, &ev, 960, 0);
    // trails on: dormant once the repeats have rung out (35 % feedback, 1/4 at 120: ≈ 6 s)
    let mut t = CASCADE.to_vec();
    t[8].1 = 1.0;
    dk::bit_for_bit(make, &t, &[], 48000 * 8, 0);
}

#[test]
fn bypassed_costs_nothing() {
    let _t = dk::timing();
    dk::cost(make, &CASCADE);
    dk::cost(make, &KILL);
}

#[test]
fn trails_then_dormant() {
    let _g = crate::dormant_kit::shared();
    // trails on: the repeats ring out on their own, then dormant; woken, nothing of before
    for (fb, model) in [(35.0, 0.0), (60.0, 1.0), (10.0, 2.0)] {
        let mut set = CASCADE.to_vec();
        set[8].1 = 1.0;
        set[3].1 = fb;
        set[0].1 = model;
        let mut e = make(&set, 128);
        let x = dk::pink(48000, 0.2, 3);
        dk::render2(&mut e, &x, &x, 128, &[]);
        e.set_param("bypass", 1.0);
        let z = vec![0.0f32; 48000 * 30];
        let mut at = None;
        for (k, c) in z.chunks(128).enumerate() {
            let (mut a, mut b) = (c.to_vec(), c.to_vec());
            e.process(&mut [&mut a, &mut b]);
            if e.is_dormant() && at.is_none() {
                at = Some(k * 128);
                break;
            }
        }
        let ms = at.map(|k| k as f64 / 48.0);
        eprintln!("feedback {fb} %, model {model}, trails: dormant {ms:?} ms after the bypass");
        assert!(ms.is_some(), "never dormant");
        e.set_param("bypass", 0.0);
        let (a, b, _) = dk::render2(&mut e, &z[..96000], &z[..96000], 128, &[]);
        let pk = a.iter().chain(&b).fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(pk < 1e-6, "an old repeat came back: {pk}");
    }
    // held or self-oscillating: it never rings out, never dormant (by design)
    let mut set = CASCADE.to_vec();
    set[8].1 = 1.0;
    set[3].1 = 110.0;
    let mut e = make(&set, 128);
    let x = dk::pink(48000, 0.2, 3);
    dk::render2(&mut e, &x, &x, 128, &[]);
    e.set_param("bypass", 1.0);
    let z = vec![0.0f32; 48000 * 5];
    dk::render2(&mut e, &z, &z, 128, &[]);
    assert!(!e.is_dormant());
}

#[test]
fn unbypass_and_bypass_on_a_held_note() {
    let _g = crate::dormant_kit::shared();
    let x = dk::held_note(96000);
    for set in [&CASCADE[..], &KILL[..], &[("trails", 0.0)][..], &[("trails", 1.0)][..]] {
        eprintln!("{set:?}");
        for w in dk::wake(make, set, &x) {
            // from rest: the input fades in (5 ms), the first repeat a head later
            assert!(w.step <= 1.2 * w.step_steady.max(0.02), "{w:?}");
            assert!(w.thump <= 1.05 * w.bypass_thump.max(2.0 * w.thump_steady) + 1e-4, "{w:?}");
            assert!(w.bypass_step <= 1.2 * w.step_steady.max(0.02), "{w:?}");
        }
    }
}

#[test]
fn arrival_in_a_chain() {
    let _t = dk::timing();
    let r = dk::arrival_check(make, &CASCADE, 20.0, 3.0, Delay::is_dormant);
    eprintln!("worst on-block / steady median: {r:.2}");
    // the preset set after prepare, before the guitar: at once, no structural dip, no glide of the head
    let mut e = make(&[], 64);
    let x = dk::pink(4800, 1e-4, 5);
    let ev: Vec<(usize, &str, f32)> = KILL.iter().map(|&(k, v)| (1440, k, v)).collect();
    dk::render2(&mut e, &x, &x, 64, &ev);
    assert!(!e.pending && e.gate.is_settled() && e.gate.value() == 1.0, "a structural dip on arrival");
    assert!((e.current_samples() - 0.33 * 48000.0).abs() < 1.0 && e.mix.value() == 100.0, "a glide on arrival: {}", e.current_samples());
}
