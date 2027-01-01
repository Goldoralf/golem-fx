// SPDX-License-Identifier: GPL-3.0-or-later
//! Tests: the dormant bypass and golem's arrival of a patch (golem-rack, 2027-01-01), generic over the
//! effect. The same file in every pedal that adopted it (gfx-fuzz's tests are the reference).
#![allow(dead_code)]

use gfx_dsp::svf::{Svf, SvfMode};
use gfx_dsp::Effect;
use std::f64::consts::PI;

pub const SR: f64 = 48000.0;
/// Below this peak the input is silence (−50 dBFS), as the effects' `QUIET`.
pub const QUIET: f32 = 3.16e-3;

/// A prepared instance with `set` applied before `prepare` (a patch that loads with it), blocks of
/// `block`, stereo.
pub type Make<T> = fn(&[(&str, f32)], usize) -> T;

/// Renders stereo in blocks of `block`; `ev` (sample, id, value) lands on the first block start at or
/// after its sample. Returns (l, r, ns per block).
pub fn render2<T: Effect>(e: &mut T, l: &[f32], r: &[f32], block: usize, ev: &[(usize, &str, f32)]) -> (Vec<f32>, Vec<f32>, Vec<f64>) {
    let (mut a, mut b) = (l.to_vec(), r.to_vec());
    let mut ns = Vec::new();
    let mut i = 0;
    let mut done = vec![false; ev.len()];
    while i < a.len() {
        for (k, &(t, id, v)) in ev.iter().enumerate() {
            if !done[k] && t <= i {
                e.set_param(id, v);
                done[k] = true;
            }
        }
        let m = block.min(a.len() - i);
        let t = std::time::Instant::now();
        e.process(&mut [&mut a[i..i + m], &mut b[i..i + m]]);
        ns.push(t.elapsed().as_secs_f64() * 1e9);
        i += m;
    }
    (a, b, ns)
}

/// A2 with its octave, a guitar's held open string at a DI's level (−11 dBFS peak).
pub fn held_note(n: usize) -> Vec<f32> {
    (0..n)
        .map(|i| {
            let t = i as f64 / SR;
            (0.25 * (2.0 * PI * 110.0 * t).sin() + 0.08 * (2.0 * PI * 220.0 * t).sin()) as f32
        })
        .collect()
}

/// Pink-ish noise (Paul Kellet's filter) at `rms`.
pub fn pink(n: usize, rms: f64, seed: u64) -> Vec<f32> {
    let mut s = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut b = [0.0f64; 7];
    let mut y: Vec<f64> = (0..n)
        .map(|_| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            let x = (s >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0;
            b[0] = 0.99886 * b[0] + x * 0.0555179;
            b[1] = 0.99332 * b[1] + x * 0.0750759;
            b[2] = 0.96900 * b[2] + x * 0.1538520;
            b[3] = 0.86650 * b[3] + x * 0.3104856;
            b[4] = 0.55000 * b[4] + x * 0.5329522;
            b[5] = -0.7616 * b[5] - x * 0.0168980;
            let v = b.iter().sum::<f64>() + x * 0.5362;
            b[6] = x * 0.115926;
            v
        })
        .collect();
    let r = (y.iter().map(|v| v * v).sum::<f64>() / n.max(1) as f64).sqrt().max(1e-30);
    y.iter_mut().for_each(|v| *v *= rms / r);
    y.into_iter().map(|v| v as f32).collect()
}

pub fn median(v: &[f64]) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    s[s.len() / 2]
}

fn bits_eq(y: &[f32], x: &[f32]) -> bool {
    y.iter().zip(x).all(|(a, b)| a.to_bits() == b.to_bits())
}

