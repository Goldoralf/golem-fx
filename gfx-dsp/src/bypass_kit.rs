// SPDX-License-Identifier: GPL-3.0-or-later
//! Measurements of the dormant bypass and of a patch's arrival, shared by the pedals' tests (asked by
//! golem-rack, 2027-01-01, after gfx-fuzz ran its circuit bypassed; gfx-fuzz's tests are the origin).
//! Nothing here runs in a plugin: renders, timings and the figures the pedals' READMEs quote.
//!
//! A pedal's test gives a maker `mk(block, extra)`: a new effect with its settings, then `extra`, then
//! `prepare(48 kHz, block, 2)`.

use crate::lfo::Rng;
use crate::svf::{Svf, SvfMode};
use crate::Effect;
use std::time::Instant;

pub const SR: f32 = 48000.0;
/// The blocks every measurement runs at.
pub const BLOCKS: [usize; 4] = [32, 64, 96, 128];

/// A pedal's maker: `mk(block, extra)` is a new effect with its scene, then `extra`, prepared at
/// [`SR`] for `block` samples, stereo.
pub type Maker<'a, E> = dyn Fn(usize, &[(&str, f32)]) -> E + 'a;

/// Pink noise (Paul Kellet's filter) at an RMS, deterministic.
pub fn pink(n: usize, rms: f32, seed: u64) -> Vec<f32> {
    let mut r = Rng::new(seed);
    let mut b = [0f64; 7];
    let mut v: Vec<f64> = (0..n)
        .map(|_| {
            let w = r.bipolar() as f64;
            b[0] = 0.99886 * b[0] + w * 0.0555179;
            b[1] = 0.99332 * b[1] + w * 0.0750759;
            b[2] = 0.96900 * b[2] + w * 0.1538520;
            b[3] = 0.86650 * b[3] + w * 0.3104856;
            b[4] = 0.55000 * b[4] + w * 0.5329522;
            b[5] = -0.7616 * b[5] - w * 0.0168980;
            let y = b[..6].iter().sum::<f64>() + b[6] + w * 0.5362;
            b[6] = w * 0.115926;
            y
        })
        .collect();
    let e = (v.iter().map(|x| x * x).sum::<f64>() / n.max(1) as f64).sqrt().max(1e-12);
    v.iter_mut().for_each(|x| *x *= rms as f64 / e);
    v.into_iter().map(|x| x as f32).collect()
}

/// A held note: `f0` and its octave (0.25 and 0.08 of full scale: a DI's open string, −11 dBFS peak).
pub fn held_note(n: usize, f0: f64) -> Vec<f32> {
    use std::f64::consts::PI;
    (0..n)
        .map(|i| {
            let t = i as f64 / SR as f64;
            (0.25 * (2.0 * PI * f0 * t).sin() + 0.08 * (2.0 * PI * 2.0 * f0 * t).sin()) as f32
        })
        .collect()
}

pub fn median(v: &[f64]) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    s[s.len() / 2]
}

/// Renders stereo in blocks of `block`; `ev` (sample, id, value) lands on the first block start at or
/// after its sample. Returns (l, r, ns per block).
pub fn render2<E: Effect>(e: &mut E, l: &[f32], r: &[f32], block: usize, ev: &[(usize, &str, f32)]) -> (Vec<f32>, Vec<f32>, Vec<f64>) {
    let (mut a, mut b) = (l.to_vec(), r.to_vec());
    let mut ns = Vec::new();
    let mut done = vec![false; ev.len()];
    let mut i = 0;
    while i < a.len() {
        for (k, &(t, id, v)) in ev.iter().enumerate() {
            if !done[k] && t <= i {
                e.set_param(id, v);
                done[k] = true;
            }
        }
        let m = block.min(a.len() - i);
        let t = Instant::now();
        e.process(&mut [&mut a[i..i + m], &mut b[i..i + m]]);
        ns.push(t.elapsed().as_secs_f64() * 1e9);
        i += m;
    }
    (a, b, ns)
}

