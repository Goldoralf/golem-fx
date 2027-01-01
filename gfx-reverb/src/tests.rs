// SPDX-License-Identifier: GPL-3.0-or-later
//! The reverb's own bench suite (README.md §6).

use super::*;

const SR: f32 = 48000.0;

fn rv(s: Settings) -> Reverb {
    let mut r = Reverb::new();
    r.prepare(SR, 4800, 2);
    r.set(s);
    r.reset();
    r
}

/// Wet only, flat: the tail alone.
fn wet() -> Settings {
    Settings::default().with(p::MIX, 100.0).with(p::KILL_DRY, 1.0).with(p::EARLY, 0.0).with(p::HICUT, 20000.0).with(p::LOWCUT, 20.0)
}

fn ir(r: &mut Reverb, secs: f32) -> Vec<f32> {
    let n = (SR * secs) as usize;
    let mut l = vec![0.0f32; n];
    l[0] = 1.0;
    let mut rr = l.clone();
    for (a, b) in l.chunks_mut(256).zip(rr.chunks_mut(256)) {
        r.process(&mut [a, b]);
    }
    l.iter().zip(&rr).map(|(a, b)| 0.5 * (a + b)).collect()
}

/// RT60 by Schroeder integration, fitted between −5 and −25 dB.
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

#[test]
fn decay_is_the_rt60() {
    let _g = crate::dormant_kit::shared();
    for algo in [Algo::Hall, Algo::Room, Algo::Chamber, Algo::Cathedral, Algo::Plate, Algo::Cloud] {
        // the plate at golem's pinned size (15 m: Dattorro's own tank), from 1 s (one half-loop is 0.37 s)
        let rts: &[f32] = if algo == Algo::Plate { &[1.0, 2.0, 8.0] } else { &[0.5, 2.0, 8.0] };
        for &rt in rts {
            let size = if algo == Algo::Plate { 15.0 } else { 24.0 };
            let mut r = rv(wet().with(p::ALGO, algo as u8 as f32).with(p::DECAY, rt).with(p::SIZE, size));
            let y = ir(&mut r, rt * 1.6 + 0.5);
            let got = rt60(&y);
            eprintln!("{algo:?} {rt} s: {got:.3}");
            assert!((got / rt as f64 - 1.0).abs() < 0.15, "{algo:?} {rt} s: {got:.3}");
        }
    }
}

#[test]
fn bass_decay_ratio() {
    let _g = crate::dormant_kit::shared();
    // bass_mult 2: lows ring twice as long (Hall)
    let low_rt = |bm: f32| {
        let mut r = rv(wet().with(p::DECAY, 1.0).with(p::BASS_MULT, bm).with(p::BASS_XOVER, 300.0));
        let y = ir(&mut r, 3.5);
        let mut lp = Svf::new();
        lp.set(SvfMode::LowPass, 100.0, 0.707, 0.0, SR);
        let yl: Vec<f32> = y.iter().map(|v| lp.process(*v)).collect();
        rt60(&yl)
    };
    let ratio = low_rt(2.0) / low_rt(1.0);
    assert!(ratio > 1.6 && ratio < 2.3, "{ratio:.2}");
}

#[test]
fn freeze_holds_and_shimmer_does_not_climb() {
    let _g = crate::dormant_kit::shared();
    for shimmer in [0.0f32, 60.0] {
        let mut r = rv(wet().with(p::DECAY, 3.0).with(p::SHIMMER, shimmer));
        let n = 48000;
        // noise: a frozen sine keeps a few modes that beat, so its level swings although nothing is lost
        let mut rng = Rng::new(11);
        let mut l: Vec<f32> = (0..n).map(|_| 0.2 * rng.bipolar()).collect();
        let mut rr = l.clone();
        for (a, b) in l.chunks_mut(256).zip(rr.chunks_mut(256)) {
            r.process(&mut [a, b]);
        }
        r.set(r.settings().with(p::FREEZE, 1.0));
        let mut l = vec![0.0f32; 48000 * 30];
        let mut rr = l.clone();
        for (a, b) in l.chunks_mut(256).zip(rr.chunks_mut(256)) {
            r.process(&mut [a, b]);
        }
        // energy of both sides, 4 s windows
        let en = |a: usize, b: usize| (a..b).map(|k| (l[k] as f64).powi(2) + (rr[k] as f64).powi(2)).sum::<f64>();
        let db = 10.0 * (en(48000 * 25, 48000 * 29) / en(48000 * 2, 48000 * 6)).log10();
        assert!(db.abs() < 0.5, "shimmer {shimmer}: freeze drifts {db:.2} dB");
    }
}

