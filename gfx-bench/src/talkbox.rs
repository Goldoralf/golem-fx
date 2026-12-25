// SPDX-License-Identifier: GPL-3.0-or-later
//! gfx-talkbox's gate (README §2.10 (a) – (f), the review's "gate, tightened") and its CPU worst case, on files.
//!
//!   gfx-bench talkbox <out-dir> [--di <dir>]      golem's guitar DIs by default (~/golem/library/di-refs/guitar)
//!
//! What it does, by gate item:
//! - (a) renders: lead, crunch, clean × q 50 / 100 / 200 % × tube 0 / 100 %, each a file: Wow swept over 2 s,
//!   Ooh-Aah-Ee swept over 2 s, then the twelve targets held 1 s each (drive 40 %).
//! - (b) a blind set: thirteen 1 s renders of a plucked A2 (110 Hz, below A3) at drive 40 %, the twelve targets
//!   and OH as Klatt's [o] (540 / 1,100 / 2,300 Hz), shuffled with a fixed seed; the key in `b-key.txt`.
//!   Raph names the vowels (pass ≥ 9 / 12, OO AH EE OH ER all named).
//! - (c) not built: no real talk box recording, so the Mouth tract is not built (Raph's decision).
//! - (d) `even` 50 / 75 / 100 % on the Wow sweep (lead), and the measured row: the eleven vowels held on lead and
//!   crunch at `even` 100 %, drive 40 %, within ±2 dB of each other (RMS after a 100 Hz high-pass).
//! - (e) detection on funk (DI) and lead, crunch after an amp (gfx-drive, gain 35): against `<di>.onsets` (hand
//!   marks: one time in seconds per line) when present, else against machine marks (a non-causal energy-rise
//!   detector, a proxy, said so); hits within −5 … +25 ms ≥ 90 %, false ≤ 5 % at `sens` 50 %, reported at
//!   25 / 75 %. And a blind reading set: Off / W / Y / D on Wow, three each, shuffled (`e-key.txt`).
//! - (f) the hose's two voicings and the radiation zero at 150 / 250 / 300 Hz on lead (Wow sweep).
//! - legibility: the harmonics under F1 per vowel for E2, E3, E4, E5 (README §2.10 hard problem 1).
//! - CPU: the worst case of README §5 (Pick source, consonant D, drive 100 %, bass_keep 120 Hz, a continuous
//!   EXP sweep), mono, at 48 / 96 / 192 kHz.

use crate::wav;
use gfx_dsp::lfo::Rng;
use gfx_dsp::vowel::{self, Target};
use gfx_dsp::Effect;
use gfx_talkbox::{Onsets, Talkbox, Voicing};
use std::path::{Path, PathBuf};
use std::time::Instant;

fn tb(sr: f32, sets: &[(&str, f32)]) -> Talkbox {
    let mut e = Talkbox::new();
    e.prepare(sr, 4096, 1);
    for &(k, v) in sets {
        e.set_param(k, v);
    }
    e.reset();
    e
}

/// Renders in 64-sample blocks, `hook(block start)` before each.
fn run(e: &mut Talkbox, x: &[f32], mut hook: impl FnMut(&mut Talkbox, usize)) -> Vec<f32> {
    let mut y = x.to_vec();
    let mut i = 0;
    while i < y.len() {
        let end = (i + 64).min(y.len());
        hook(e, i);
        e.process(&mut [&mut y[i..end]]);
        i = end;
    }
    y
}

/// A sweep of `talk` 0 → 100 → 0 over `secs` (a triangle), as a 7-bit pedal would send it.
fn sweep(secs: f64, sr: f32) -> impl FnMut(&mut Talkbox, usize) {
    let n = (secs * sr as f64) as usize;
    move |e: &mut Talkbox, i: usize| {
        let ph = (i % n) as f64 / n as f64;
        let v = if ph < 0.5 { 2.0 * ph } else { 2.0 - 2.0 * ph };
        e.set_param("talk", ((v * 127.0).round() / 127.0 * 100.0) as f32);
    }
}

