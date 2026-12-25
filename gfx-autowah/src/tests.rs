// SPDX-License-Identifier: GPL-3.0-or-later
//! The envelope filter's own bench suite (README.md §6).

use super::*;

const SR: f32 = 48000.0;

fn aw(f: impl FnOnce(&mut Settings)) -> Autowah {
    let mut a = Autowah::new();
    a.prepare(SR, 4800, 1);
    let mut s = Settings::default();
    f(&mut s);
    a.set(s);
    a.reset();
    a
}

/// Plucked notes: a 220 Hz tone with a fast attack and exponential decay, every 500 ms.
fn plucks(n: usize, amp: f32) -> Vec<f32> {
    (0..n)
        .map(|i| {
            let t = (i % 24000) as f32 / SR;
            amp * (-t * 6.0).exp() * (std::f32::consts::TAU * 220.0 * i as f32 / SR).sin()
        })
        .collect()
}

#[test]
fn position_is_relative_to_the_playing_level() {
    for &(slow, lvl) in &[(-30.0f32, -24.0f32), (-10.0, -4.0)] {
        let p = Autowah::position_of(lvl, slow, 0.3);
        let p0 = Autowah::position_of(-24.0, -30.0, 0.3);
        assert!((p - p0).abs() < 1e-6, "{p} vs {p0}");
    }
}

#[test]
fn same_sweep_at_any_input_level() {
    // the envelope position's average over the last 3 s, at −30 and −10 dBFS
    let spectrum_centroid = |amp: f32| {
        let mut a = aw(|s| s.ftype = FilterType::BandPass);
        let x = plucks(48000 * 6, amp);
        let mut y = x.clone();
        for c in y.chunks_mut(480) {
            a.process(&mut [c]);
        }
        // energy ratio above / below 1 kHz in the output, last 3 s (level-normalised)
        let tail = &y[48000 * 3..];
        let mut hp = Svf::new();
        hp.set(SvfMode::HighPass, 1000.0, 0.707, 0.0, SR);
        let hi: f64 = tail.iter().map(|v| (hp.process(*v) as f64).powi(2)).sum();
        let all: f64 = tail.iter().map(|v| (*v as f64).powi(2)).sum();
        hi / all
    };
    let soft = spectrum_centroid(0.03);
    let loud = spectrum_centroid(0.3);
    assert!((soft / loud - 1.0).abs() < 0.15, "soft {soft:.3}, loud {loud:.3}");
}

#[test]
fn vowel_table_is_continuous() {
    let (a0, b0) = formants(0.0);
    assert!((a0 - VOWELS[0].0).abs() < 1e-2 && (b0 - VOWELS[0].1).abs() < 1e-2);
    let (a, b) = formants(1.0);
    assert!((a - VOWELS[4].0).abs() < 1e-3 && (b - VOWELS[4].1).abs() < 1e-3);
    let mut last = formants(0.0);
    for k in 1..=100 {
        let f = formants(k as f32 / 100.0);
        assert!((f.0 / last.0).ln().abs() < 0.05 && (f.1 / last.1).ln().abs() < 0.05);
        last = f;
    }
}

#[test]
fn stable_at_extreme_resonance() {
    for t in FilterType::ALL {
        let mut a = aw(|s| {
            s.ftype = t;
            s.peak = 20.0;
            s.four_poles = true;
            s.drive = 24.0;
            s.source = 1;
            s.rate = 10.0;
        });
        let mut rng = Rng::new(2);
        let mut y: Vec<f32> = (0..48000).map(|_| rng.bipolar()).collect();
        for c in y.chunks_mut(64) {
            a.process(&mut [c]);
        }
        assert!(y.iter().all(|v| v.is_finite() && v.abs() < 100.0), "{t:?}");
    }
}

#[test]
fn bass_keep_leaves_the_fundamental() {
    let mut a = aw(|s| {
        s.bass_keep = 150.0;
        s.ftype = FilterType::HighPass;
        s.low = 1500.0;
        s.high = 4000.0;
    });
    let x: Vec<f32> = (0..48000).map(|i| 0.3 * (std::f32::consts::TAU * 41.2 * i as f32 / SR).sin()).collect();
    let mut y = x.clone();
    for c in y.chunks_mut(480) {
        a.process(&mut [c]);
    }
    let e = |v: &[f32]| v[24000..].iter().map(|s| (*s as f64).powi(2)).sum::<f64>();
    let db = 10.0 * (e(&y) / e(&x)).log10();
    assert!(db.abs() < 0.5, "{db:.2} dB at 41 Hz");
}

