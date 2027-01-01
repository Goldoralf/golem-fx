// SPDX-License-Identifier: GPL-3.0-or-later
//! The measurements common to every effect (README.md §4).

use crate::{fresh, render_with_key, signals};
use gfx_dsp::svf::{Svf, SvfMode};
use gfx_dsp::util::FtzGuard;
use gfx_dsp::ParamKind;
use std::time::Instant;

pub const SAMPLE_RATES: [f32; 4] = [44100.0, 48000.0, 96000.0, 192000.0];

#[derive(Clone, Debug)]
pub struct CheckResult {
    pub name: String,
    pub sample_rate: f32,
    pub pass: bool,
    pub detail: String,
}

impl CheckResult {
    fn new(name: &str, sr: f32, pass: bool, detail: String) -> Self {
        Self { name: name.to_string(), sample_rate: sr, pass, detail }
    }
}

/// Options an effect may need beyond the defaults (bounds it documents in its design).
#[derive(Clone, Debug)]
pub struct Options {
    /// High-frequency burst allowed after a parameter step, relative to the output peak (dB).
    pub click_bound_db: f32,
    /// Floor allowed after 3 s of silence (dBFS); effects adding noise on purpose raise it.
    pub silence_floor_db: f32,
    /// Seconds of silence after the burst before the floor is read (3 s; an effect that plays its
    /// input back slower holds the burst longer by design).
    pub silence_tail_s: f32,
    /// Stereo by nature: skip the L = R = mono check.
    pub stereo_by_nature: bool,
    /// Sample rates to run.
    pub sample_rates: Vec<f32>,
    /// Resonant filters (wah): the noise cross-correlation finds the resonance's group delay, not a
    /// latency. Their latency is checked by construction (no delay line; reported 0).
    pub skip_latency: bool,
    /// Parameter steps left out of the click check, as (id, value stepped to): a value that starts a
    /// self-oscillation on purpose (its onset is the effect, not a click).
    pub step_exempt: Vec<(&'static str, f32)>,
    /// Parameters the parameter-step check leaves out (a setup-only latency change, a trigger).
    pub skip_steps: Vec<&'static str>,
    /// A key (sidechain) signal, (length, sample rate) → mono key, given to every check through
    /// `Effect::process_with_key`: a keyed effect without a key may be the identity (gfx-ducker).
    pub key: Option<fn(usize, f32) -> Vec<f32>>,
    /// An effect that must keep running while bypassed (a tuner still measuring, an analysis the
    /// un-bypass needs at once): the reason. The bypass-dormant check then only asks for the input
    /// bit for bit, not for the cost.
    pub bypass_runs: Option<&'static str>,
    /// An effect whose bypass always keeps its tail (no `trails` parameter to turn it off: gfx-radio's
    /// room and squelch tails): the bypass-dormant check waits this long (s) more before the input
    /// must come back bit for bit.
    pub bypass_tail_s: f32,
}

impl Default for Options {
    fn default() -> Self {
        Self { click_bound_db: -50.0, silence_floor_db: -140.0, silence_tail_s: 3.0, stereo_by_nature: false, sample_rates: SAMPLE_RATES.to_vec(), skip_latency: false, step_exempt: Vec::new(), skip_steps: Vec::new(), key: None, bypass_runs: None, bypass_tail_s: 0.0 }
    }
}

/// The key for `n` samples, if the effect takes one.
fn key_for(opts: &Options, n: usize, sr: f32) -> Option<Vec<Vec<f32>>> {
    opts.key.map(|k| vec![k(n, sr)])
}

/// Renders with the options' key (if any).
fn run(e: &mut dyn gfx_dsp::Effect, input: &[Vec<f32>], opts: &Options, sr: f32, block: usize) -> Vec<Vec<f32>> {
    let n = input.first().map_or(0, |c| c.len());
    let key = key_for(opts, n, sr);
    render_with_key(e, input, key.as_deref(), block)
}

fn max_abs_diff(a: &[Vec<f32>], b: &[Vec<f32>]) -> f32 {
    a.iter()
        .zip(b)
        .flat_map(|(x, y)| x.iter().zip(y).map(|(p, q)| (p - q).abs()))
        .fold(0.0, f32::max)
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0f32, |m, v| m.max(v.abs()))
}

