// SPDX-License-Identifier: GPL-3.0-or-later
//! gfx-suppressor's own checks (README §8.2). The closed-loop rows (§3.8) run in gfx-bench (`loop`,
//! `suppressor gate`).

use super::*;
use gfx_dsp::lfo::Rng;

fn sup(sr: f32, ch: usize, sets: &[(&str, f32)]) -> Suppressor {
    let mut s = Suppressor::new();
    s.prepare(sr, 512, ch);
    // the tests exercise Live: six slots unless a test sets fewer (the plugin's default is 0)
    s.set_param("live_count", 6.0);
    for (k, v) in sets {
        s.set_param(k, *v);
    }
    s.reset();
    s
}

fn run(s: &mut Suppressor, x: &[f32], block: usize) -> Vec<f32> {
    let mut y = x.to_vec();
    for c in y.chunks_mut(block) {
        s.process(&mut [c]);
    }
    y
}

fn pink(n: usize, seed: u64) -> Vec<f32> {
    let mut r = Rng::new(seed);
    let (mut b0, mut b1, mut b2) = (0f32, 0f32, 0f32);
    (0..n)
        .map(|_| {
            let w = r.bipolar();
            b0 = 0.99765 * b0 + w * 0.0990460;
            b1 = 0.96300 * b1 + w * 0.2965164;
            b2 = 0.57000 * b2 + w * 1.0526913;
            0.05 * (b0 + b1 + b2 + w * 0.1848)
        })
        .collect()
}

fn sine(n: usize, f: f64, a: f64, sr: f64) -> Vec<f32> {
    (0..n).map(|i| (a * (2.0 * std::f64::consts::PI * f * i as f64 / sr).sin()) as f32).collect()
}

fn rms(x: &[f32]) -> f64 {
    (x.iter().map(|&v| (v as f64).powi(2)).sum::<f64>() / x.len() as f64).sqrt()
}

#[test]
fn transparent_without_tones() {
    // pink noise: no peak passes PNPR, nothing is notched, output = input bit for bit
    for sr in [44100.0, 48000.0, 96000.0, 192000.0] {
        let x = pink((sr * 3.0) as usize, 3);
        let mut s = sup(sr, 1, &[]);
        let y = run(&mut s, &x, 97);
        assert!(x.iter().zip(&y).all(|(a, b)| a.to_bits() == b.to_bits()), "{sr}: not bit-transparent");
        assert_eq!(s.stats().trials, 0);
    }
}

#[test]
fn notch_accuracy() {
    // the response formula against a sine through the sections: centre, depth, half-depth width
    for sr in [44100.0f32, 48000.0, 96000.0, 192000.0] {
        for &(hz, w, cut) in &[(40.0f32, 60.0f32, 30.0f32), (1000.0, 10.0, 3.0), (1000.0, 60.0, 18.0), (1000.0, 240.0, 30.0), (12000.0, 60.0, 6.0), (12000.0, 240.0, 3.0)] {
            let mut s = sup(sr, 1, &[("fix1_hz", hz), ("fix1_cut", cut), ("fix1_w", w), ("live_count", 0.0)]);
            // depth at the centre, measured
            let n = (sr as usize).max(8192) * 2;
            let x = sine(n, hz as f64, 0.25, sr as f64);
            let y = run(&mut s, &x, 256);
            let g = 20.0 * (rms(&y[n / 2..]) / rms(&x[n / 2..])).log10();
            assert!((g + cut as f64).abs() < 0.2, "{sr} {hz} {w} {cut}: depth {g:.3}");
            // the formula: half-depth width (deeper is narrower)
            let we = if cut > 6.0 { (w as f64 * (6.0 / cut as f64).sqrt()).max(w as f64 / 2.0) } else { w as f64 };
            let half = -(cut as f64) / 2.0;
            let find = |dir: f64| {
                let mut c = 0.0f64;
                let step = 0.01;
                loop {
                    c += step;
                    let f = hz as f64 * 2f64.powf(dir * c / 1200.0);
                    if bell_db(f, hz as f64, cut as f64, w as f64, sr as f64) > half {
                        return c;
                    }
                }
            };
            let bw = find(1.0) + find(-1.0);
            assert!((bw / we - 1.0).abs() < 0.03, "{sr} {hz} {w} {cut}: width {bw:.2} ¢ vs {we:.2}");
            // the formula against the measured response half a width off-centre
            let f_off = hz as f64 * 2f64.powf(0.25 * we / 1200.0);
            if f_off < 0.45 * sr as f64 {
                let mut s2 = sup(sr, 1, &[("fix1_hz", hz), ("fix1_cut", cut), ("fix1_w", w), ("live_count", 0.0)]);
                let x2 = sine(n, f_off, 0.25, sr as f64);
                let y2 = run(&mut s2, &x2, 256);
                let g2 = 20.0 * (rms(&y2[n / 2..]) / rms(&x2[n / 2..])).log10();
                let f2 = bell_db(f_off, hz as f64, cut as f64, w as f64, sr as f64);
                assert!((g2 - f2).abs() < 0.2, "{sr} {hz}: off-centre {g2:.3} vs formula {f2:.3}");
            }
        }
    }
}