fn same(y: &[f32], x: &[f32]) -> bool {
    y.iter().zip(x).all(|(a, b)| a.to_bits() == b.to_bits())
}

/// The first sample from which `y` stays `x` bit for bit.
pub fn settled_at(y: &[f32], x: &[f32]) -> usize {
    (0..y.len()).rev().find(|&k| y[k].to_bits() != x[k].to_bits()).map_or(0, |k| k + 1)
}

/// Bypassed, the output is the input bit for bit: loaded bypassed (L == R and L ≠ R, `moves` set while
/// bypassed at 100 and 200 ms), and switched to bypass while playing (from `max_ms` after the switch).
/// Every block of [`BLOCKS`]. Returns the worst ms from the switch to the input bit for bit.
pub fn assert_bit_for_bit<E: Effect>(mk: &Maker<'_, E>, moves: &[(&str, f32)], max_ms: f64) -> f64 {
    // long enough for a tail of `max_ms` (trails) and 200 ms after it
    let n = (4800 + (max_ms * 48.0) as usize + 9600).max(24000);
    let x = pink(n, 0.1, 21);
    let d = pink(n, 0.02, 22);
    let r: Vec<f32> = x.iter().zip(&d).map(|(a, b)| a + b).collect();
    let mut worst: f64 = 0.0;
    for block in BLOCKS {
        for right in [&x, &r] {
            let mut e = mk(block, &[("bypass", 1.0)]);
            let ev: Vec<(usize, &str, f32)> = moves.iter().enumerate().map(|(k, &(id, v))| (4800 * (k + 1), id, v)).collect();
            let (l, rr, _) = render2(&mut e, &x, right, block, &ev);
            assert!(same(&l, &x), "block {block}: L moved (loaded bypassed)");
            assert!(same(&rr, right), "block {block}: R moved (loaded bypassed)");
            let mut e = mk(block, &[]);
            let (l, rr, _) = render2(&mut e, &x, right, block, &[(4800, "bypass", 1.0)]);
            let sw = 4800usize.div_ceil(block) * block;
            let k = settled_at(&l, &x).max(settled_at(&rr, right)).max(sw);
            let ms = (k - sw) as f64 / 48.0;
            worst = worst.max(ms);
            assert!(ms <= max_ms, "block {block}: the input bit for bit {ms} ms after the switch (bound {max_ms})");
        }
    }
    worst
}

/// ns per sample-frame (stereo, L ≠ R), on and bypassed from the start, 1 s of pink, per block.
pub fn cost<E: Effect>(mk: &Maker<'_, E>, block: usize) -> (f64, f64) {
    let x = pink(48000, 0.1, 23);
    let r = pink(48000, 0.1, 24);
    let run = |byp: f32| {
        // the best of three (the clock's noise)
        (0..3)
            .map(|_| {
                let mut e = mk(block, &[("bypass", byp)]);
                let (_, _, ns) = render2(&mut e, &x, &r, block, &[]);
                ns.iter().sum::<f64>() / x.len() as f64
            })
            .fold(f64::INFINITY, f64::min)
    };
    (run(0.0), run(1.0))
}

/// Asserts the bypassed cost under 2 % of on (plus 2 ns per frame of slack for the clock), blocks 32,
/// 96, 128; prints the figures.
pub fn assert_cheap<E: Effect>(name: &str, mk: &Maker<'_, E>) {
    for block in [32, 96, 128] {
        let (on, off) = cost(mk, block);
        eprintln!("{name} block {block}: on {on:.0} ns / frame, bypassed {off:.1} ns / frame ({:.2} % of on)", 100.0 * off / on);
        assert!(off < 0.02 * on + 2.0, "{name} block {block}: bypassed {off:.1} ns vs on {on:.0} ns");
    }
}