#[test]
fn shimmer_stays_bounded() {
    let _g = crate::dormant_kit::shared();
    let mut r = rv(wet().with(p::DECAY, 20.0).with(p::SHIMMER, 100.0).with(p::SHIMMER_PITCH, 12.0));
    let mut rng = Rng::new(4);
    let n = 48000 * 60;
    let mut l: Vec<f32> = (0..n).map(|_| 0.2 * rng.bipolar()).collect();
    let mut rr = l.clone();
    for (a, b) in l.chunks_mut(512).zip(rr.chunks_mut(512)) {
        r.process(&mut [a, b]);
    }
    let pk = l[n - 48000..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(pk.is_finite() && pk < 4.0, "{pk}");
}

#[test]
fn gated_burst_has_its_length() {
    let _g = crate::dormant_kit::shared();
    // size 24 m → 0.05 + 0.55 · 19/55 s
    let want = (0.05 + 0.55 * 19.0 / 55.0) * SR as f64;
    let mut r = rv(wet().with(p::ALGO, 9.0).with(p::DIFFUSION, 0.0));
    let y = ir(&mut r, 1.5);
    let pk = y.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    let last = y.iter().rposition(|v| v.abs() > 0.05 * pk).unwrap() as f64;
    // within the taps' spacing (240 ms / 128) plus the end fade's 5 % point
    assert!((last - want).abs() < 0.0025 * SR as f64, "ends at {:.1} ms, want {:.1}", last / 48.0, want / 48.0);
}

#[test]
fn every_algorithm_is_finite_and_stable() {
    let _g = crate::dormant_kit::shared();
    for a in 0..11 {
        let mut r = rv(Settings::default().with(p::ALGO, a as f32).with(p::DECAY, 60.0).with(p::DRIVE, 100.0).with(p::SHIMMER, 50.0).with(p::MOD, 100.0).with(p::SIZE, 60.0).with(p::ERA, 2.0));
        let mut rng = Rng::new(9);
        let mut l: Vec<f32> = (0..96000).map(|_| 0.3 * rng.bipolar()).collect();
        let mut rr = l.clone();
        for (x, y) in l.chunks_mut(256).zip(rr.chunks_mut(256)) {
            r.process(&mut [x, y]);
        }
        assert!(l.iter().chain(rr.iter()).all(|v| v.is_finite() && v.abs() < 10.0), "algo {a}");
    }
}

#[test]
#[ignore]
fn profile_blocks() {
    let _g = crate::dormant_kit::shared();
    use gfx_dsp::reverb::{Diffuser, Fdn, Taps};
    use std::time::Instant;
    let n = 48000 * 10;
    let mut rng = Rng::new(1);
    let x: Vec<f32> = (0..n).map(|_| 0.1 * rng.bipolar()).collect();
    let ns = |t: Instant| t.elapsed().as_secs_f64() * 1e9 / n as f64;
    let mut d = Diffuser::default();
    d.prepare(SR, 4, 40.0, 1);
    let t = Instant::now();
    let mut acc = 0.0f32;
    for v in &x {
        let mut a = [*v, *v, -*v, -*v, *v, -*v, *v, -*v];
        d.process(&mut a);
        acc += a[0];
    }
    eprintln!("diffuser   {:6.1} ns", ns(t));
    let mut f = Fdn::default();
    f.prepare(SR, 3.0);
    f.set_decay(2.0, 2.0, 1.0, 300.0, 7000.0);
    f.set_mod(0.5, 0.5);
    f.settle();
    let t = Instant::now();
    for v in &x {
        let (l, _) = f.process(&[*v; 16]);
        acc += l;
    }
    eprintln!("fdn        {:6.1} ns", ns(t));
    let mut tp = Taps::default();
    tp.prepare(48000, 24);
    for k in 0..24 {
        tp.set(k, 100.0 + 300.0 * k as f64, 0.1);
    }
    tp.settle();
    let t = Instant::now();
    for v in &x {
        tp.line.push(*v);
        acc += tp.read(0, 1);
    }
    eprintln!("taps x24   {:6.1} ns", ns(t));
    let mut r = rv(Settings::default());
    let t = Instant::now();
    for c in 0..(n / 128) {
        let _ = c;
        r.control();
    }
    eprintln!("control /128 samples, per sample {:6.1} ns", t.elapsed().as_secs_f64() * 1e9 / n as f64 * 8.0);
    let mut r = rv(Settings::default());
    let mut l = x.clone();
    let mut rr = x.clone();
    let t = Instant::now();
    for (a, b) in l.chunks_mut(128).zip(rr.chunks_mut(128)) {
        r.process(&mut [a, b]);
    }
    eprintln!("whole hall {:6.1} ns   ({acc})", ns(t));
}

fn energy(y: &[f32]) -> f64 {
    y.iter().map(|v| (*v as f64).powi(2)).sum()
}

#[test]
fn every_tail_is_heard_at_a_comparable_level() {
    let _g = crate::dormant_kit::shared();
    // the plate's input filter once let 1e-6 of the energy through: every algorithm within 10 dB of the hall
    let hall = energy(&ir(&mut rv(wet()), 2.0));
    for algo in Algo::ALL {
        let e = energy(&ir(&mut rv(wet().with(p::ALGO, algo as u8 as f32)), 2.0));
        let db = 10.0 * (e / hall).log10();
        eprintln!("{algo:?}: {db:+.1} dB");
        assert!(db.abs() < 10.0, "{algo:?}: {db:+.1} dB against the hall");
    }
}

#[test]
fn era_keeps_the_decay_and_the_level() {
    let _g = crate::dormant_kit::shared();
    for algo in [Algo::Hall, Algo::Plate, Algo::Spring, Algo::Bloom] {
        let modern = ir(&mut rv(wet().with(p::ALGO, algo as u8 as f32).with(p::DECAY, 2.0)), 3.5);
        for era in [1.0f32, 2.0] {
            let y = ir(&mut rv(wet().with(p::ALGO, algo as u8 as f32).with(p::DECAY, 2.0).with(p::ERA, era)), 3.5);
            let (rm, re) = (rt60(&modern), rt60(&y));
            // the level in the band every era keeps (the eras drop the air above it, by design)
            let low = |x: &[f32]| {
                let mut lp = [Svf::new(), Svf::new()];
                for f in lp.iter_mut() {
                    f.set(SvfMode::LowPass, 4000.0, 0.707, 0.0, SR);
                }
                let y: Vec<f32> = x.iter().map(|v| { let a = lp[0].process(*v); lp[1].process(a) }).collect();
                energy(&y)
            };
            let db = 10.0 * (low(&y) / low(&modern)).log10();
            eprintln!("{algo:?} era {era}: rt60 {rm:.2} → {re:.2} s, level {db:+.1} dB");
            assert!((re / rm - 1.0).abs() < 0.15, "{algo:?} era {era}: rt60 {rm:.2} → {re:.2}");
            assert!(db.abs() < 3.0, "{algo:?} era {era}: {db:+.1} dB");
        }
    }
}

#[test]
fn era_runs_the_tail_in_the_period_band() {
    let _g = crate::dormant_kit::shared();
    // white noise in, the wet's share above the era's band: Modern keeps its air, 80s and 70s lose it
    let band = |era: f32| {
        let mut r = rv(wet().with(p::ERA, era));
        let mut rng = Rng::new(7);
        let n = 48000;
        let mut l: Vec<f32> = (0..n).map(|_| 0.25 * rng.bipolar()).collect();
        let mut rr = l.clone();
        for (a, b) in l.chunks_mut(256).zip(rr.chunks_mut(256)) {
            r.process(&mut [a, b]);
        }
        // energy above 14 kHz over 1 – 4 kHz, by a 4-pole high-pass and band-pass (Svf)
        let mut hp = [Svf::new(), Svf::new()];
        let mut bp = Svf::new();
        for h in hp.iter_mut() {
            h.set(SvfMode::HighPass, 14000.0, 0.707, 0.0, SR);
        }
        bp.set(SvfMode::BandPass, 2000.0, 0.7, 0.0, SR);
        let (mut eh, mut eb) = (0.0f64, 0.0f64);
        for &v in &l[n / 4..] {
            let a = hp[0].process(v);
            eh += (hp[1].process(a) as f64).powi(2);
            eb += (bp.process(v) as f64).powi(2);
        }
        10.0 * (eh / eb).log10()
    };
    let (m, e80, e70) = (band(0.0), band(1.0), band(2.0));
    eprintln!("above 14 kHz vs 2 kHz: modern {m:.1} dB, 80s {e80:.1} dB, 70s {e70:.1} dB");
    assert!(e80 < m - 15.0 && e70 < e80, "{m:.1} / {e80:.1} / {e70:.1}");
}

#[test]
fn era_switch_is_clean() {
    let _g = crate::dormant_kit::shared();
    // switching era mid-tail dips through the gate: no step, no NaN
    let mut r = rv(Settings::default().with(p::MIX, 50.0));
    let mut rng = Rng::new(3);
    let mut prev = 0.0f32;
    let mut worst = 0.0f32;
    for k in 0..60 {
        if k % 20 == 10 {
            let e = ((k / 20) % 3) as f32 + 1.0;
            r.set(r.settings().with(p::ERA, e % 3.0));
        }
        let mut l: Vec<f32> = (0..256).map(|_| 0.0).collect();
        // a slow sine plus a little noise: any jump stands out against the smooth signal
        for (i, v) in l.iter_mut().enumerate() {
            let t = (k * 256 + i) as f32 / SR;
            *v = 0.3 * (TAU_F * 220.0 * t).sin() + 0.001 * rng.bipolar();
        }
        let mut rr = l.clone();
        r.process(&mut [&mut l, &mut rr]);
        for &v in &l {
            assert!(v.is_finite());
            worst = worst.max((v - prev).abs());
            prev = v;
        }
    }
    // the sine alone moves up to 0.3 · 2π · 220 / 48000 ≈ 0.009 per sample; the wet adds its own
    assert!(worst < 0.05, "largest step {worst}");
}

#[test]
#[ignore]
fn profile_era() {
    let _g = crate::dormant_kit::shared();
    use std::time::Instant;
    let n = 48000 * 10;
    let mut rng = Rng::new(1);
    let x: Vec<f32> = (0..n).map(|_| 0.1 * rng.bipolar()).collect();
    for algo in [Algo::Hall, Algo::Plate, Algo::Spring] {
        for era in [0.0f32, 1.0, 2.0] {
            let mut r = rv(Settings::default().with(p::ALGO, algo as u8 as f32).with(p::ERA, era));
            let (mut l, mut rr) = (x.clone(), x.clone());
            let t = Instant::now();
            for (a, b) in l.chunks_mut(128).zip(rr.chunks_mut(128)) {
                r.process(&mut [a, b]);
            }
            eprintln!("{algo:?} era {era}: {:6.1} ns / frame", t.elapsed().as_secs_f64() * 1e9 / n as f64);
        }
    }
}

fn run(e: &mut Reverb, l: &mut [f32], r: &mut [f32]) {
    for (a, b) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
        e.process(&mut [a, b]);
    }
}