#[test]
fn zero_latency_impulse() {
    // every Fixed notch set: the impulse response peaks at sample 0
    let sets: Vec<(&str, f32)> = vec![
        ("fix1_hz", 200.0),
        ("fix1_cut", 12.0),
        ("fix2_hz", 500.0),
        ("fix2_cut", 18.0),
        ("fix3_hz", 1000.0),
        ("fix3_cut", 30.0),
        ("fix4_hz", 2500.0),
        ("fix4_cut", 6.0),
        ("fix5_hz", 6000.0),
        ("fix5_cut", 9.0),
        ("fix6_hz", 9000.0),
        ("fix6_cut", 24.0),
    ];
    let mut s = sup(48000.0, 1, &sets);
    let mut x = vec![0.0f32; 4800];
    x[0] = 1.0;
    let y = run(&mut s, &x, 64);
    let (im, _) = y.iter().enumerate().fold((0, 0.0f32), |a, (i, &v)| if v.abs() > a.1 { (i, v.abs()) } else { a });
    assert_eq!(im, 0);
    assert_eq!(s.latency(), 0);
}

#[test]
fn fixed_notch_glides_without_click() {
    // a 1 kHz sine, Fixed notch 0 → 18 dB then recentred by 1/12 octave: no step (sidebands)
    let sr = 48000.0;
    let mut s = sup(sr, 1, &[("fix1_hz", 1000.0), ("fix1_cut", 0.0), ("live_count", 0.0)]);
    let n = 48000;
    let x = sine(n, 1000.0, 0.25, sr as f64);
    let mut y = x.clone();
    for (k, c) in y.chunks_mut(480).enumerate() {
        if k == 20 {
            s.set_param("fix1_cut", 18.0);
        }
        if k == 60 {
            s.set_param("fix1_hz", 1059.46);
        }
        s.process(&mut [c]);
    }
    // a click is broadband: the output above 6 kHz (4th-order high-pass), re the sine
    let mut hp = [gfx_dsp::svf::Svf::new(), gfx_dsp::svf::Svf::new()];
    for f in hp.iter_mut() {
        f.set(gfx_dsp::svf::SvfMode::HighPass, 6000.0, 0.707, 0.0, sr);
    }
    let mut worst = 0.0f32;
    for (i, &v) in y.iter().enumerate() {
        let h0 = hp[0].process(v);
        let h = hp[1].process(h0);
        if i > 4800 {
            worst = worst.max(h.abs());
        }
    }
    let dbc = 20.0 * (worst / 0.25).log10();
    assert!(dbc < -60.0, "HF {dbc:.1} dBc");
}