/// Bypassed, the output is the input bit for bit (delayed by `lat`): loaded bypassed (L == R and
/// L ≠ R) with `while_bypassed` events, and switched to bypass while playing (from `settle` samples
/// after the switch on); blocks 32, 64, 96, 128.
pub fn bit_for_bit<T: Effect>(make: Make<T>, set: &[(&str, f32)], while_bypassed: &[(usize, &str, f32)], settle: usize, lat: usize) {
    let n = 24000.max(4800 + settle + 9600);
    let x = pink(n, 0.1, 21);
    let d = pink(n, 0.02, 22);
    let r: Vec<f32> = x.iter().zip(&d).map(|(a, b)| a + b).collect();
    let delayed = |v: &[f32]| -> Vec<f32> { (0..v.len()).map(|k| if k >= lat { v[k - lat] } else { 0.0 }).collect() };
    let (xd, rd) = (delayed(&x), delayed(&r));
    for block in [32, 64, 96, 128] {
        for (right, want) in [(&x, &xd), (&r, &rd)] {
            let mut s = set.to_vec();
            s.push(("bypass", 1.0));
            let mut e = make(&s, block);
            let (l, rr, _) = render2(&mut e, &x, right, block, while_bypassed);
            assert!(bits_eq(&l[lat..], &xd[lat..]), "block {block}: L moved, loaded bypassed");
            assert!(bits_eq(&rr[lat..], &want[lat..]), "block {block}: R moved, loaded bypassed");
        }
        for (right, want) in [(&x, &xd), (&r, &rd)] {
            let mut e = make(set, block);
            let (l, rr, _) = render2(&mut e, &x, right, block, &[(4800, "bypass", 1.0)]);
            let from = (4800 + settle + block).max(lat);
            assert!(bits_eq(&l[from..], &xd[from..]), "block {block}: L not the input {settle} samples after the switch");
            assert!(bits_eq(&rr[from..], &want[from..]), "block {block}: R not the input {settle} samples after the switch");
        }
    }
}

/// Bypassed (dormant) costs under 2 % of on (+ 3 ns): (block, on, bypassed) ns per frame.
pub fn cost<T: Effect>(make: Make<T>, set: &[(&str, f32)]) -> Vec<(usize, f64, f64)> {
    let x = pink(48000, 0.1, 23);
    let d = pink(48000, 0.02, 24);
    let r: Vec<f32> = x.iter().zip(&d).map(|(a, b)| a + b).collect();
    let mut out = Vec::new();
    for block in [32, 96, 128] {
        let run = |byp: f32| {
            let mut s = set.to_vec();
            s.push(("bypass", byp));
            let mut e = make(&s, block);
            // the best of three (a loaded machine's clock)
            (0..3)
                .map(|_| {
                    let (_, _, ns) = render2(&mut e, &x, &r, block, &[]);
                    ns.iter().sum::<f64>() / x.len() as f64
                })
                .fold(f64::INFINITY, f64::min)
        };
        let (on, off) = (run(0.0), run(1.0));
        eprintln!("block {block}: on {on:.0} ns / frame, bypassed {off:.2} ns / frame ({:.2} % of on)", 100.0 * off / on);
        // 2 % of on, plus 3 ns of the clock read per block and a loaded machine's noise
        assert!(off < 0.02 * on + 3.0, "block {block}: bypassed {off:.1} ns vs on {on:.0} ns");
        out.push((block, on, off));
    }
    out
}

/// The thump of a switch at `t0`: the peak of the output below 20 Hz (two 12 dB / oct low-passes)
/// over the 200 ms after it, and the largest sample-to-sample jump over its first 20 ms.
pub fn transition(y: &[f32], t0: usize) -> (f64, f64) {
    let from = t0.saturating_sub((0.3 * SR) as usize);
    let mut f = [Svf::new(), Svf::new()];
    for s in &mut f {
        s.set(SvfMode::LowPass, 20.0, std::f32::consts::FRAC_1_SQRT_2, 0.0, SR as f32);
    }
    let mut lf: f64 = 0.0;
    for (k, &v) in y[from..(t0 + (0.2 * SR) as usize).min(y.len())].iter().enumerate() {
        let a = f[0].process(v);
        let o = f[1].process(a);
        if from + k >= t0 {
            lf = lf.max(o.abs() as f64);
        }
    }
    let seg = &y[t0..(t0 + (0.02 * SR) as usize).min(y.len())];
    let jump = seg.windows(2).map(|p| (p[1] - p[0]).abs() as f64).fold(0.0, f64::max);
    (jump, lf)
}

/// Un-bypass and bypass figures on a loud held note, per block size.
#[derive(Debug, Clone, Copy)]
pub struct Wake {
    pub block: usize,
    /// un-bypass: largest step, the steady one (the effect on, or the dry), thump below 20 Hz, the
    /// steady one, ms from which the effect's contribution (output − input, 5 ms RMS) stays within
    /// 1 dB of the effect on all along (over 200 ms)
    pub step: f64,
    pub step_steady: f64,
    pub thump: f64,
    pub thump_steady: f64,
    pub heard_ms: Option<f64>,
    /// the same against the effect started from rest at the switch
    pub heard_fresh_ms: Option<f64>,
    /// … within 3 dB (a feedback loop restarted under the crossfade keeps a slightly different phase)
    pub heard_fresh3_ms: Option<f64>,
    /// the switch to bypass: largest step, thump
    pub bypass_step: f64,
    pub bypass_thump: f64,
}

