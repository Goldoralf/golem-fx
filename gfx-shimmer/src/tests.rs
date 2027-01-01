// SPDX-License-Identifier: GPL-3.0-or-later
//! The shimmer's own bench suite (README.md §7).

use super::*;
use gfx_dsp::lfo::Rng;

const SR: f32 = 48000.0;

fn sh(s: Settings) -> Shimmer {
    let mut r = Shimmer::new();
    r.prepare(SR, 4800, 2);
    r.set(s);
    r.reset();
    r
}

fn wet() -> Settings {
    Settings::default().with(p::MIX, 100.0).with(p::KILL_DRY, 1.0).with(p::PREDELAY, 0.0)
}

fn run(r: &mut Shimmer, l: &mut [f32], rr: &mut [f32]) {
    for (a, b) in l.chunks_mut(256).zip(rr.chunks_mut(256)) {
        r.process(&mut [a, b]);
    }
}

fn rt60(ir: &[f32]) -> f64 {
    let mut e: Vec<f64> = ir.iter().map(|v| (*v as f64).powi(2)).collect();
    for i in (0..e.len() - 1).rev() {
        e[i] += e[i + 1];
    }
    let e0 = e[0];
    let db: Vec<f64> = e.iter().map(|v| 10.0 * (v / e0).max(1e-30).log10()).collect();
    let t5 = db.iter().position(|v| *v < -5.0).unwrap_or(0) as f64;
    let t25 = db.iter().position(|v| *v < -25.0).unwrap_or(db.len() - 1) as f64;
    (t25 - t5) / SR as f64 * 3.0
}

/// Magnitude at f (Hann-windowed probe).
fn probe(v: &[f32], f: f64) -> f64 {
    let n = v.len();
    let w = std::f64::consts::TAU * f / SR as f64;
    let (mut re, mut im) = (0.0, 0.0);
    for (k, s) in v.iter().enumerate() {
        let h = 0.5 - 0.5 * (std::f64::consts::TAU * k as f64 / n as f64).cos();
        re += *s as f64 * h * (w * k as f64).cos();
        im += *s as f64 * h * (w * k as f64).sin();
    }
    (re * re + im * im).sqrt()
}

#[test]
fn decay_without_shimmer_is_the_rt60() {
    let _g = crate::dormant_kit::shared();
    for space in 0..4 {
        for rt in [2.0f32, 8.0] {
            // `decay` is the mid-band T60: the high band is damped above `hicut`, so measure with it open
            let mut r = sh(wet().with(p::SHIMMER, 0.0).with(p::DECAY, rt).with(p::SPACE, space as f32).with(p::BLOOM, 50.0).with(p::HICUT, 16000.0));
            let n = (SR * (rt * 1.6 + 0.5)) as usize;
            let mut l = vec![0.0f32; n];
            l[0] = 1.0;
            let mut rr = l.clone();
            run(&mut r, &mut l, &mut rr);
            let m: Vec<f32> = l.iter().zip(&rr).map(|(a, b)| 0.5 * (a + b)).collect();
            let got = rt60(&m);
            assert!((got / rt as f64 - 1.0).abs() < 0.15, "space {space}, {rt} s: {got:.2}");
        }
    }
}

#[test]
fn the_first_pass_is_an_octave_up() {
    let _g = crate::dormant_kit::shared();
    let mut r = sh(wet().with(p::SHIMMER, 100.0).with(p::DECAY, 4.0).with(p::HICUT, 16000.0).with(p::LOWCUT, 20.0).with(p::DETUNE, 0.0));
    let n = 48000 * 3;
    let mut l: Vec<f32> = (0..n).map(|i| if i < 48000 { 0.2 * (std::f32::consts::TAU * 440.0 * i as f32 / SR).sin() } else { 0.0 }).collect();
    let mut rr = l.clone();
    run(&mut r, &mut l, &mut rr);
    let seg = &l[48000..96000];
    // after the note: 880 Hz is there, well above its neighbours (the climb has begun)
    let (o, side) = (probe(seg, 880.0), probe(seg, 700.0).max(probe(seg, 1050.0)));
    assert!(o > 4.0 * side, "880 Hz {o:.3}, neighbours {side:.3}");
}