fn db(x: f32) -> f32 {
    20.0 * x.max(1e-12).log10()
}

/// 4th-order Butterworth high-pass (two SVF sections).
fn highpass4(x: &[f32], fc: f32, sr: f32) -> Vec<f32> {
    let mut a = Svf::new();
    let mut b = Svf::new();
    a.set(SvfMode::HighPass, fc, 0.541_196, 0.0, sr);
    b.set(SvfMode::HighPass, fc, 1.306_563, 0.0, sr);
    x.iter().map(|&v| b.process(a.process(v))).collect()
}

/// Latency by cross-correlation of noise in and out (an impulse would be shaped by gates and
/// envelopes): the lag of the correlation peak, over the second half of a 1 s pink-noise render.
pub fn latency(name: &str, sr: f32, opts: &Options) -> CheckResult {
    let mut e = fresh(name, sr, 1, 512);
    let n = sr as usize;
    let x = signals::pink(n, 0.1, 17);
    let y = run(e.as_mut(), std::slice::from_ref(&x), opts, sr, 512);
    let reported = e.latency();
    let from = n / 2;
    let max_lag = 4096.min(n / 4);
    let (mut best, mut best_lag) = (0.0f64, 0usize);
    for lag in 0..max_lag {
        let mut c = 0.0f64;
        for i in from..n - max_lag {
            c += x[i] as f64 * y[0][i + lag] as f64;
        }
        if c.abs() > best {
            best = c.abs();
            best_lag = lag;
        }
    }
    if best < 1e-9 {
        return CheckResult::new("latency", sr, false, "no output at default settings".into());
    }
    let pass = best_lag == reported;
    CheckResult::new("latency", sr, pass, format!("measured {best_lag} samples, reported {reported}"))
}

pub fn determinism(name: &str, sr: f32, opts: &Options) -> CheckResult {
    let x = vec![signals::pink((sr * 2.0) as usize, 0.1, 7)];
    let mut a = fresh(name, sr, 1, 512);
    let mut b = fresh(name, sr, 1, 512);
    let ya = run(a.as_mut(), &x, opts, sr, 512);
    let yb = run(b.as_mut(), &x, opts, sr, 512);
    // and after reset() of a used instance
    a.reset();
    let yc = run(a.as_mut(), &x, opts, sr, 512);
    let pass = ya == yb && ya == yc;
    CheckResult::new("determinism", sr, pass, if pass { "bit-identical (fresh ×2, after reset)".into() } else { format!("max diff {:.3e}", max_abs_diff(&ya, &yb).max(max_abs_diff(&ya, &yc))) })
}

pub fn block_size(name: &str, sr: f32, opts: &Options) -> CheckResult {
    let x = vec![signals::pink(sr as usize, 0.1, 11)];
    let mut r = fresh(name, sr, 1, 4096);
    let reference = run(r.as_mut(), &x, opts, sr, 512);
    let mut worst = 0.0f32;
    for b in [1usize, 32, 64, 4096] {
        let mut e = fresh(name, sr, 1, 4096);
        worst = worst.max(max_abs_diff(&reference, &run(e.as_mut(), &x, opts, sr, b)));
    }
    let pass = worst <= 1e-6;
    CheckResult::new("block size", sr, pass, format!("max diff {:.1} dB (blocks 1, 32, 64, 512, 4096)", db(worst)))
}