/// Bypassed 1 s (dormant), switched on at 1 s; and the effect on, switched to bypass at 1 s. `x` the
/// note (L == R).
pub fn wake<T: Effect>(make: Make<T>, set: &[(&str, f32)], x: &[f32]) -> Vec<Wake> {
    let t0 = 48000;
    let mut out = Vec::new();
    for block in [32, 64, 96, 128] {
        let t0 = t0 / block * block;
        let mut on = make(set, block);
        let (yo, yo_r, _) = render2(&mut on, x, x, block, &[]);
        let (jo, dco) = transition(&yo, t0);
        let (jd, dcd) = transition(x, t0);
        let mut s = set.to_vec();
        s.push(("bypass", 1.0));
        let mut e = make(&s, block);
        let (yu, yu_r, _) = render2(&mut e, x, x, block, &[(t0, "bypass", 0.0)]);
        let (ju, dcu) = transition(&yu, t0);
        // the effect's own contribution (output − input) over 5 ms, both channels
        let (yur, yor) = (&yu_r, &yo_r);
        let rms = |y: &[f32], yr: &[f32], k: usize| {
            ((k..k + 240).map(|j| ((y[j] - x[j]) as f64).powi(2) + ((yr[j] - x[j]) as f64).powi(2)).sum::<f64>() / 480.0).sqrt().max(1e-12)
        };
        // from when on (5 ms windows, 1 ms apart, over 200 ms) the contribution stays within 1 dB
        let stays = |rl: &[f32], rr: &[f32], tol: f64| {
            let ks: Vec<usize> = (0..(x.len() - t0 - 240).min(9600)).step_by(48).collect();
            let off = |&k: &usize| (20.0 * (rms(&yu, yur, t0 + k) / rms(rl, rr, t0 + k)).log10()).abs() >= tol;
            match ks.iter().rposition(off) {
                None => Some(0.0),
                Some(j) if j + 1 < ks.len() => Some(ks[j + 1] as f64 / 48.0),
                _ => None,
            }
        };
        let heard_ms = stays(&yo, yor, 1.0);
        // against the effect started from rest at the switch (an effect whose sound has a slow phase,
        // beating voices, a delay's repeats: the restart's phase, not a late wake)
        let mut fr = make(set, block);
        let (mut fl, mut frr) = (yo.clone(), yo_r.clone());
        let (a, b, _) = render2(&mut fr, &x[t0..], &x[t0..], block, &[]);
        fl[t0..].copy_from_slice(&a);
        frr[t0..].copy_from_slice(&b);
        let heard_fresh_ms = stays(&fl, &frr, 1.0);
        let heard_fresh3_ms = stays(&fl, &frr, 3.0);
        let mut on2 = make(set, block);
        let (yb, _, _) = render2(&mut on2, x, x, block, &[(t0, "bypass", 1.0)]);
        let (jb, dcb) = transition(&yb, t0);
        let w = Wake { block, step: ju, step_steady: jo.max(jd), thump: dcu, thump_steady: dco.max(dcd), heard_ms, heard_fresh_ms, heard_fresh3_ms, bypass_step: jb, bypass_thump: dcb };
        eprintln!(
            "block {block}: un-bypass step {ju:.4} (steady {:.4}), thump < 20 Hz {dcu:.5} (steady {:.5}), within 1 dB of on after {heard_ms:?} ms (of a fresh start {heard_fresh_ms:?}, 3 dB {heard_fresh3_ms:?}); bypass step {jb:.4}, thump {dcb:.5}",
            w.step_steady, w.thump_steady
        );
        out.push(w);
    }
    out
}

