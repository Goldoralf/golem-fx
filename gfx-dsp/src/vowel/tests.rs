// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

const RATES: [f64; 4] = [44100.0, 48000.0, 96000.0, 192000.0];

fn db(x: f64) -> f64 {
    10.0 * x.log10()
}

#[test]
fn specenv_vowels_are_these_rows() {
    // specenv::VOWELS is a e i o u = AH EH EE AW OO, men's F1 – F3 (gfx-formant's templates)
    let rows = [AH, EH, EE, AW, OO];
    for (i, &v) in rows.iter().enumerate() {
        assert_eq!(crate::specenv::VOWELS[i], F123[0][v], "{}", VOWEL_NAMES[v]);
    }
}

#[test]
fn tables_are_ordered_and_sane() {
    for m in 0..MOUTHS {
        for v in 0..N_VOWELS {
            let t = target(m, v);
            for k in 0..4 {
                assert!(t.f[k] < t.f[k + 1], "mouth {m} {}: F{} ≥ F{}", VOWEL_NAMES[v], k + 1, k + 2);
            }
        }
    }
    // the women's and children's F1 – F3 lie above the men's on average
    let r = mouth_ratio(1);
    let c = mouth_ratio(2);
    for k in 0..3 {
        assert!(r[k] > 1.05 && c[k] > r[k], "{r:?} {c:?}");
    }
}

/// README §2.6: the power through the tract on the reference spectrum, men's set, q 100 %, by dense
/// integration (the review's [P] table, `tube` 0 and 100 %).
#[test]
fn level_table_of_the_design() {
    let tube0 = [-3.4, 3.1, 5.8, 10.4, 14.4, 12.0, 10.4, 8.2, 4.3, -1.3, 9.4, -6.0];
    let tube1 = [-5.2, 2.6, 5.4, 10.2, 14.5, 12.0, 10.5, 8.3, 4.3, -1.7, 9.5, -8.6];
    let fs = 48000.0;
    let mut worst = 0.0f64;
    for (tube, table) in [(0.0, tube0), (1.0, tube1)] {
        let d = DriverBand::at(tube, fs);
        for v in 0..N_VOWELS {
            let p = db(tract_power_dense(&target(0, v), &d, RAD_ZERO_HZ));
            worst = worst.max((p - table[v]).abs());
            assert!((p - table[v]).abs() <= 0.6, "tube {tube} {}: {p:.2} dB, table {:.1}", VOWEL_NAMES[v], table[v]);
        }
    }
    eprintln!("level table: worst {worst:.2} dB from the design's");
}

/// The residue estimate against the dense integral (review: 0 … +1.2 dB at q 100 %, +1.4 with the driver;
/// ≤ +0.6 at 200 %, ≤ +0.2 at 400 %, ≤ +2.2 at 50 %, ≤ +3.2 at 25 %; one-sided).
#[test]
fn power_estimate_against_the_integral() {
    let fs = 48000.0;
    for (q, lo, hi) in [(25.0, -0.3, 3.4), (50.0, -0.3, 2.4), (100.0, -0.3, 1.6), (200.0, -0.3, 0.8), (400.0, -0.3, 0.4)] {
        let mut range = (f64::MAX, f64::MIN);
        for tube in [0.0, 1.0] {
            let d = DriverBand::at(tube, fs);
            for m in 0..MOUTHS {
                for v in 0..N_VOWELS {
                    let t = shape(&target(m, v), 0.0, q, fs);
                    let e = db(tract_power(&t, &d, RAD_ZERO_HZ)) - db(tract_power_dense(&t, &d, RAD_ZERO_HZ));
                    range = (range.0.min(e), range.1.max(e));
                }
            }
        }
        eprintln!("q {q}: estimate − integral {:.2} … {:.2} dB", range.0, range.1);
        assert!(range.0 >= lo && range.1 <= hi, "q {q}: {range:?}");
    }
}

/// Along a sweep the estimate's error moves smoothly (the 48-point grid jumped 1.5 dB per 0.5 % of travel): what
/// `even` 100 % leaves of the level's change between two points 0.5 % apart.
#[test]
fn power_estimate_is_smooth_along_a_sweep() {
    let fs = 48000.0;
    let d = DriverBand::at(1.0, fs);
    for path in [&PATHS[0][..], &PATHS[5][..], &PATHS[6][..]] {
        let tg: Vec<Target> = path.iter().map(|&v| target(0, v)).collect();
        let mut prev = None;
        let mut worst = 0.0f64;
        for i in 0..=200 {
            let t = shape(&path_at(&tg, i as f64 / 200.0), 0.0, 400.0, fs);
            let p = db(tract_power(&t, &d, RAD_ZERO_HZ)) - db(tract_power_dense(&t, &d, RAD_ZERO_HZ));
            if let Some(q) = prev {
                worst = worst.max((p - q as f64).abs());
            }
            prev = Some(p);
        }
        eprintln!("{path:?}: estimate error moves {worst:.3} dB per 0.5 % at q 400 %");
        assert!(worst < 0.3, "{path:?}: {worst:.2} dB per 0.5 %");
    }
}