/// Settings that reach every path of the follower (responses Fast / Smooth / Opto, every source, the
/// sensitivities, attack and release extremes) and of the filter, as (id, value) pairs.
const NULL_SETTINGS: [&[(&str, f32)]; 14] = [
    &[],
    &[("response", 1.0)],
    &[("response", 2.0), ("release", 900.0)],
    &[("wah", 0.0), ("type", 0.0), ("poles", 1.0)],
    &[("wah", 1.0), ("type", 1.0), ("attack", 0.5), ("release", 10.0)],
    &[("type", 2.0), ("direction", 1.0), ("attack", 100.0), ("release", 2000.0)],
    &[("type", 4.0), ("drive", 18.0), ("bass_keep", 120.0)],
    &[("type", 5.0), ("response", 2.0), ("wah", 0.7)],
    &[("source", 1.0), ("rate", 3.0)],
    &[("source", 2.0), ("sync", 13.0)],
    &[("source", 3.0), ("response", 1.0), ("wah", 0.55)],
    &[("type", 0.0), ("peak", 20.0), ("low", 80.0), ("high", 6000.0), ("mix", 60.0), ("level", -6.0)],
    &[("type", 3.0), ("peak", 0.5), ("response", 2.0), ("attack", 30.0), ("release", 40.0)],
    &[("type", 1.0), ("poles", 1.0), ("drive", 24.0), ("wah", 0.15), ("response", 2.0)],
];

/// gfx-autowah's follower moved into gfx-dsp `envelope::RelativeWindow` (gfx-seqfilter, 2026-12-25): every
/// setting above, mono and stereo, 44.1 – 192 kHz, plucks at −30 and −10 dBFS then silence (the slow level
/// freezes under −70 dB), mid-render changes of sensitivity and response, renders bit for bit as before
/// (FNV-1a of the f32 bits). The reference hash was taken on the code before the move.
#[test]
fn renders_are_bit_identical_to_before_the_relative_window_move() {
    let mut h = 0xcbf29ce484222325u64;
    let mut fnv = |y: &[f32]| {
        for v in y {
            for b in v.to_bits().to_le_bytes() {
                h ^= b as u64;
                h = h.wrapping_mul(0x100000001b3);
            }
        }
    };
    for sr in [44100.0f32, 48000.0, 96000.0, 192000.0] {
        let n = (sr * 2.4) as usize;
        let per = (sr * 0.37) as usize;
        let x: Vec<f32> = (0..n)
            .map(|i| {
                if i > n * 3 / 4 {
                    return 0.0;
                }
                let amp = if i < n * 3 / 8 { 0.0316 } else { 0.316 };
                let t = (i % per) as f32 / sr;
                amp * (-t * 7.0).exp() * ((std::f32::consts::TAU * 196.0 * i as f32 / sr).sin() + 0.3 * (std::f32::consts::TAU * 1310.0 * i as f32 / sr).sin())
            })
            .collect();
        for ps in NULL_SETTINGS.iter() {
            for nch in [1usize, 2] {
                let mut a = Autowah::new();
                a.prepare(sr, 512, nch);
                for &(id, v) in ps.iter() {
                    a.set_param(id, v);
                }
                a.set_transport(gfx_dsp::transport::TransportInfo { tempo: Some(128.0), pos_beats: None, playing: false });
                a.reset();
                let mut l = x.clone();
                let mut r: Vec<f32> = x.iter().map(|v| -0.6 * v).collect();
                let mut start = 0usize;
                let mut blk = 0usize;
                while start < n {
                    let len = [256usize, 97, 512, 33][blk % 4].min(n - start);
                    match blk {
                        40 => a.set_param("wah", 0.8),
                        90 => a.set_param("release", 400.0),
                        _ => {}
                    }
                    let (pl, pr) = (&mut l[start..start + len], &mut r[start..start + len]);
                    if nch == 1 {
                        a.process(&mut [pl]);
                    } else {
                        a.process(&mut [pl, pr]);
                    }
                    start += len;
                    blk += 1;
                }
                fnv(&l);
                if nch == 2 {
                    fnv(&r);
                }
            }
        }
    }
    println!("autowah render hash {h:#018x}");
    assert_eq!(h, REFERENCE_HASH, "gfx-autowah's renders changed");
}

/// Taken on the code before the move (gfx-autowah as of 6ce6684).
const REFERENCE_HASH: u64 = 0x26c1_0e58_607d_ba57;