/// The thump of a switch at `t0`: the peak below 20 Hz (two 12 dB / oct low-passes) over the 200 ms
/// after it, and the largest sample-to-sample jump over its first 20 ms.
pub fn transition(y: &[f32], t0: usize, sr: f64) -> (f64, f64) {
    let from = t0.saturating_sub((0.3 * sr) as usize);
    let mut f = [Svf::new(), Svf::new()];
    for s in &mut f {
        s.set(SvfMode::LowPass, 20.0, std::f32::consts::FRAC_1_SQRT_2, 0.0, sr as f32);
    }
    let mut lf: f64 = 0.0;
    for (k, &v) in y[from..(t0 + (0.2 * sr) as usize).min(y.len())].iter().enumerate() {
        let a = f[0].process(v);
        let o = f[1].process(a);
        if from + k >= t0 {
            lf = lf.max(o.abs() as f64);
        }
    }
    let seg = &y[t0..(t0 + (0.02 * sr) as usize).min(y.len())];
    let jump = seg.windows(2).map(|p| (p[1] - p[0]).abs() as f64).fold(0.0, f64::max);
    (jump, lf)
}

/// Un-bypass and bypass on a held note, one block size.
#[derive(Debug, Clone, Copy)]
pub struct Switches {
    /// the largest sample step of the un-bypass, the steady one (the effect on all along, or the dry)
    pub step_on: f64,
    pub step_steady: f64,
    /// the peak below 20 Hz: un-bypass, steady, the switch to bypass
    pub thump_on: f64,
    pub thump_steady: f64,
    pub thump_off: f64,
    pub step_off: f64,
    /// the peak of the first 100 ms after the un-bypass and the steady one
    pub peak_on: f64,
    pub peak_steady: f64,
    /// ms until the 5 ms RMS is within 1 dB of the effect on all along
    pub heard_ms: Option<f64>,
}

impl std::fmt::Display for Switches {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "un-bypass step {:.4} (steady {:.4}), thump < 20 Hz {:.5} (steady {:.5}), peak {:.3} (steady {:.3}), within 1 dB after {:?} ms; bypass step {:.4}, thump {:.5}",
            self.step_on, self.step_steady, self.thump_on, self.thump_steady, self.peak_on, self.peak_steady, self.heard_ms, self.step_off, self.thump_off
        )
    }
}

/// Bypassed 1 s (dormant) then switched on, against the effect on all along, and the effect on then
/// switched to bypass; `x` mono on both channels (≥ 2 s).
pub fn switches<E: Effect>(mk: &Maker<'_, E>, x: &[f32], block: usize) -> Switches {
    let sr = SR as f64;
    let t0 = 48000 / block * block;
    let mut on = mk(block, &[]);
    let (yo, _, _) = render2(&mut on, x, x, block, &[]);
    let (jo, dco) = transition(&yo, t0, sr);
    let (jd, dcd) = transition(x, t0, sr);
    let mut e = mk(block, &[("bypass", 1.0)]);
    let (yu, _, _) = render2(&mut e, x, x, block, &[(t0, "bypass", 0.0)]);
    let (ju, dcu) = transition(&yu, t0, sr);
    let pk = |y: &[f32]| y.iter().map(|v| v.abs()).fold(0.0f32, f32::max) as f64;
    let rms = |y: &[f32], k: usize| (y[k..k + 240].iter().map(|&v| (v as f64).powi(2)).sum::<f64>() / 240.0).sqrt().max(1e-12);
    let heard_ms = (0..4000).step_by(48).find(|&k| (20.0 * (rms(&yu, t0 + k) / rms(&yo, t0 + k)).log10()).abs() < 1.0).map(|k| k as f64 / 48.0);
    // on (1 s, steady), switched to bypass
    let mut e = mk(block, &[]);
    let (yb, _, _) = render2(&mut e, x, x, block, &[(t0, "bypass", 1.0)]);
    let (jb, dcb) = transition(&yb, t0, sr);
    Switches {
        step_on: ju,
        step_steady: jo.max(jd),
        thump_on: dcu,
        thump_steady: dco.max(dcd),
        thump_off: dcb,
        step_off: jb,
        peak_on: pk(&yu[t0..t0 + 4800]),
        peak_steady: pk(&yo[t0..]).max(pk(&x[t0..])),
        heard_ms,
    }
}