/// Loudness proxy (tools/preset-levels.py's): RMS after a 100 Hz first-order high-pass, dB.
fn level_db(y: &[f32], sr: f32) -> f64 {
    let k = (-std::f64::consts::TAU * 100.0 / sr as f64).exp();
    let (mut lp, mut acc) = (0.0f64, 0.0f64);
    for &v in y {
        lp = v as f64 + (lp - v as f64) * k;
        let h = v as f64 - lp;
        acc += h * h;
    }
    10.0 * (acc / y.len().max(1) as f64).max(1e-20).log10()
}

fn mono(a: &wav::Audio) -> Vec<f32> {
    a.channels[0].clone()
}

fn write(dir: &Path, name: &str, sr: f32, y: Vec<f32>) -> std::io::Result<()> {
    wav::write(&dir.join(name), &wav::Audio { sample_rate: sr as u32, channels: vec![y] })
}

/// A plucked string (Karplus-Strong, one-pole loss) at `f0`, `secs` long.
fn pluck(f0: f64, secs: f64, sr: f32, seed: u64) -> Vec<f32> {
    let n = (secs * sr as f64) as usize;
    let p = (sr as f64 / f0).round() as usize;
    let mut r = Rng::new(seed);
    let mut buf: Vec<f64> = (0..p).map(|_| r.bipolar() as f64 * 0.5).collect();
    let mut y = Vec::with_capacity(n);
    let mut last = 0.0;
    for i in 0..n {
        let j = i % p;
        let v = buf[j];
        let nv = 0.996 * 0.5 * (v + last);
        last = v;
        buf[j] = nv;
        y.push(v as f32);
    }
    y
}

/// Machine marks: a non-causal energy-rise detector (5 ms frames; a rise of 6 dB over the minimum of the last
/// 50 ms, the local maximum of the rise within ±25 ms, 60 ms apart, above −45 dB re the file's peak frame).
fn machine_marks(x: &[f32], sr: f32) -> Vec<f64> {
    let hop = (0.005 * sr as f64) as usize;
    let e: Vec<f64> = x.chunks(hop).map(|c| 10.0 * (c.iter().map(|&v| v as f64 * v as f64).sum::<f64>() / c.len() as f64 + 1e-14).log10()).collect();
    let top = e.iter().cloned().fold(f64::MIN, f64::max);
    let rise: Vec<f64> = (0..e.len()).map(|i| e[i] - e[i.saturating_sub(10)..i.max(1)].iter().cloned().fold(f64::MAX, f64::min)).collect();
    let mut marks: Vec<f64> = Vec::new();
    for i in 1..e.len() {
        if rise[i] < 6.0 || e[i] < top - 45.0 {
            continue;
        }
        let (a, b) = (i.saturating_sub(5), (i + 5).min(e.len() - 1));
        if (a..=b).all(|j| rise[j] <= rise[i]) {
            // the onset: the first frame of the rise
            let mut k = i;
            while k > 0 && e[k - 1] < e[k] - 1.0 {
                k -= 1;
            }
            let t = (k * hop) as f64 / sr as f64;
            if marks.last().map_or(true, |&m| t - m > 0.060) {
                marks.push(t);
            }
        }
    }
    marks
}

fn read_marks(path: &Path) -> Option<Vec<f64>> {
    let s = std::fs::read_to_string(path).ok()?;
    let v: Vec<f64> = s.lines().filter_map(|l| l.split('#').next()?.split_whitespace().next()?.parse().ok()).collect();
    if v.is_empty() {
        None
    } else {
        Some(v)
    }
}

fn detect(x: &[f32], sr: f32, sens: f32) -> Vec<f64> {
    let mut o = Onsets::default();
    o.set_sens(sens);
    o.prepare(sr);
    o.reset();
    x.iter().enumerate().filter(|(_, &v)| o.next(v)).map(|(i, _)| i as f64 / sr as f64).collect()
}