fn howl_like(n: usize, sr: f64, f: f64, grow_db_s: f64, start_db: f64, cap_db: f64, seed: u64) -> Vec<f32> {
    // an exponentially growing sine over a −60 dBFS floor (a howl as the mic hears it, open loop)
    let mut r = Rng::new(seed);
    (0..n)
        .map(|i| {
            let t = i as f64 / sr;
            let db = (start_db + grow_db_s * t).min(cap_db);
            let a = 10f64.powf(db / 20.0) * std::f64::consts::SQRT_2;
            (a * (2.0 * std::f64::consts::PI * f * t).sin()) as f32 + 1e-3 * r.bipolar()
        })
        .collect()
}

#[test]
fn speech_sets_a_notch_on_a_growing_line() {
    let sr = 48000.0;
    let mut s = sup(sr, 1, &[("content", 1.0)]);
    let x = howl_like((sr * 1.5) as usize, sr as f64, 1234.0, 60.0, -60.0, -10.0, 4);
    run(&mut s, &x, 128);
    assert!(s.stats().speech_sets >= 1, "{:?}", s.stats());
    let live = s.policy().slots.iter().find(|q| q.busy()).expect("a slot");
    assert!((live.hz - 1234.0).abs() < 1.0 + 0.001 * 1234.0, "centre {}", live.hz);
}

#[test]
fn music_trial_on_a_growing_line() {
    // open loop: the notch cannot move the input, so the trial must not confirm on a fall
    let sr = 48000.0;
    let mut s = sup(sr, 1, &[("content", 0.0)]);
    let x = howl_like((sr * 1.0) as usize, sr as f64, 1500.0, 60.0, -60.0, -40.0, 5);
    run(&mut s, &x, 128);
    let st = s.stats();
    assert!(st.trials >= 1, "{st:?}");
    assert_eq!(st.confirms_fast, 0, "{st:?}");
}

#[test]
fn learn_then_hand_over_to_the_fixed_bank() {
    let sr = 48000.0;
    let mut s = sup(sr, 1, &[("learn", 1.0), ("live_count", 0.0)]);
    let x = howl_like((sr * 1.5) as usize, sr as f64, 2000.0, 60.0, -60.0, -20.0, 6);
    run(&mut s, &x, 128);
    assert!(s.stats().learn_sets >= 1, "{:?}", s.stats());
    assert_eq!(s.meter("state"), Some(4.0));
    s.set_param("learn", 0.0);
    let quiet = vec![0.0f32; 4800];
    run(&mut s, &quiet, 128);
    let k = s.policy().slots[..policy::SLOTS].iter().position(|q| q.kind == Kind::Sticky).expect("sticky");
    let st = s.policy().slots[k];
    assert_eq!(s.meter(&format!("live{}_kind", k + 1)), Some(4.0));
    // golem writes w, hz, cut in three blocks: the slot is handed over, the response unchanged
    let probe = sine(48000, st.hz as f64 * 1.003, 0.1, sr as f64);
    let mut a = s.policy().slots[k];
    a.uid = 0;
    let before = s.response_db(st.hz as f64);
    let mut y_ref = probe.clone();
    let mut s_ref = sup(sr, 1, &[("live_count", 0.0)]);
    s_ref.restore_sticky(&s.sticky());
    run(&mut s_ref, &quiet, 128);
    // the copy
    let mut y = probe.clone();
    let (c1, rest) = y.split_at_mut(128);
    let (c2, rest) = rest.split_at_mut(128);
    let (c3, rest) = rest.split_at_mut(128);
    s.set_param("fix1_w", st.w);
    s.process(&mut [c1]);
    s.set_param("fix1_hz", st.hz);
    s.process(&mut [c2]);
    s.set_param("fix1_cut", st.cut);
    s.process(&mut [c3]);
    for c in rest.chunks_mut(128) {
        s.process(&mut [c]);
    }
    assert!(s.policy().slots.iter().all(|q| q.kind != Kind::Sticky), "slot not freed");
    assert!((s.response_db(st.hz as f64) - before).abs() < 1e-6);
    for c in y_ref.chunks_mut(128) {
        s_ref.process(&mut [c]);
    }
    let null: f64 = y.iter().zip(&y_ref).map(|(a, b)| ((a - b) as f64).powi(2)).sum::<f64>().sqrt() / rms(&probe) / (y.len() as f64).sqrt();
    assert!(20.0 * null.max(1e-12).log10() < -80.0, "null {:.1} dB", 20.0 * null.log10());
    let _ = a;
}