/// golem's arrival of a patch in Golem Engine: the instance prepared with its defaults runs ~30 ms on
/// what the pedal before it outputs on silence (a floor, a small DC), then the scene sets `preset`
/// and the bypass together, then the guitar. Returns (worst block µs over the 200 ms after the scene,
/// steady median µs, ms from the scene until dormant, worst steady block µs).
pub fn arrival<T: Effect>(make: Make<T>, preset: &[(&str, f32)], floor: f64, dc: f32, bypassed: bool, block: usize, dormant: fn(&T) -> bool) -> (f64, f64, Option<f64>, f64) {
    let pre = (0.03 * SR) as usize / block * block;
    let n = pre + 48000;
    let noise = pink(n, floor, 31);
    let note = held_note(n);
    let x: Vec<f32> = (0..n).map(|i| noise[i] + dc + if i >= pre + 960 { 1.2 * note[i] } else { 0.0 }).collect();
    let mut e = make(&[], block);
    let mut ev: Vec<(usize, &str, f32)> = preset.iter().map(|&(k, v)| (pre, k, v)).collect();
    ev.push((pre, "bypass", if bypassed { 1.0 } else { 0.0 }));
    let (mut a, mut b) = (x.clone(), x.clone());
    let mut ns = Vec::new();
    let mut dormant_at = None;
    let mut i = 0;
    while i < n {
        for &(t, id, v) in &ev {
            if t == i {
                e.set_param(id, v);
            }
        }
        let m = block.min(n - i);
        let t = std::time::Instant::now();
        e.process(&mut [&mut a[i..i + m], &mut b[i..i + m]]);
        ns.push(t.elapsed().as_secs_f64() * 1e9);
        i += m;
        if i > pre && dormant(&e) && dormant_at.is_none() {
            dormant_at = Some((i - pre) as f64 / 48.0);
        }
    }
    let first = pre / block;
    let win = (0.2 * SR) as usize / block;
    let worst = ns[first..first + win].iter().cloned().fold(0.0, f64::max);
    let steady = median(&ns[first + win..]);
    let steady_worst = ns[first + win..].iter().cloned().fold(0.0, f64::max);
    (worst / 1e3, steady / 1e3, dormant_at, steady_worst / 1e3)
}

/// The arrival over floors and DC: bypassed, dormant within `settle_ms` (+ a block); on, no block over
/// the 200 ms after the scene works more than `slack`× a steady block (+ 100 µs of the clock's noise).
/// Returns the worst on-block ratio seen.
pub fn arrival_check<T: Effect>(make: Make<T>, preset: &[(&str, f32)], settle_ms: f64, slack: f64, dormant: fn(&T) -> bool) -> f64 {
    let mut worst_ratio: f64 = 0.0;
    for block in [32, 96, 128] {
        for (floor, dc, what) in [(3e-5, 0.0, "−90 dBFS noise"), (3e-4, 0.0, "−70 dBFS noise"), (1e-3, 0.0, "−60 dBFS noise"), (0.0, 1e-3, "1e-3 DC")] {
            let (w, _, d, _) = arrival(make, preset, floor, dc, true, block, dormant);
            eprintln!("block {block}, {what}, bypassed: worst {w:.1} µs, dormant after {d:?} ms");
            assert!(d.is_some_and(|ms| ms <= settle_ms + block as f64 / 48.0), "block {block}, {what}: dormant after {d:?} ms");
            // the best of up to five: a loaded machine's clock (a preempted block reads 100 – 300 µs)
            let mut best = (f64::INFINITY, 0.0, 0.0);
            for _ in 0..5 {
                let (w, s, _, sw) = arrival(make, preset, floor, dc, false, block, dormant);
                if w < best.0 {
                    best = (w, s, sw);
                }
                if best.0 < slack * best.1 + 100.0 {
                    break;
                }
            }
            let (w1, s1, sw) = best;
            eprintln!("block {block}, {what}, on: worst {w1:.1} µs, steady median {s1:.1} µs, worst steady block {sw:.1} µs");
            worst_ratio = worst_ratio.max(w1 / s1);
            assert!(w1 < slack * s1 + 100.0, "block {block}, {what}: worst {w1} µs vs steady {s1} µs");
        }
    }
    worst_ratio
}

/// Timing tests (cost, arrival) run alone: every other test of the crate holds this shared, a timing
/// test holds it exclusive, so the default parallel `cargo test` measures nothing but the pedal.
pub static TIMING: std::sync::RwLock<()> = std::sync::RwLock::new(());

pub fn timing() -> std::sync::RwLockWriteGuard<'static, ()> {
    TIMING.write().unwrap_or_else(|e| e.into_inner())
}

pub fn shared() -> std::sync::RwLockReadGuard<'static, ()> {
    TIMING.read().unwrap_or_else(|e| e.into_inner())
}