pub fn silence(name: &str, sr: f32, opts: &Options) -> CheckResult {
    let burst = (sr * 0.5) as usize;
    let tail = (sr * opts.silence_tail_s) as usize;
    let x = vec![signals::burst_then_silence(burst, tail, 0.5, 3)];
    let mut e = fresh(name, sr, 1, 512);
    // time the first and the last silent second
    let mut out = x.clone();
    let n = out[0].len();
    let key = key_for(opts, n, sr);
    let sec = sr as usize;
    let mut times = (0.0f64, 0.0f64);
    let mut start = 0;
    while start < n {
        let end = (start + 512).min(n);
        let t = Instant::now();
        match &key {
            Some(k) => e.process_with_key(&mut [&mut out[0][start..end]], Some(&[&k[0][start..end]])),
            None => e.process(&mut [&mut out[0][start..end]]),
        }
        let dt = t.elapsed().as_secs_f64();
        if start >= burst && start < burst + sec {
            times.0 += dt;
        }
        if start >= n - sec {
            times.1 += dt;
        }
        start = end;
    }
    let finite = out[0].iter().all(|v| v.is_finite());
    let floor = peak(&out[0][n - (sr * 0.5) as usize..]);
    let slow = times.1 > 3.0 * times.0.max(1e-6);
    let pass = finite && db(floor) <= opts.silence_floor_db && !slow;
    CheckResult::new(
        "silence & denormals",
        sr,
        pass,
        format!(
            "{}floor {:.0} dBFS (bound {:.0}), last second {:.1}× the first",
            if finite { "" } else { "NaN/inf! " },
            db(floor),
            opts.silence_floor_db,
            times.1 / times.0.max(1e-9)
        ),
    )
}

pub fn extremes(name: &str, sr: f32, opts: &Options) -> CheckResult {
    let params = fresh(name, sr, 1, 512).params();
    let x = vec![signals::white((sr * 0.5) as usize, 4.0, 5)];
    let mut worst = String::new();
    let mut pass = true;
    for p in params {
        for v in [p.min, p.max] {
            let mut e = fresh(name, sr, 1, 512);
            e.set_param(p.id, v);
            e.reset();
            let y = run(e.as_mut(), &x, opts, sr, 512);
            let ok = y[0].iter().all(|s| s.is_finite() && s.abs() < 1e3);
            if !ok {
                pass = false;
                worst = format!("{} = {v}: non-finite or > 1e3", p.id);
            }
        }
    }
    CheckResult::new("extreme values", sr, pass, if pass { "every parameter at min and max, input +12 dBFS: bounded".into() } else { worst })
}

pub fn param_steps(name: &str, sr: f32, opts: &Options) -> CheckResult {
    let params = fresh(name, sr, 1, 512).params();
    let n = sr as usize;
    let x = vec![signals::sine(n, 1000.0, 0.25, sr)];
    let key = key_for(opts, n, sr);
    let fc = 10000.0f32.min(sr * 0.4);
    let mut worst = (f32::MIN, String::new());
    for p in params.iter().filter(|p| !opts.skip_steps.contains(&p.id)) {
        for (from, to) in [(p.min, p.max), (p.max, p.min)] {
            if opts.step_exempt.iter().any(|&(id, v)| id == p.id && v == to) {
                continue;
            }
            let mut e = fresh(name, sr, 1, 512);
            e.set_param(p.id, from);
            e.reset();
            let mut y = x.clone();
            let half = n / 2;
            {
                let (a, b) = y[0].split_at_mut(half);
                match &key {
                    Some(k) => {
                        let (ka, kb) = k[0].split_at(half);
                        e.process_with_key(&mut [a], Some(&[ka]));
                        e.set_param(p.id, to);
                        e.process_with_key(&mut [b], Some(&[kb]));
                    }
                    None => {
                        e.process(&mut [a]);
                        e.set_param(p.id, to);
                        e.process(&mut [b]);
                    }
                }
            }
            let out_peak = peak(&y[0]);
            if out_peak < 1e-6 {
                continue;
            }
            let hp = highpass4(&y[0], fc, sr);
            // HF in the 100 ms after the step, minus what the steady signal already has
            let after = peak(&hp[half..half + n / 10]);
            let steady = peak(&hp[n / 4..half]).max(peak(&hp[n - n / 4..]));
            let excess = (after - steady).max(0.0);
            let rel = db(excess) - db(out_peak);
            let kind = match p.kind {
                ParamKind::Float => "",
                _ => " (toggle)",
            };
            if rel > worst.0 {
                worst = (rel, format!("{}{kind} {from} → {to}", p.id));
            }
        }
    }
    let pass = worst.0 <= opts.click_bound_db;
    CheckResult::new("parameter steps", sr, pass, format!("worst HF burst {:.0} dB re peak ({}), bound {:.0} dB", worst.0.max(-200.0), worst.1, opts.click_bound_db))
}