#[test]
fn bypassed_it_is_its_input_whatever_the_dry() {
    let _g = crate::dormant_kit::shared();
    // a scene that turns the block off must hear the guitar, even with `kill_dry` on (golem, 2026-12-14: silent scenes)
    for trails in [0.0, 1.0] {
        for (kill, mix) in [(1.0, 100.0), (0.0, 100.0), (0.0, 30.0)] {
            let on = Settings::default().with(p::KILL_DRY, kill).with(p::MIX, mix).with(p::TRAILS, trails).with(p::DRY, -60.0);
            let x: Vec<f32> = (0..24000).map(|i| 0.3 * (i as f32 * 0.05).sin()).collect();
            // loaded bypassed: the input from the first sample
            let mut e = rv(on.with(p::BYPASS, 1.0));
            let (mut l, mut r) = (x.clone(), x.clone());
            run(&mut e, &mut l, &mut r);
            let d = l.iter().zip(&x).fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
            assert!(d < 1e-5, "trails {trails} kill {kill} mix {mix}: {d} off the input");
            // switched off while playing a silent line: back to the input, then `kill_dry` again once on
            let mut e = rv(on);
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
    // until 0.8.3 the lines were cleared on every sample of such a bypass: 29× real time. Once is enough.
    let base = Settings::default().with(p::KILL_DRY, 1.0).with(p::MIX, 100.0).with(p::TRAILS, 0.0);
    let x: Vec<f32> = (0..48000).map(|i| 0.3 * (i as f32 * 0.05).sin()).collect();
    let time = |s: Settings| {
        let mut e = rv(s);
        let (mut l, mut r) = (x.clone(), x.clone());
        let t = std::time::Instant::now();
        run(&mut e, &mut l, &mut r);
        t.elapsed()
    };
    let (playing, bypassed) = (time(base), time(base.with(p::BYPASS, 1.0)));
    assert!(bypassed < playing * 5 + std::time::Duration::from_millis(50), "bypassed {bypassed:?}, playing {playing:?}");
    // played, switched off for a second of playing, then on: nothing of before the bypass comes back
    let mut e = rv(base);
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

/// Lush clean hall (factory); trails off unless asked.
const HALL: [(&str, f32); 9] = [("algo", 0.0), ("decay", 3.0), ("size", 32.0), ("predelay", 15.0), ("mix", 30.0), ("mod", 70.0), ("hicut", 6000.0), ("lowcut", 100.0), ("trails", 0.0)];
/// Surf spring at 70s era, kill dry: a parallel lane.
const SPRING: [(&str, f32); 8] = [("algo", 6.0), ("springs", 2.0), ("decay", 2.5), ("drive", 65.0), ("era", 2.0), ("mix", 100.0), ("kill_dry", 1.0), ("trails", 0.0)];

fn make(set: &[(&str, f32)], block: usize) -> Reverb {
    let mut e = Reverb::new();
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
    let ev = [(4800, "algo", 8.0), (9600, "decay", 20.0), (12000, "era", 1.0), (12000, "dry", -20.0)];
    dk::bit_for_bit(make, &HALL, &ev, 960, 0);
    dk::bit_for_bit(make, &SPRING, &ev, 960, 0);
    // trails on: dormant once the tail has rung out (3 s decay)
    let mut t = HALL.to_vec();
    t[8].1 = 1.0;
    dk::bit_for_bit(make, &t, &[], 48000 * 8, 0);
}

#[test]
fn bypassed_costs_nothing() {
    let _t = dk::timing();
    dk::cost(make, &HALL);
    dk::cost(make, &SPRING);
}

#[test]
fn trails_then_dormant() {
    let _g = crate::dormant_kit::shared();
    // trails on: the tail rings out on its own, then dormant; woken, nothing of before
    for set in [&HALL[..], &SPRING[..], &[("algo", 8.0), ("decay", 30.0), ("size", 55.0), ("mix", 50.0)][..], &[("algo", 10.0), ("predelay", 250.0)][..]] {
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
    // frozen: it never rings out, never dormant (by design)
    let mut e = make(&[("freeze", 1.0), ("trails", 1.0)], 128);
    let x = dk::pink(48000, 0.2, 3);
    e.set_param("freeze", 0.0);
    dk::render2(&mut e, &x, &x, 128, &[]);
    e.set_param("freeze", 1.0);
    dk::render2(&mut e, &x[..4800], &x[..4800], 128, &[]);
    e.set_param("bypass", 1.0);
    let z = vec![0.0f32; 48000 * 5];
    dk::render2(&mut e, &z, &z, 128, &[]);
    assert!(!e.is_dormant());
}

#[test]
fn unbypass_and_bypass_on_a_held_note() {
    let _g = crate::dormant_kit::shared();
    let x = dk::held_note(96000);
    for set in [&HALL[..], &SPRING[..], &[("trails", 0.0)][..], &[("trails", 1.0)][..], &[("algo", 7.0), ("swell", 400.0), ("trails", 0.0)][..]] {
        eprintln!("{set:?}");
        for w in dk::wake(make, set, &x) {
            // from rest: the input fades in (5 ms), the tail's input 20 ms
            assert!(w.step <= 1.2 * w.step_steady.max(0.02), "{w:?}");
            assert!(w.thump <= 1.05 * w.bypass_thump.max(2.0 * w.thump_steady) + 1e-4, "{w:?}");
            assert!(w.bypass_step <= 1.2 * w.step_steady.max(0.02), "{w:?}");
        }
    }
}

#[test]
fn arrival_in_a_chain() {
    let _t = dk::timing();
    // a new algorithm and era: under a floor heard (−60 dBFS pink peaks over −50) it takes the
    // structural dip and its clear (≈ 0.3 ms in the dip's block, as when playing): the floors that
    // count as silence only
    for (block, floor) in [(32, 3e-5), (128, 3e-4)] {
        // best of five: a loaded machine's clock, the first touch of the lines' pages
        let (w, s) = (0..5).map(|_| dk::arrival(make, &SPRING, floor, 0.0, false, block, Reverb::is_dormant)).map(|(w, s, _, _)| (w, s)).fold((f64::INFINITY, 0.0), |a, b| if b.0 < a.0 { b } else { a });
        eprintln!("spring, block {block}, floor {floor}: worst {w:.1} µs vs steady median {s:.1}");
        assert!(w < 3.0 * s + 100.0);
    }
    let r = dk::arrival_check(make, &HALL, 20.0, 3.0, Reverb::is_dormant);
    eprintln!("worst on-block / steady median: {r:.2}");
    // the preset set after prepare, before the guitar: at once, no structural dip, no glide
    let mut e = make(&[], 64);
    let x = dk::pink(4800, 1e-4, 5);
    let ev: Vec<(usize, &str, f32)> = SPRING.iter().map(|&(k, v)| (1440, k, v)).collect();
    dk::render2(&mut e, &x, &x, 64, &ev);
    assert!(!e.pending && !e.pending_era && e.gate.value() == 1.0 && e.algo == Algo::Spring && e.era == 2, "a structural dip on arrival");
    assert!(e.mix.value() == 100.0 && e.dry_g.value() == 0.0, "a glide on arrival");
}