/// The digital section's −3 dB bandwidth against the analog prototype's (review: within 1 % from 730 Hz to
/// 0.42 fs at 44.1 and 48 kHz), and its peak where it is set.
#[test]
fn bandwidth_compensation() {
    let analog = |f: f64, ff: f64, bb: f64| res_power(f, ff, bb);
    let band = |p: &dyn Fn(f64) -> f64, ff: f64, top: f64| {
        // peak, then the −3 dB points by a dense scan
        let n = 200_000;
        let (lo, hi) = (0.3 * ff, top.min(2.5 * ff));
        let xs: Vec<f64> = (0..=n).map(|i| lo + (hi - lo) * i as f64 / n as f64).collect();
        let ys: Vec<f64> = xs.iter().map(|&f| p(f)).collect();
        let (ip, &pk) = ys.iter().enumerate().max_by(|a, b| a.1.partial_cmp(b.1).unwrap()).unwrap();
        let half = pk / 2.0;
        let a = (0..ip).rev().find(|&i| ys[i] < half).map_or(lo, |i| xs[i]);
        let b = (ip..=n).find(|&i| ys[i] < half).map_or(hi, |i| xs[i]);
        (xs[ip], b - a)
    };
    for fs in [44100.0, 48000.0] {
        for (ff, bb) in [(730.0, 70.0), (2000.0, 100.0), (3750.0, 200.0), (4875.0, 260.0), (9750.0, 260.0), (0.42 * fs, 400.0)] {
            let (g, k) = section_coefs(ff, bb, fs);
            let dig = move |f: f64| {
                let u = (PI * f / fs).tan() / g;
                1.0 / ((1.0 - u * u) * (1.0 - u * u) + k * k * u * u)
            };
            let (pa, ba) = band(&|f| analog(f, ff, bb), ff, 0.499 * fs);
            let (pd, bd) = band(&dig, ff, 0.499 * fs);
            // 1 % up to F5 of a child's mouth one octave up; 2 % at the clamp (0.42 fs)
            let tol = if ff > 0.3 * fs { 0.02 } else { 0.01 };
            assert!((bd / ba - 1.0).abs() < tol, "fs {fs} F {ff:.0} B {bb}: digital {bd:.1} Hz, analog {ba:.1} Hz");
            assert!((pd / pa - 1.0).abs() < 0.01, "fs {fs} F {ff:.0}: peak {pd:.1} vs {pa:.1}");
        }
    }
}

#[test]
fn erb_round_trip_and_path_points() {
    for f in [60.0, 300.0, 1090.0, 3750.0, 20000.0] {
        assert!((erb_inv(erb(f)) - f).abs() < 1e-9 * f);
    }
    for (pi, path) in PATHS.iter().enumerate() {
        let tg: Vec<Target> = path.iter().map(|&v| target(0, v)).collect();
        let n = tg.len();
        for (i, t) in tg.iter().enumerate() {
            let p = path_at(&tg, i as f64 / (n - 1) as f64);
            for k in 0..5 {
                assert!((p.f[k] - t.f[k]).abs() < 1e-9 * t.f[k], "{}: target {i}", PATH_NAMES[pi]);
            }
        }
        // midpoints: F on the ERB-rate midpoint (within 1 %)
        for i in 0..n - 1 {
            let p = path_at(&tg, (i as f64 + 0.5) / (n - 1) as f64);
            for k in 0..5 {
                let mid = erb_inv(0.5 * (erb(tg[i].f[k]) + erb(tg[i + 1].f[k])));
                assert!((p.f[k] / mid - 1.0).abs() < 0.01);
            }
        }
    }
    // AH → EE midpoints: F1 463 Hz on ERB-rate (444 log, 500 linear), F2 1,594 Hz (the design's [A] figures,
    // 479 / 466 / 505 and 1,576, do not follow from its own table; README As coded)
    let m = lerp(&target(0, AH), &target(0, EE), 0.5);
    assert!((m.f[0] - 462.8).abs() < 0.5 && (m.f[1] - 1593.8).abs() < 0.5, "{:?}", m.f);
    // p past the ends reads the last target, never past it (review #9)
    let tg: Vec<Target> = PATHS[1].iter().map(|&v| target(0, v)).collect();
    assert_eq!(path_at(&tg, 1.0), tg[2]);
    assert_eq!(path_at(&tg, 1.5), tg[2]);
}