#[test]
fn clear_frees_every_slot() {
    let sr = 48000.0;
    let mut s = sup(sr, 1, &[("content", 1.0)]);
    let x = howl_like((sr * 1.2) as usize, sr as f64, 900.0, 60.0, -60.0, -15.0, 7);
    run(&mut s, &x, 128);
    assert!(s.policy().slots.iter().any(|q| q.busy()));
    s.set_param("clear", 1.0);
    run(&mut s, &vec![0.0f32; 128], 128);
    assert!(s.policy().slots.iter().all(|q| !q.busy()));
    // within 20 ms every section is idle again
    run(&mut s, &vec![0.0f32; 1024], 128);
    assert!(s.notches().is_empty());
}

#[test]
fn bypass_is_the_input() {
    let sr = 48000.0;
    let mut s = sup(sr, 1, &[("fix1_hz", 1000.0), ("fix1_cut", 18.0), ("polarity", 1.0), ("bypass", 1.0)]);
    let x = pink(48000, 8);
    let y = run(&mut s, &x, 128);
    assert!(x.iter().zip(&y).all(|(a, b)| a.to_bits() == b.to_bits()));
}

#[test]
fn bypass_freezes_the_policy() {
    let sr = 48000.0;
    let mut s = sup(sr, 1, &[("content", 1.0), ("bypass", 1.0)]);
    let x = howl_like((sr * 1.5) as usize, sr as f64, 1234.0, 60.0, -60.0, -10.0, 4);
    run(&mut s, &x, 128);
    assert_eq!(s.stats().speech_sets, 0);
    assert!(s.policy().slots.iter().all(|q| !q.busy()));
}

#[test]
fn shift_moves_a_tone() {
    let sr = 48000.0;
    let mut s = sup(sr, 1, &[("shift", 5.0), ("live_count", 0.0)]);
    let n = 96000;
    let x = sine(n, 1000.0, 0.25, sr as f64);
    let y = run(&mut s, &x, 128);
    // the phase advance of the output against 1,005 Hz
    let seg = &y[48000..];
    let (mut re, mut im) = (0.0f64, 0.0f64);
    for (i, &v) in seg.iter().enumerate() {
        let ph = 2.0 * std::f64::consts::PI * 1005.0 * i as f64 / sr as f64;
        re += v as f64 * ph.cos();
        im += v as f64 * ph.sin();
    }
    let a = 2.0 * (re * re + im * im).sqrt() / seg.len() as f64;
    assert!((a / 0.25 - 1.0).abs() < 0.02, "amplitude at 1,005 Hz {a}");
    // no amplitude modulation: the envelope is flat
    let blocks: Vec<f64> = seg.chunks(4800).map(rms).collect();
    let (mn, mx) = blocks.iter().fold((f64::MAX, 0.0f64), |a, &b| (a.0.min(b), a.1.max(b)));
    assert!(20.0 * (mx / mn).log10() < 0.1, "AM {:.3} dB", 20.0 * (mx / mn).log10());
}