pub fn mono_stereo(name: &str, sr: f32, opts: &Options) -> CheckResult {
    if opts.stereo_by_nature {
        return CheckResult::new("mono / stereo", sr, true, "stereo by nature: skipped".into());
    }
    let x = signals::pink(sr as usize / 2, 0.1, 9);
    let mut m = fresh(name, sr, 1, 512);
    let mut s = fresh(name, sr, 2, 512);
    let ym = run(m.as_mut(), std::slice::from_ref(&x), opts, sr, 512);
    let ys = run(s.as_mut(), &[x.clone(), x], opts, sr, 512);
    let d = max_abs_diff(&[ym[0].clone(), ym[0].clone()], &ys);
    CheckResult::new("mono / stereo", sr, d <= 1e-7, format!("max diff L/R vs mono {:.1} dB", db(d)))
}

/// Bypassed (trails off, where the effect has them), an effect costs no more than playing: 1 s of
/// noise in blocks of 128, the best of two runs each. Until 0.8.3 Delay, Reverb and Shimmer cleared
/// their lines on every sample of such a bypass (16–29× real time).
pub fn bypass_cost(name: &str, sr: f32, opts: &Options) -> CheckResult {
    let has = |id: &str| fresh(name, sr, 1, 128).params().iter().any(|p| p.id == id);
    if !has("bypass") {
        return CheckResult::new("bypass cost", sr, true, "no bypass parameter: skipped".into());
    }
    let x = vec![signals::pink(sr as usize, 0.1, 17)];
    let time = |settings: &[(String, f32)]| {
        (0..2)
            .map(|_| {
                let mut e = fresh(name, sr, 1, 128);
                crate::apply_settings(e.as_mut(), settings);
                let t = Instant::now();
                let _ = run(e.as_mut(), &x, opts, sr, 128);
                t.elapsed().as_secs_f64()
            })
            .fold(f64::MAX, f64::min)
    };
    let mut off = vec![("bypass".to_string(), 1.0)];
    if has("trails") {
        off.push(("trails".to_string(), 0.0));
    }
    let (playing, bypassed) = (time(&[]), time(&off));
    // 5 µs per sample of slack: a cheap effect's two times are both noise
    let pass = bypassed <= 5.0 * playing + 5e-6 * sr as f64;
    let ns = 1e9 / sr as f64;
    CheckResult::new("bypass cost", sr, pass, format!("bypassed {:.0} ns / sample, playing {:.0}", bypassed * ns, playing * ns))
}