#[test]
fn stays_bounded_at_full_shimmer_in_every_space() {
    let _g = crate::dormant_kit::shared();
    for space in 0..4 {
        for character in 0..2 {
            let mut r = sh(wet().with(p::SHIMMER, 100.0).with(p::DECAY, 20.0).with(p::SPACE, space as f32).with(p::CHARACTER, character as f32).with(p::VOICE2, 100.0).with(p::PITCH2, -12.0));
            let n = 48000 * 30;
            let mut l: Vec<f32> = (0..n).map(|i| {
                let t = i as f32 / SR;
                0.2 * (std::f32::consts::TAU * (100.0 + 50.0 * t) * t).sin()
            }).collect();
            let mut rr = l.clone();
            run(&mut r, &mut l, &mut rr);
            let pk = l[n - 48000..].iter().chain(rr[n - 48000..].iter()).fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(pk.is_finite() && pk < 4.0, "space {space} character {character}: {pk}");
        }
    }
}

#[test]
fn freeze_stops_the_climb() {
    let _g = crate::dormant_kit::shared();
    let mut r = sh(wet().with(p::SHIMMER, 80.0).with(p::DECAY, 6.0));
    let mut rng = Rng::new(3);
    let mut l: Vec<f32> = (0..48000).map(|_| 0.2 * rng.bipolar()).collect();
    let mut rr = l.clone();
    run(&mut r, &mut l, &mut rr);
    r.set(r.settings().with(p::FREEZE, 1.0));
    let n = 48000 * 30;
    let mut l = vec![0.0f32; n];
    let mut rr = l.clone();
    run(&mut r, &mut l, &mut rr);
    // spectral centroid (8 probes) early vs late: the held pad does not move up
    let centroid = |v: &[f32]| {
        let fs = [250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0];
        let m: Vec<f64> = fs.iter().map(|f| probe(v, *f)).collect();
        fs.iter().zip(&m).map(|(f, a)| f * a).sum::<f64>() / m.iter().sum::<f64>()
    };
    let (a, b) = (centroid(&l[48000 * 2..48000 * 4]), centroid(&l[48000 * 26..48000 * 28]));
    assert!((b / a - 1.0).abs() < 0.15, "centroid {a:.0} → {b:.0} Hz");
    let en = |x: usize, y: usize| (x..y).map(|k| (l[k] as f64).powi(2) + (rr[k] as f64).powi(2)).sum::<f64>();
    let db = 10.0 * (en(48000 * 24, 48000 * 28) / en(48000 * 2, 48000 * 6)).log10();
    assert!(db.abs() < 1.0, "level drifts {db:.2} dB");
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
            let mut e = sh(on.with(p::BYPASS, 1.0));
            let (mut l, mut r) = (x.clone(), x.clone());
            run(&mut e, &mut l, &mut r);
            let d = l.iter().zip(&x).fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
            assert!(d < 1e-5, "trails {trails} kill {kill} mix {mix}: {d} off the input");
            // switched off while playing a silent line: back to the input, then `kill_dry` again once on
            let mut e = sh(on);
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
    // until 0.8.3 the lines were cleared on every sample of such a bypass: 17× real time. Once is enough.
    let base = Settings::default().with(p::KILL_DRY, 1.0).with(p::MIX, 100.0).with(p::TRAILS, 0.0);
    let x: Vec<f32> = (0..48000).map(|i| 0.3 * (i as f32 * 0.05).sin()).collect();
    let time = |s: Settings| {
        let mut e = sh(s);
        let (mut l, mut r) = (x.clone(), x.clone());
        let t = std::time::Instant::now();
        run(&mut e, &mut l, &mut r);
        t.elapsed()
    };
    let (playing, bypassed) = (time(base), time(base.with(p::BYPASS, 1.0)));
    assert!(bypassed < playing * 5 + std::time::Duration::from_millis(50), "bypassed {bypassed:?}, playing {playing:?}");
    // played, switched off for a second of playing, then on: nothing of before the bypass comes back
    let mut e = sh(base);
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

/// Cinematic fifths (factory): Cathedral, two voices; trails off unless asked.
const FIFTHS: [(&str, f32); 11] = [("space", 1.0), ("pitch", 7.0), ("pitch2", 12.0), ("voice2", 60.0), ("shimmer", 55.0), ("decay", 8.0), ("mix", 45.0), ("hicut", 6000.0), ("lowcut", 150.0), ("size", 80.0), ("trails", 0.0)];
/// Plate, Input placement, kill dry: a parallel lane.
const KILL: [(&str, f32); 6] = [("space", 3.0), ("placement", 1.0), ("decay", 3.0), ("mix", 100.0), ("kill_dry", 1.0), ("trails", 0.0)];

fn make(set: &[(&str, f32)], block: usize) -> Shimmer {
    let mut e = Shimmer::new();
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
    let ev = [(4800, "space", 2.0), (9600, "decay", 15.0), (12000, "character", 1.0), (12000, "mix", 90.0)];
    dk::bit_for_bit(make, &FIFTHS, &ev, 960, 0);
    dk::bit_for_bit(make, &KILL, &ev, 960, 0);
    // trails on: dormant once the tail has rung out
    let mut t = KILL.to_vec();
    t[5].1 = 1.0;
    dk::bit_for_bit(make, &t, &[], 48000 * 10, 0);
}

#[test]
fn bypassed_costs_nothing() {
    let _t = dk::timing();
    dk::cost(make, &FIFTHS);
    dk::cost(make, &KILL);
}

#[test]
fn trails_then_dormant() {
    let _g = crate::dormant_kit::shared();
    // trails on: the tail rings out on its own, then dormant; woken, nothing of before
    for set in [&FIFTHS[..], &KILL[..], &[("space", 2.0), ("decay", 20.0), ("shimmer", 100.0)][..]] {
        let mut set = set.to_vec();
        set.push(("trails", 1.0));
        let mut e = make(&set, 128);
        let x = dk::pink(48000, 0.2, 3);
        dk::render2(&mut e, &x, &x, 128, &[]);
        e.set_param("bypass", 1.0);
        let z = vec![0.0f32; 48000 * 120];
        let mut at = None;
        for (k, c) in z.chunks(128).enumerate() {
            let (mut a, mut b) = (c.to_vec(), c.to_vec());
            e.process(&mut [&mut a, &mut b]);
            if e.is_dormant() {
                at = Some(k * 128);
                break;
            }
        }
        let ms = at.map(|k| k as f64 / 48.0);
        eprintln!("{:?}: dormant {ms:?} ms after the bypass", &set[..2]);
        assert!(ms.is_some(), "never dormant");
        e.set_param("bypass", 0.0);
        let (a, b, _) = dk::render2(&mut e, &z[..96000], &z[..96000], 128, &[]);
        let pk = a.iter().chain(&b).fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(pk < 1e-6, "an old tail came back: {pk}");
    }
}

#[test]
fn unbypass_and_bypass_on_a_held_note() {
    let _g = crate::dormant_kit::shared();
    let x = dk::held_note(96000);
    for set in [&FIFTHS[..], &KILL[..], &[("trails", 0.0)][..], &[("trails", 1.0)][..]] {
        eprintln!("{set:?}");
        for w in dk::wake(make, set, &x) {
            // from rest: the input fades in (5 ms), the tank's input 20 ms
            assert!(w.step <= 1.2 * w.step_steady.max(0.02), "{w:?}");
            assert!(w.thump <= 1.05 * w.bypass_thump.max(2.0 * w.thump_steady) + 1e-4, "{w:?}");
            assert!(w.bypass_step <= 1.2 * w.step_steady.max(0.02), "{w:?}");
        }
    }
}

#[test]
fn arrival_in_a_chain() {
    let _t = dk::timing();
    // a new space: under a floor heard (−60 dBFS pink peaks over −50) it takes the structural dip
    // and its clear as when playing: the floors that count as silence only
    for (block, floor) in [(32, 3e-5), (128, 3e-4)] {
        // best of five: a loaded machine's clock, the first touch of the lines' pages
        let (w, s) = (0..5).map(|_| dk::arrival(make, &FIFTHS, floor, 0.0, false, block, Shimmer::is_dormant)).map(|(w, s, _, _)| (w, s)).fold((f64::INFINITY, 0.0), |a, b| if b.0 < a.0 { b } else { a });
        eprintln!("fifths, block {block}, floor {floor}: worst {w:.1} µs vs steady median {s:.1}");
        assert!(w < 3.0 * s + 100.0);
    }
    // subtle sparkle (factory): the default space
    let sparkle = [("pitch", 12.0), ("shimmer", 25.0), ("decay", 3.0), ("mix", 25.0), ("hicut", 7000.0), ("lowcut", 200.0), ("predelay", 30.0), ("trails", 0.0)];
    let r = dk::arrival_check(make, &sparkle, 20.0, 3.0, Shimmer::is_dormant);
    eprintln!("worst on-block / steady median: {r:.2}");
    // the preset set after prepare, before the guitar: at once, no structural dip, no glide
    let mut e = make(&[], 64);
    let x = dk::pink(4800, 1e-4, 5);
    let ev: Vec<(usize, &str, f32)> = KILL.iter().map(|&(k, v)| (1440, k, v)).collect();
    dk::render2(&mut e, &x, &x, 64, &ev);
    assert!(!e.pending && e.gate.value() == 1.0 && e.space == 3, "a structural dip on arrival");
    assert!(e.mix.value() == 100.0 && e.dry_g.value() == 0.0, "a glide on arrival");
}