/// The bounds of golem's switches: the un-bypass steps no more than the steady signal (20 % and a
/// `floor` of slack), thumps no more than the pedal's own switch to bypass (25 % of margin, or
/// `thump_max`), does not
/// overshoot the steady peak by 20 %, and is heard within golem's 40 ms scene budget.
pub fn assert_switches<E: Effect>(name: &str, mk: &Maker<'_, E>, x: &[f32], floor: f64, thump_max: f64) -> Switches {
    let mut worst: Option<Switches> = None;
    for block in BLOCKS {
        let s = switches(mk, x, block);
        eprintln!("{name} block {block}: {s}");
        assert!(s.step_on <= 1.2 * s.step_steady.max(floor), "{name} block {block}: un-bypass step {} vs {}", s.step_on, s.step_steady);
        assert!(s.step_off <= 1.2 * s.step_steady.max(floor), "{name} block {block}: bypass step {} vs {}", s.step_off, s.step_steady);
        // the un-bypass and the switch to bypass are the same crossfade (dry ↔ wet), the un-bypass from
        // rest: a quarter of margin
        assert!(s.thump_on <= (1.25 * s.thump_off).max(thump_max), "{name} block {block}: un-bypass thump {} vs bypass {}", s.thump_on, s.thump_off);
        assert!(s.peak_on <= 1.2 * s.peak_steady, "{name} block {block}: peak {} vs {}", s.peak_on, s.peak_steady);
        assert!(s.heard_ms.is_some_and(|ms| ms <= 40.0), "{name} block {block}: heard after {:?} ms", s.heard_ms);
        worst = Some(match worst {
            None => s,
            Some(w) => Switches {
                step_on: w.step_on.max(s.step_on),
                thump_on: w.thump_on.max(s.thump_on),
                heard_ms: w.heard_ms.zip(s.heard_ms).map(|(a, b)| a.max(b)),
                peak_on: w.peak_on.max(s.peak_on),
                ..w
            },
        });
    }
    worst.unwrap()
}

/// golem's arrival of a patch in Golem Engine (golem-rack, 2027-01-01): the instance prepared on its
/// defaults (`mk(block, &[])` with no settings), ~30 ms in the chain on what the pedal before it
/// outputs on silence (pink at `floor` RMS, or a DC), then the scene's settings and bypass together,
/// then a held note (`note`, 20 ms after the scene). Returns (worst block µs over the 200 ms after the
/// scene, steady median µs, ms from the scene until `dormant`).
#[allow(clippy::too_many_arguments)]
pub fn arrival<E: Effect>(
    mk_default: &dyn Fn(usize) -> E,
    scene: &[(&str, f32)],
    note: &[f32],
    floor: f32,
    dc: f32,
    bypassed: bool,
    block: usize,
    dormant: &dyn Fn(&E) -> bool,
) -> (f64, f64, Option<f64>) {
    let pre = (0.03 * SR) as usize / block * block;
    let n = pre + note.len().min(48000);
    let noise = pink(n, floor, 31);
    let x: Vec<f32> = (0..n).map(|i| noise[i] + dc + if i >= pre + 960 { note[i - pre - 960] } else { 0.0 }).collect();
    let mut e = mk_default(block);
    let mut ev: Vec<(usize, &str, f32)> = scene.iter().map(|&(k, v)| (pre, k, v)).collect();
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
        let t = Instant::now();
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
    (worst / 1e3, steady / 1e3, dormant_at)
}