#[test]
fn stereo_same_notches_on_both() {
    let sr = 48000.0;
    let mut s = sup(sr, 2, &[("content", 1.0)]);
    let x = howl_like((sr * 1.5) as usize, sr as f64, 1234.0, 60.0, -60.0, -10.0, 4);
    let mut l = x.clone();
    let mut r = x.clone();
    for (a, b) in l.chunks_mut(128).zip(r.chunks_mut(128)) {
        s.process(&mut [a, b]);
    }
    assert!(s.stats().speech_sets >= 1);
    assert!(l.iter().zip(&r).all(|(a, b)| a.to_bits() == b.to_bits()));
}

#[test]
fn deterministic_and_block_independent() {
    let sr = 48000.0;
    let x = howl_like((sr * 2.0) as usize, sr as f64, 777.0, 40.0, -60.0, -12.0, 9);
    let mut a = sup(sr, 1, &[]);
    let mut b = sup(sr, 1, &[]);
    let ya = run(&mut a, &x, 64);
    let yb = run(&mut b, &x, 333);
    assert!(ya.iter().zip(&yb).all(|(p, q)| p.to_bits() == q.to_bits()));
}

#[test]
fn sticky_slots_persist() {
    let mut s = sup(48000.0, 1, &[]);
    let v = [[1000.0, 9.0, 60.0], [0.0; 3], [2500.0, 6.0, 90.0], [0.0; 3], [0.0; 3], [0.0; 3]];
    s.restore_sticky(&v);
    assert_eq!(s.sticky(), v);
    run(&mut s, &vec![0.0f32; 4800], 128);
    assert_eq!(s.notches().len(), 2);
    assert_eq!(s.meter("live1_kind"), Some(4.0));
    assert_eq!(s.meter("count"), Some(2.0));
}


// ---- dormant bypass and arrival (golem-rack, 2027-01-01; gfx-dsp `bypass_kit`)

/// The timing tests (cost, arrival) run one at a time: in parallel they measure each other.
static TIMING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// A timing test under [`TIMING`], retried (up to 6 runs, 500 ms apart) when it fails: beside the
/// crate's other tests, on a loaded machine, a block can be preempted for milliseconds; what the
/// timing tests catch (a second engine, gliding knobs, a bypass that runs) fails every run.
fn timed(f: impl Fn()) {
    let _t = TIMING.lock().unwrap_or_else(|e| e.into_inner());
    for k in 0..6 {
        if k == 5 {
            f();
            return;
        }
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(&f)).is_ok() {
            return;
        }
        eprintln!("timing test failed (run {}): again", k + 1);
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
}

mod dormant {
    use super::*;
    use gfx_dsp::bypass_kit as kit;

    /// A rehearsal patch: two Fixed notches (one on the note's second harmonic), six Live slots.
    const SCENE: [(&str, f32); 7] = [
        ("live_count", 6.0),
        ("fix1_hz", 220.0),
        ("fix1_cut", 9.0),
        ("fix1_w", 80.0),
        ("fix2_hz", 2500.0),
        ("fix2_cut", 12.0),
        ("depth", 9.0),
    ];

    fn mk(block: usize, extra: &[(&str, f32)]) -> Suppressor {
        let mut s = Suppressor::new();
        for &(k, v) in SCENE.iter().chain(extra) {
            s.set_param(k, v);
        }
        s.prepare(kit::SR, block, 2);
        s
    }

    fn mk_default(block: usize) -> Suppressor {
        let mut s = Suppressor::new();
        s.prepare(kit::SR, block, 2);
        s
    }

    #[test]
    fn bypassed_output_is_the_input_bit_for_bit() {
        let ms = kit::assert_bit_for_bit(&mk, &[("fix1_cut", 15.0), ("polarity", 1.0), ("shift", 4.0)], 20.5);
        eprintln!("suppressor: the input bit for bit {ms} ms after the switch");
    }

    #[test]
    fn bypassed_costs_nothing() {
        timed(|| kit::assert_cheap("suppressor", &mk));
    }