/// Bypassed, an effect is the input bit for bit and costs nothing (golem-rack, 2027-01-01: gfx-fuzz
/// ran its whole circuit bypassed, 0.6 – 0.9 ms of every 2 ms cycle, and took 138 ms to settle on its
/// bypass). Stereo (L ≠ R), blocks of 96: 200 ms playing, then `bypass` on (trails off where the
/// effect has them): from 30 ms after the switch on, the output is the input (delayed by the reported
/// latency) bit for bit; and 1 s bypassed costs under 2 % of 1 s playing (plus 20 ns per sample).
pub fn bypass_dormant(name: &str, sr: f32, opts: &Options) -> CheckResult {
    let probe = fresh(name, sr, 2, 96);
    let has = |id: &str| probe.params().iter().any(|p| p.id == id);
    if !has("bypass") {
        return CheckResult::new("bypass dormant", sr, true, "no bypass parameter: skipped".into());
    }
    let n = ((1.4 + opts.bypass_tail_s) * sr) as usize;
    let sw = ((0.2 * sr) as usize / 96) * 96;
    let from = sw + ((0.03 + opts.bypass_tail_s) * sr) as usize;
    let l = signals::pink(n, 0.1, 41);
    let d = signals::pink(n, 0.03, 42);
    let r: Vec<f32> = l.iter().zip(&d).map(|(a, b)| a + b).collect();
    let mut e = fresh(name, sr, 2, 96);
    let lat = e.latency();
    let key = key_for(opts, n, sr);
    let (mut a, mut b) = (l.clone(), r.clone());
    let mut t_by = 0.0;
    let mut i = 0;
    while i < n {
        if i == sw {
            e.set_param("bypass", 1.0);
            if has("trails") {
                e.set_param("trails", 0.0);
            }
        }
        let m = 96.min(n - i);
        let t = Instant::now();
        let kk: Option<Vec<&[f32]>> = key.as_ref().map(|k| k.iter().map(|c| &c[i..i + m]).collect());
        e.process_with_key(&mut [&mut a[i..i + m], &mut b[i..i + m]], kk.as_deref());
        if i >= from + 96 {
            t_by += t.elapsed().as_secs_f64();
        }
        i += m;
    }
    let same = |y: &[f32], x: &[f32]| (from.max(lat)..n).all(|k| y[k].to_bits() == x[k - lat].to_bits());
    // the first sample from which the output stays the input (for the report)
    let settled = (sw..n).rev().find(|&k| a[k].to_bits() != l[k.saturating_sub(lat)].to_bits() || b[k].to_bits() != r[k.saturating_sub(lat)].to_bits()).map_or(sw, |k| k + 1);
    let ms = (settled.saturating_sub(sw)) as f64 * 1000.0 / sr as f64;
    let transparent = same(&a, &l) && same(&b, &r);
    // playing: the same length, same blocks, not bypassed
    let mut e = fresh(name, sr, 2, 96);
    let (mut a, mut b) = (l.clone(), r.clone());
    let mut t_on = 0.0;
    let mut i = 0;
    while i < n {
        let m = 96.min(n - i);
        let t = Instant::now();
        let kk: Option<Vec<&[f32]>> = key.as_ref().map(|k| k.iter().map(|c| &c[i..i + m]).collect());
        e.process_with_key(&mut [&mut a[i..i + m], &mut b[i..i + m]], kk.as_deref());
        if i >= from + 96 {
            t_on += t.elapsed().as_secs_f64();
        }
        i += m;
    }
    let samples = (n - from - 96) as f64;
    let (ns_by, ns_on) = (t_by * 1e9 / samples, t_on * 1e9 / samples);
    let cheap = opts.bypass_runs.is_some() || ns_by <= 0.02 * ns_on + 20.0;
    let why = opts.bypass_runs.map_or(String::new(), |w| format!(" (runs bypassed: {w})"));
    CheckResult::new(
        "bypass dormant",
        sr,
        transparent && cheap,
        format!(
            "input bit for bit {} ms after the switch{}, bypassed {ns_by:.0} ns / frame vs playing {ns_on:.0}{why}",
            if transparent { format!("{ms:.1}") } else { format!("NOT ({ms:.0})") },
            if lat > 0 { format!(" (latency {lat})") } else { String::new() }
        ),
    )
}

/// CPU in ns per sample-frame (mono and stereo, blocks of 128, 10 s of noise at 48 kHz), with the
/// effect's bench key if it has one.
pub fn cpu(name: &str) -> (f64, f64) {
    let opts = crate::options(name);
    let sr = 48000.0;
    let n = (sr * 10.0) as usize;
    let x = signals::pink(n, 0.1, 13);
    // the key is made before the clock starts
    let key = key_for(&opts, n, sr);
    let mut res = [0.0f64; 2];
    for (k, ch) in [1usize, 2].into_iter().enumerate() {
        let mut e = fresh(name, sr, ch, 128);
        let input: Vec<Vec<f32>> = (0..ch).map(|_| x.clone()).collect();
        let t = Instant::now();
        let _ = render_with_key(e.as_mut(), &input, key.as_deref(), 128);
        res[k] = t.elapsed().as_secs_f64() * 1e9 / n as f64;
    }
    (res[0], res[1])
}

/// Runs every common check.
pub fn run_all(name: &str, opts: &Options) -> Vec<CheckResult> {
    let _ftz = FtzGuard::new();
    let mut v = Vec::new();
    for &sr in &opts.sample_rates {
        if opts.skip_latency {
            v.push(CheckResult::new("latency", sr, true, "resonant filter: no delay line, reported 0 (by construction)".into()));
        } else {
            v.push(latency(name, sr, opts));
        }
        v.push(determinism(name, sr, opts));
        v.push(block_size(name, sr, opts));
        v.push(silence(name, sr, opts));
        v.push(extremes(name, sr, opts));
        v.push(param_steps(name, sr, opts));
        v.push(mono_stereo(name, sr, opts));
        v.push(bypass_cost(name, sr, opts));
        v.push(bypass_dormant(name, sr, opts));
    }
    v
}