/// The arrival over golem's floors (−90, −70, −60 dBFS pink, a 1e-3 DC: silence; −40 dBFS: heard):
/// bypassed, dormant within the 10 ms crossfade (`dormant_ms` and a block of rounding); on, the worst
/// block within `slack_us` of a steady one (no second engine, no gliding knobs). Returns the worst
/// (worst µs on, steady µs, dormant ms).
pub fn assert_arrival<E: Effect>(
    name: &str,
    mk_default: &dyn Fn(usize) -> E,
    scene: &[(&str, f32)],
    note: &[f32],
    dormant: &dyn Fn(&E) -> bool,
    dormant_ms: f64,
    slack_us: f64,
) -> (f64, f64, f64) {
    let mut out: (f64, f64, f64) = (0.0, 0.0, 0.0);
    for block in [32, 96, 128] {
        let bl = block as f64 / 48.0;
        let (w, _, d) = arrival(mk_default, scene, note, 1e-2, 0.0, true, block, dormant);
        eprintln!("{name} block {block}, −40 dBFS floor, bypassed: worst {w:.1} µs, dormant after {d:?} ms");
        assert!(d.is_some_and(|ms| ms <= dormant_ms + 2.0 * bl), "{name} block {block}: dormant after {d:?} ms");
        for (floor, dc, what) in [(3e-5, 0.0, "−90 dBFS"), (3e-4, 0.0, "−70 dBFS"), (1e-3, 0.0, "−60 dBFS"), (0.0, 1e-3, "1e-3 DC")] {
            let (_, _, d) = arrival(mk_default, scene, note, floor, dc, true, block, dormant);
            eprintln!("{name} block {block}, {what}, bypassed: dormant after {d:?} ms");
            assert!(d.is_some_and(|ms| ms <= bl + 0.01), "{name} block {block}, {what}: dormant after {d:?} ms (silence: at once)");
            let (w1, s1, _) = arrival(mk_default, scene, note, floor, dc, false, block, dormant);
            eprintln!("{name} block {block}, {what}, on: worst {w1:.1} µs, steady median {s1:.1} µs");
            assert!(w1 < 3.0 * s1 + slack_us, "{name} block {block}, {what}: worst {w1} µs vs steady {s1} µs");
            out = (out.0.max(w1), out.1.max(s1), out.2.max(d.unwrap_or(0.0)));
        }
    }
    out
}

/// gfx-bench's parameter-step figure for the un-bypass (`bypass` 1 → 0 on a 1 kHz sine at 0.25, mono,
/// blocks of 512, at `sr`): the HF (4th-order high-pass at 10 kHz) in the 100 ms after the switch
/// above the steady signal's, dB re the output's peak. `mk(sr)` is a fresh effect with its settings,
/// prepared at `sr`, mono, blocks of 512. With `onset`, the same figure for the sine starting from
/// silence on the pedal on (its own onset, for comparison).
pub fn unbypass_hf<E: Effect>(mk: &dyn Fn(f32) -> E, sr: f32, onset: bool) -> f64 {
    use std::f64::consts::PI;
    let n = sr as usize;
    let half = n / 2;
    let w = 2.0 * PI * 1000.0 / sr as f64;
    let mut y: Vec<f32> = (0..n).map(|i| if onset && i < half { 0.0 } else { (0.25 * (w * i as f64).sin()) as f32 }).collect();
    let mut e = mk(sr);
    if !onset {
        e.set_param("bypass", 1.0);
        e.reset();
    }
    let (a, b) = y.split_at_mut(half);
    for c in a.chunks_mut(512) {
        e.process(&mut [c]);
    }
    if !onset {
        e.set_param("bypass", 0.0);
    }
    for c in b.chunks_mut(512) {
        e.process(&mut [c]);
    }
    let fc = 10000.0f32.min(sr * 0.4);
    let (mut f1, mut f2) = (Svf::new(), Svf::new());
    f1.set(SvfMode::HighPass, fc, 0.541_196, 0.0, sr);
    f2.set(SvfMode::HighPass, fc, 1.306_563, 0.0, sr);
    let hp: Vec<f32> = y.iter().map(|&v| f2.process(f1.process(v))).collect();
    let peak = |v: &[f32]| v.iter().map(|x| x.abs()).fold(0.0f32, f32::max) as f64;
    let after = peak(&hp[half..half + n / 10]);
    let steady = if onset { peak(&hp[n - n / 4..]) } else { peak(&hp[n / 4..half]).max(peak(&hp[n - n / 4..])) };
    let db = |v: f64| 20.0 * v.max(1e-12).log10();
    db((after - steady).max(0.0)) - db(peak(&y))
}