    #[test]
    fn unbypass_and_bypass_on_a_held_note() {
        let x = kit::held_note(96000, 110.0);
        let s = kit::assert_switches("suppressor", &mk, &x, 0.02, 0.0);
        eprintln!("suppressor worst: {s}");
    }

    #[test]
    fn arrival_in_a_chain() {
        let x = kit::held_note(48000, 110.0);
        timed(|| {
            kit::assert_arrival("suppressor", &mk_default, &SCENE, &x, &|s: &Suppressor| s.is_dormant(), 20.0, 200.0);
        });
    }

    /// What a patch sets before any signal lands at once: the Fixed notches without their 20 ms glide.
    #[test]
    fn a_patch_before_any_signal_lands_at_once() {
        let x = kit::held_note(24000, 110.0);
        let floor = kit::pink(1440, 3e-4, 5);
        let mut a = mk_default(64);
        let mut fa = floor.clone();
        a.process(&mut [&mut fa]);
        for &(k, v) in SCENE.iter() {
            a.set_param(k, v);
        }
        // the pedal loaded with it, fed the same floor
        let mut b = mk(64, &[]);
        let mut fb = floor.clone();
        b.process(&mut [&mut fb]);
        let (mut ya, mut yb) = (x.clone(), x.clone());
        for (ca, cb) in ya.chunks_mut(64).zip(yb.chunks_mut(64)) {
            a.process(&mut [ca]);
            b.process(&mut [cb]);
        }
        assert_eq!(a.notches(), b.notches());
        let d = ya.iter().zip(&yb).map(|(p, q)| (p - q).abs()).fold(0.0f32, f32::max);
        eprintln!("suppressor: a patch before any signal, {d:e} off the pedal loaded with it");
        assert!(d < 1e-4, "the patch glided: {d}");
    }

    /// A Live notch the policy set, and a learned (sticky) one, survive a bypass: bypassed for a second
    /// and switched on, the same notches cut, from the wake.
    #[test]
    fn learned_and_live_notches_survive_a_bypass() {
        let sr = 48000.0;
        let mut s = sup(sr, 1, &[("content", 1.0)]);
        let x = howl_like((sr * 1.5) as usize, sr as f64, 1234.0, 60.0, -60.0, -10.0, 4);
        run(&mut s, &x, 128);
        let before = s.notches();
        assert!(!before.is_empty());
        s.set_param("bypass", 1.0);
        let y = pink(48000, 9);
        let out = run(&mut s, &y, 128);
        assert!(s.is_dormant());
        assert!(out[960..].iter().zip(&y[960..]).all(|(a, b)| a.to_bits() == b.to_bits()));
        assert_eq!(s.notches(), before, "the notches moved while bypassed");
        s.set_param("bypass", 0.0);
        run(&mut s, &vec![0.0f32; 128], 128);
        assert!(!s.is_dormant());
        assert_eq!(s.notches(), before);
        assert!(s.response_db(1234.0) < -3.0, "the Live notch does not cut: {}", s.response_db(1234.0));
        // learn then bypass: the learned slot stays sticky across the bypass
        let mut l = sup(sr, 1, &[("learn", 1.0), ("live_count", 0.0)]);
        let x = howl_like((sr * 1.5) as usize, sr as f64, 2000.0, 60.0, -60.0, -20.0, 6);
        run(&mut l, &x, 128);
        l.set_param("learn", 0.0);
        run(&mut l, &vec![0.0f32; 4800], 128);
        let sticky = l.sticky();
        assert!(sticky.iter().any(|q| q[0] > 0.0));
        l.set_param("bypass", 1.0);
        run(&mut l, &pink(48000, 10), 128);
        l.set_param("bypass", 0.0);
        run(&mut l, &pink(4800, 11), 128);
        assert_eq!(l.sticky(), sticky, "the learned notch was lost on a bypass");
    }