/// (hits %, false %): a mark is hit by a detection −5 … +25 ms after it; a detection farther than that from every
/// mark is false (per 100 marks).
fn score(det: &[f64], marks: &[f64]) -> (f64, f64) {
    let hit = marks.iter().filter(|&&m| det.iter().any(|&d| d - m >= -0.005 && d - m <= 0.025)).count();
    let fal = det.iter().filter(|&&d| !marks.iter().any(|&m| d - m >= -0.005 && d - m <= 0.025)).count();
    (100.0 * hit as f64 / marks.len().max(1) as f64, 100.0 * fal as f64 / marks.len().max(1) as f64)
}

fn amp(x: &[f32], sr: f32) -> Vec<f32> {
    let mut d = gfx_drive::Drive::new();
    d.prepare(sr, 4096, 1);
    d.set_param("gain", 35.0);
    d.reset();
    let mut y = x.to_vec();
    for c in y.chunks_mut(512) {
        d.process(&mut [c]);
    }
    y
}

fn shuffle<T>(v: &mut [T], seed: u64) {
    let mut r = Rng::new(seed);
    for i in (1..v.len()).rev() {
        let j = (r.next_u64() % (i as u64 + 1)) as usize;
        v.swap(i, j);
    }
}

pub fn main(args: &[String]) -> std::io::Result<bool> {
    let mut out: Option<PathBuf> = None;
    let mut only: Option<String> = None;
    let mut di = PathBuf::from(std::env::var("HOME").unwrap_or_default()).join("golem/library/di-refs/guitar");
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--only" if i + 1 < args.len() => {
                only = Some(args[i + 1].clone());
                i += 2;
            }
            "--di" if i + 1 < args.len() => {
                di = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            a => {
                out = Some(PathBuf::from(a));
                i += 1;
            }
        }
    }
    let out = out.ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "usage: gfx-bench talkbox <out-dir> [--di <dir>]"))?;
    std::fs::create_dir_all(&out)?;
    let load = |name: &str| -> std::io::Result<(Vec<f32>, f32)> {
        let a = wav::read(&di.join(name))?;
        Ok((mono(&a), a.sample_rate as f32))
    };
    let mut all_pass = true;
    let want = |k: &str| only.as_deref().map_or(true, |o| o.split(',').any(|x| x == k));

    // (a)
    if want("a") {
    println!("(a) renders → {}", out.display());
    for name in ["lead", "crunch", "clean"] {
        let (x, sr) = load(&format!("{name}.wav"))?;
        let x: Vec<f32> = x.iter().cycle().take((sr * 16.0) as usize).copied().collect();
        for q in [50.0f32, 100.0, 200.0] {
            for tube in [0.0f32, 100.0] {
                let mut y = Vec::new();
                for path in [0.0f32, 2.0] {
                    let mut e = tb(sr, &[("path", path), ("q", q), ("tube", tube), ("drive", 40.0)]);
                    y.extend(run(&mut e, &x[..(sr * 2.0) as usize], sweep(2.0, sr)));
                }
                for v in 0..vowel::N_VOWELS {
                    let mut e = tb(sr, &[("path", 7.0), ("points", 2.0), ("v1", v as f32), ("v2", v as f32), ("q", q), ("tube", tube), ("drive", 40.0)]);
                    let a = (sr * (4.0 + v as f32)) as usize;
                    y.extend(run(&mut e, &x[a..a + sr as usize], |_, _| {}));
                }
                write(&out, &format!("a-{name}-q{q}-tube{tube}.wav"), sr, y)?;
            }
        }
    }

    }

    // (b)
    let sr = 48000.0;
    if want("b") {
    let note = pluck(110.0, 1.0, sr, 11);
    let mut items: Vec<(String, Option<Target>, usize)> = (0..vowel::N_VOWELS).map(|v| (vowel::VOWEL_NAMES[v].to_string(), None, v)).collect();
    let mut oh_klatt = vowel::target(0, vowel::OH);
    oh_klatt.f[0] = 540.0;
    oh_klatt.f[1] = 1100.0;
    oh_klatt.f[2] = 2300.0;
    items.push(("OH (Klatt)".into(), Some(oh_klatt), vowel::OH));
    shuffle(&mut items, 0xb10d);
    let mut key = String::from("# gate (b): the vowel of each render (README §2.10 (b))\n");
    for (k, (label, over, v)) in items.iter().enumerate() {
        let mut e = tb(sr, &[("path", 7.0), ("points", 2.0), ("v1", *v as f32), ("v2", *v as f32), ("drive", 40.0)]);
        e.set_override(*over);
        e.reset();
        write(&out, &format!("b-{:02}.wav", k + 1), sr, run(&mut e, &note, |_, _| {}))?;
        key.push_str(&format!("b-{:02}.wav {label}\n", k + 1));
    }
    std::fs::write(out.join("b-key.txt"), key)?;
    println!("(b) 13 blind renders (b-01 … b-13), key in b-key.txt: pending Raph's naming (≥ 9 / 12)");
    }
    println!("(c) not built: no real talk box recording (Throat tract only)");

    // (d)
    let (lead, srl) = load("lead.wav")?;
    if want("d") {
    for even in [50.0f32, 75.0, 100.0] {
        let mut e = tb(srl, &[("even", even), ("drive", 40.0)]);
        let x: Vec<f32> = lead.iter().cycle().take((srl * 8.0) as usize).copied().collect();
        write(&out, &format!("d-wow-even{even}.wav"), srl, run(&mut e, &x, sweep(2.0, srl)))?;
    }
    for (rl, reference) in [("design's reference (−6 dB / oct above 800 Hz)", vowel::DESIGN_REF), ("refitted (coded)", vowel::GUITAR_REF), ("−9 dB / oct", vowel::RefSpectrum { hi_hz: 800.0, hi_exp: 3.0 })] {
    println!("(d) {rl}:");
    for name in ["lead", "crunch"] {
        let (x, sr) = load(&format!("{name}.wav"))?;
        for drive in [40.0f32, 0.0] {
            let mut lv = Vec::new();
            for v in 0..vowel::CLOSED {
                let mut e = tb(sr, &[("path", 7.0), ("points", 2.0), ("v1", v as f32), ("v2", v as f32), ("even", 100.0), ("drive", drive)]);
                e.set_voicing(Voicing { reference, ..Voicing::default() });
                e.reset();
                let y = run(&mut e, &x, |_, _| {});
                lv.push(level_db(&y[(sr * 0.5) as usize..], sr));
            }
            let (lo, hi) = lv.iter().fold((f64::MAX, f64::MIN), |a, &v| (a.0.min(v), a.1.max(v)));
            let pass = hi - lo <= 4.0;
            if drive == 40.0 && reference == vowel::GUITAR_REF {
                all_pass &= pass;
            }
            let lab: Vec<String> = (0..vowel::CLOSED).map(|v| format!("{} {:+.1}", vowel::VOWEL_NAMES[v], lv[v] - lv[vowel::AH])).collect();
            println!("    {name}, even 100 %, drive {drive} %: spread {:.1} dB (±2 dB = 4 dB){} [{}]", hi - lo, if drive == 40.0 { if pass { " PASS" } else { " FAIL" } } else { "" }, lab.join(", "));
        }
    }
    }
    println!("(d) default: d-wow-even50/75/100.wav, pending Raph's choice (75 % coded)");
    }
    if want("e") {

    // (e) detection
    let mut det_pass = true;
    for (name, after_amp) in [("funk", false), ("lead", true), ("crunch", true)] {
        let (x, sr) = load(&format!("{name}.wav"))?;
        let n = ((20.0 * sr) as usize).min(x.len());
        let x = if after_amp { amp(&x[..n], sr) } else { x[..n].to_vec() };
        let (marks, kind) = match read_marks(&di.join(format!("{name}.onsets"))) {
            Some(m) => (m.into_iter().filter(|&t| t < 20.0).collect::<Vec<_>>(), "hand marks"),
            None => (machine_marks(&x, sr), "machine marks (proxy: no hand marks yet)"),
        };
        let mut row = Vec::new();
        if std::env::var_os("TALKBOX_EVENTS").is_some() {
            let f = |v: &[f64]| v.iter().map(|t| format!("{t:.3}")).collect::<Vec<_>>().join(" ");
            println!("  marks {}\n  picks {}", f(&marks), f(&detect(&x, sr, 50.0)));
        }
        for sens in [25.0f32, 50.0, 75.0] {
            let (h, f) = score(&detect(&x, sr, sens), &marks);
            if sens == 50.0 {
                det_pass &= h >= 90.0 && f <= 5.0;
            }
            row.push(format!("sens {sens}: hits {h:.0} %, false {f:.0} %"));
        }
        println!("(e) {name}{}: {} marks, {kind}; {}", if after_amp { " after an amp" } else { " (DI)" }, marks.len(), row.join("; "));
    }
    println!("(e) detection at sens 50 %: {}", if det_pass { "PASS (on the marks above)" } else { "FAIL" });
    all_pass &= det_pass;
    let (funk, srf) = load("funk.wav")?;
    let seg = &funk[..((6.0 * srf) as usize).min(funk.len())];
    let mut set: Vec<(usize, &str)> = [(0usize, "Off"), (1, "W"), (2, "Y"), (6, "D")].iter().flat_map(|&c| std::iter::repeat(c).take(3)).collect();
    shuffle(&mut set, 0xe5e5);
    let mut key = String::from("# gate (e): the consonant of each render (Wow, talk 70 %, drive 40 %)\n");
    for (k, (c, label)) in set.iter().enumerate() {
        let mut e = tb(srf, &[("consonant", *c as f32), ("talk", 70.0), ("drive", 40.0)]);
        write(&out, &format!("e-{:02}.wav", k + 1), srf, run(&mut e, seg, |_, _| {}))?;
        key.push_str(&format!("e-{:02}.wav {label}\n", k + 1));
    }
    std::fs::write(out.join("e-key.txt"), key)?;
    println!("(e) reading: 12 blind renders (e-01 … e-12), key in e-key.txt: pending Raph (W, Y from Off 5 / 6; D 4 / 6)");
    }
    if want("f") {

    // (f)
    let x: Vec<f32> = lead.iter().cycle().take((srl * 4.0) as usize).copied().collect();
    for (label, v) in [
        ("hose-written", Voicing::default()),
        ("hose-physical", Voicing { physical_hose: true, ..Voicing::default() }),
        ("rad150", Voicing { rad_zero_hz: 150.0, ..Voicing::default() }),
        ("rad300", Voicing { rad_zero_hz: 300.0, ..Voicing::default() }),
    ] {
        let mut e = tb(srl, &[("drive", 40.0)]);
        e.set_voicing(v);
        e.reset();
        write(&out, &format!("f-{label}.wav"), srl, run(&mut e, &x, sweep(2.0, srl)))?;
    }
    println!("(f) f-hose-written / f-hose-physical / f-rad150 / f-rad300 (250 Hz = hose-written): pending Raph's ears");

    }

    // legibility
    println!("legibility (harmonics under F1, men's set):");
    for (nn, f0) in [("E2", 82.41f64), ("E3", 164.8), ("E4", 329.6), ("E5", 659.3)] {
        let row: Vec<String> = (0..vowel::CLOSED).map(|v| format!("{} {}", vowel::VOWEL_NAMES[v], (vowel::F123[0][v][0] as f64 / f0).floor())).collect();
        println!("  {nn}: {}", row.join(", "));
    }

    // CPU worst case
    for sr in [48000.0f32, 96000.0, 192000.0] {
        let x = pluck(110.0, 10.0, sr, 3);
        let mut best = f64::MAX;
        for _ in 0..3 {
            let mut e = tb(sr, &[("source", 3.0), ("consonant", 6.0), ("drive", 100.0), ("bass_keep", 120.0)]);
            let t = Instant::now();
            let _ = run(&mut e, &x, sweep(0.5, sr));
            best = best.min(t.elapsed().as_secs_f64() * 1e9 / x.len() as f64);
        }
        println!("CPU worst case at {sr} Hz: {best:.0} ns / sample mono (bound 1,000 at 48 kHz)");
        if sr == 48000.0 {
            all_pass &= best <= 1000.0;
        }
    }
    Ok(all_pass)
}