/// [`assert_arrival`] with the on-measure the best of up to five runs (a loaded machine's clock: a
/// preempted block reads 100 – 300 µs; gfx-glitch's precedent), the rest the same.
pub fn assert_arrival_best<E: Effect>(
    name: &str,
    mk_default: &dyn Fn(usize) -> E,
    scene: &[(&str, f32)],
    note: &[f32],
    dormant: &dyn Fn(&E) -> bool,
    dormant_ms: f64,
    slack_us: f64,
) -> (f64, f64, f64) {
    let mut out: (f64, f64, f64) = (0.0, 0.0, 0.0);
    for block in [32, 96, 128] {
        let bl = block as f64 / 48.0;
        let (w, _, d) = arrival(mk_default, scene, note, 1e-2, 0.0, true, block, dormant);
        eprintln!("{name} block {block}, −40 dBFS floor, bypassed: worst {w:.1} µs, dormant after {d:?} ms");
        assert!(d.is_some_and(|ms| ms <= dormant_ms + 2.0 * bl), "{name} block {block}: dormant after {d:?} ms");
        for (floor, dc, what) in [(3e-5, 0.0, "−90 dBFS"), (3e-4, 0.0, "−70 dBFS"), (1e-3, 0.0, "−60 dBFS"), (0.0, 1e-3, "1e-3 DC")] {
            let (_, _, d) = arrival(mk_default, scene, note, floor, dc, true, block, dormant);
            eprintln!("{name} block {block}, {what}, bypassed: dormant after {d:?} ms");
            assert!(d.is_some_and(|ms| ms <= bl + 0.01), "{name} block {block}, {what}: dormant after {d:?} ms (silence: at once)");
            let mut best = (f64::INFINITY, 0.0);
            for _ in 0..5 {
                let (w1, s1, _) = arrival(mk_default, scene, note, floor, dc, false, block, dormant);
                if w1 < best.0 {
                    best = (w1, s1);
                }
                if best.0 < 3.0 * best.1 + slack_us {
                    break;
                }
            }
            let (w1, s1) = best;
            eprintln!("{name} block {block}, {what}, on: worst {w1:.1} µs, steady median {s1:.1} µs");
            assert!(w1 < 3.0 * s1 + slack_us, "{name} block {block}, {what}: worst {w1} µs vs steady {s1} µs");
            out = (out.0.max(w1), out.1.max(s1), out.2.max(d.unwrap_or(0.0)));
        }
    }
    out
}

/// A note starting from silence through the pedal on (block 64, stereo, `x` mono on both channels):
/// (largest sample step over its first 20 ms, peak below 20 Hz over 200 ms), [`transition`]'s figures
/// at the onset. What any note after a silence does: the floor an un-bypass from rest is held to.
pub fn onset<E: Effect>(mk: &Maker<'_, E>, x: &[f32]) -> (f64, f64) {
    let t0 = 48000 / 64 * 64;
    let xs: Vec<f32> = (0..x.len()).map(|i| if i < t0 { 0.0 } else { x[i - t0] }).collect();
    let mut e = mk(64, &[]);
    let (y, _, _) = render2(&mut e, &xs, &xs, 64, &[]);
    transition(&y, t0, SR as f64)
}

/// The peak of the first 100 ms of a note from silence through the pedal on (block 64).
pub fn onset_peak<E: Effect>(mk: &Maker<'_, E>, x: &[f32]) -> f64 {
    let t0 = 48000 / 64 * 64;
    let xs: Vec<f32> = (0..x.len()).map(|i| if i < t0 { 0.0 } else { x[i - t0] }).collect();
    let mut e = mk(64, &[]);
    let (y, _, _) = render2(&mut e, &xs, &xs, 64, &[]);
    y[t0..t0 + 4800].iter().map(|v| v.abs()).fold(0.0f32, f32::max) as f64
}