    /// Clear, pressed while dormant, frees every slot: the gestures run bypassed.
    #[test]
    fn clear_works_while_bypassed() {
        let sr = 48000.0;
        let mut s = sup(sr, 1, &[("content", 1.0)]);
        let x = howl_like((sr * 1.2) as usize, sr as f64, 900.0, 60.0, -60.0, -15.0, 7);
        run(&mut s, &x, 128);
        assert!(s.policy().slots.iter().any(|q| q.busy()));
        s.set_param("bypass", 1.0);
        run(&mut s, &vec![0.0f32; 4800], 128);
        assert!(s.is_dormant());
        s.set_param("clear", 1.0);
        run(&mut s, &vec![0.0f32; 128], 128);
        s.set_param("clear", 0.0);
        assert!(s.policy().slots.iter().all(|q| !q.busy()));
        s.set_param("bypass", 0.0);
        run(&mut s, &vec![0.0f32; 2048], 128);
        assert!(s.notches().is_empty());
    }
}

/// A ring after a long dormant bypass (golem-rack): 10 s bypassed over a bed, switched on, a ring
/// starting `lag` after the wake (2.5 kHz, −40 dBFS, +60 dB / s, capped at −6 dBFS); the time from the
/// ring's start until the path cuts it by 6 dB, against the same render on a pedal never bypassed.
/// Returns (never bypassed, woken) in ms, per content mode and lag.
fn ring_catch(speech: bool, lag_ms: f64, start_db: f64) -> (Option<f64>, Option<f64>) {
    let sr = 48000.0f32;
    let block = 32;
    let pre = (10.0 * sr) as usize / block * block;
    let lag = (lag_ms * 0.001 * sr as f64) as usize;
    let n = pre + lag + 48000;
    // the bed: pink at about −30 dBFS RMS (a voice / guitar bus with no ring)
    let bed: Vec<f32> = pink(n, 21).iter().map(|v| v * 0.3).collect();
    let ring = howl_like(48000, sr as f64, 2500.0, 60.0, start_db, -6.0, 22);
    let mut x = bed.clone();
    for (k, r) in ring.iter().enumerate() {
        x[pre + lag + k] += r;
    }
    let catch = |bypass_first: bool| {
        let mut s = sup(sr, 1, &[("content", if speech { 1.0 } else { 0.0 })]);
        if bypass_first {
            s.set_param("bypass", 1.0);
        }
        let mut y = x.clone();
        let mut at = None;
        for (b, c) in y.chunks_mut(block).enumerate() {
            let t = b * block;
            if bypass_first && t == pre {
                assert!(s.is_dormant(), "not dormant before the wake");
                s.set_param("bypass", 0.0);
            }
            s.process(&mut [c]);
            if t >= pre + lag && at.is_none() && s.response_db(2500.0) <= -6.0 {
                at = Some((t + block - pre - lag) as f64 / 48.0);
            }
        }
        at
    };
    (catch(false), catch(true))
}

/// golem-rack's stage question: the woken pedal catches a ring no later than one never bypassed, plus
/// one analysis frame (8 ms), in Speech and Music, the ring starting at the wake, 50 and 200 ms after
/// (and from −20 dBFS, where the catch is quick enough for the wake's window refill to show).
#[test]
fn a_ring_after_a_long_dormant_bypass() {
    for speech in [true, false] {
        for (lag, start) in [(0.0, -40.0), (50.0, -40.0), (200.0, -40.0), (0.0, -20.0), (50.0, -20.0)] {
            let (on, woken) = ring_catch(speech, lag, start);
            eprintln!("{} ring from {start} dBFS {lag} ms after the wake: cut 6 dB after {on:?} ms never bypassed, {woken:?} ms woken", if speech { "Speech" } else { "Music" });
            let (on, woken) = (on.expect("never caught"), woken.expect("never caught after the wake"));
            assert!(woken <= on + 8.0, "lag {lag}: woken {woken} ms vs {on} ms");
        }
    }
}