#[test]
fn consonant_starts() {
    let ah = target(0, AH);
    let ee = target(0, EE);
    // the sonorants start at their position
    let w = consonant(0, 0);
    assert_eq!(consonant_start(&w, 0, &ah), w);
    assert_eq!(w.f[1], 610.0);
    // a g before AH starts F2 near 1,360 Hz, before EE near 2,200 Hz (README §2.8: linear figures; here on ERB)
    let g = consonant(0, 6);
    let a = consonant_start(&g, 6, &ah).f[1];
    let e = consonant_start(&g, 6, &ee).f[1];
    assert!((a - 1360.0).abs() < 60.0 && (e - 2200.0).abs() < 30.0, "{a:.0} {e:.0}");
}

/// The radiation shelf: 0 dB at 1 kHz, −12.1 dB below 100 Hz, +13.9 dB high, at every rate (measured by
/// running sines through it).
#[test]
fn radiation_shelf() {
    for fs in RATES {
        let r = Radiation::new(RAD_ZERO_HZ, RAD_POLE_HZ, fs);
        let gain = |f: f64| {
            let mut s = 0.0;
            let n = (fs * 0.5) as usize;
            let (mut ei, mut eo) = (0.0, 0.0);
            for i in 0..n {
                let x = (2.0 * PI * f * i as f64 / fs).sin();
                let y = r.process(&mut s, x);
                if i > n / 2 {
                    ei += x * x;
                    eo += y * y;
                }
            }
            db(eo / ei)
        };
        let (g1k, g50) = (gain(1000.0), gain(50.0));
        assert!(g1k.abs() < 0.05, "fs {fs}: {g1k:.2} dB at 1 kHz");
        assert!((g50 - 10.0 * Radiation::power(50.0, RAD_ZERO_HZ, RAD_POLE_HZ).log10()).abs() < 0.1, "fs {fs}: {g50:.2} dB at 50 Hz");
        assert!((10.0 * Radiation::power(20.0, RAD_ZERO_HZ, RAD_POLE_HZ).log10() + 12.1).abs() < 0.1);
        if fs >= 96000.0 {
            let g20k = gain(20000.0);
            assert!((g20k - 10.0 * Radiation::power(20000.0, RAD_ZERO_HZ, RAD_POLE_HZ).log10()).abs() < 0.5, "fs {fs}: {g20k:.2} dB at 20 kHz");
        }
    }
}

/// The cascade as run (TPT lanes, coefficients from `section_coefs`): a sine at each formant of AH is passed
/// with the analog product's gain within 1 dB (at 44.1 kHz F3 stands 0.9 dB low: the warped skirts of F1 / F2
/// and the bandwidth compensation, which keeps B in Hz and lowers the peak by (1 + g²) θ / g), at every rate.
#[test]
fn cascade_matches_the_analog_product() {
    for fs in RATES {
        let t = target(0, AH);
        let mut tract = CascadeTract::default();
        let (mut g, mut k) = ([0.0; 5], [0.0; 5]);
        for i in 0..5 {
            (g[i], k[i]) = section_coefs(t.f[i], t.b[i], fs);
        }
        tract.set_now(&g, &k);
        for &f in &[200.0, t.f[0], t.f[1], 1700.0, t.f[2]] {
            let mut lane = [Tpt::default(); 5];
            let n = (fs * 0.4) as usize;
            let (mut ei, mut eo) = (0.0, 0.0);
            for i in 0..n {
                let x = (2.0 * PI * f * i as f64 / fs).sin();
                let mut y = x;
                for s in 0..5 {
                    y = lane[s].low(y, &tract.c[s]);
                }
                if i > n / 2 {
                    ei += x * x;
                    eo += y * y;
                }
            }
            let mut a = 1.0;
            for s in 0..5 {
                a *= res_power(f, t.f[s], t.b[s]);
            }
            let (got, want) = (db(eo / ei), db(a));
            assert!((got - want).abs() < 1.0, "fs {fs} f {f:.0}: {got:.2} dB, analog {want:.2}");
        }
    }
}

#[test]
fn ramp_reaches_its_target() {
    let mut r = Ramped::<2>::default();
    r.set_now(&[0.1, 0.2], &[1.0, 0.5]);
    r.set_target(&[0.3, 0.2], &[0.5, 0.5], 16);
    for _ in 0..16 {
        r.tick();
    }
    assert!(r.is_settled());
    let c = TptCoefs::new(0.3, 0.5);
    assert!((r.c[0].a1 - c.a1).abs() < 1e-12 && (r.c[0].k - 0.5).abs() < 1e-12);
}