/// [`assert_switches`] for a pedal whose un-bypass restarts from rest as a new note does (a generator
/// fed by detection, an analysis that recognises a note): the floors are the larger of the steady
/// signal's and a note from silence's ([`onset`], [`onset_peak`]); heard within `heard_max` ms (golem's
/// 40 ms, or the pedal's own recognition of a new note, said in its README). Returns the worst.
pub fn assert_switches_vs_onset<E: Effect>(name: &str, mk: &Maker<'_, E>, x: &[f32], heard_max: f64) -> Switches {
    let (step, thump) = onset(mk, x);
    let pk = onset_peak(mk, x);
    eprintln!("{name}: a note from silence: step {step:.4}, thump < 20 Hz {thump:.5}, peak {pk:.3}");
    let mut worst: Option<Switches> = None;
    for block in BLOCKS {
        let s = switches(mk, x, block);
        eprintln!("{name} block {block}: {s}");
        let floor = s.step_steady.max(step).max(0.02);
        assert!(s.step_on <= 1.2 * floor, "{name} block {block}: un-bypass step {} vs {floor}", s.step_on);
        assert!(s.step_off <= 1.2 * floor, "{name} block {block}: bypass step {} vs {floor}", s.step_off);
        assert!(s.thump_on <= 1.25 * s.thump_off.max(s.thump_steady).max(thump), "{name} block {block}: un-bypass thump {}", s.thump_on);
        assert!(s.peak_on <= 1.2 * s.peak_steady.max(pk), "{name} block {block}: peak {} vs {} (a note from silence {pk})", s.peak_on, s.peak_steady);
        assert!(s.heard_ms.is_some_and(|ms| ms <= heard_max), "{name} block {block}: heard after {:?} ms", s.heard_ms);
        worst = Some(match worst {
            None => s,
            Some(w) => Switches {
                step_on: w.step_on.max(s.step_on),
                thump_on: w.thump_on.max(s.thump_on),
                heard_ms: w.heard_ms.zip(s.heard_ms).map(|(a, b)| a.max(b)),
                peak_on: w.peak_on.max(s.peak_on),
                ..w
            },
        });
    }
    worst.unwrap()
}

/// The worst block (µs) of golem's arrival with no scene at all (the defaults on the floor, then the
/// note, `block`, on): the pedal's own dearest blocks on a new note, the best of three runs. An
/// arrival's slack above the steady median is at least this.
pub fn arrival_baseline<E: Effect>(mk_default: &dyn Fn(usize) -> E, note: &[f32], block: usize) -> f64 {
    (0..3).map(|_| arrival(mk_default, &[], note, 1e-3, 0.0, false, block, &|_: &E| false).0).fold(f64::INFINITY, f64::min)
}

/// Timing tests (cost, arrival, CPU) run alone: every other test of a crate holds this shared, a
/// timing test holds it exclusive, so the default parallel `cargo test` measures nothing but the
/// pedal (a mutex between timing tests alone is not enough: heavy untimed tests skew the clock too).
/// The kit's own measurements take nothing: the test that calls them holds the guard.
pub static TIMING: std::sync::RwLock<()> = std::sync::RwLock::new(());

/// A timing test's guard: no other test of the crate runs while it is held.
pub fn timing() -> std::sync::RwLockWriteGuard<'static, ()> {
    TIMING.write().unwrap_or_else(|e| e.into_inner())
}

/// Every other test's guard: runs in parallel with the others, never with a timing test.
pub fn shared() -> std::sync::RwLockReadGuard<'static, ()> {
    TIMING.read().unwrap_or_else(|e| e.into_inner())
}

/// A timing test's body, retried (up to 6 runs, 500 ms apart) when it fails: even alone, on a loaded
/// machine a block can be preempted for 0.3 – 1.3 ms; what the timing tests catch (a second engine,
/// gliding knobs, a bypass that runs) fails every run (gfx-ducker's precedent). Takes no guard: the
/// test holds [`timing`].
pub fn retried(f: impl Fn()) {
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
