// SPDX-License-Identifier: GPL-3.0-or-later
//! gfx-leveler's release gate (gfx-leveler README §3.4) on files: Raph's three rehearsal takes when
//! they exist, synthetic takes until then.
//!
//!   gfx-bench leveler <take1.wav> <take2.wav> <take3.wav> [--pauses <take1.pauses>] [--set id=v]…
//!   gfx-bench leveler --synthetic <dir> [--bleed <a.wav>]… [--bleed-db -22] [--f0 110]
//!
//! - take 1: one song, the singer moving normally; take 2: the same, moving on purpose; take 3: the
//!   bleed alone (the song without singing), 30 s or more. Mono (a stereo file's first channel), any rate.
//! - `--pauses`: take 1's pauses marked by hand, one `start end` (seconds) per line, `#` comments.
//!   Without it the rows that need them read take 3 as all pause and say so.
//! - `--synthetic <dir>` writes take1.wav, take2.wav, take3.wav and take1.pauses there (the sung test
//!   signal of `gfx_leveler::sung`, the bleed looped from the given files or the synthetic drums + bass,
//!   `--bleed-db` under the voice's sung loudness; take 2 walked ±8 dB with five −12 dB head turns) and
//!   runs the gate on them: the same code path as on real takes.
//!
//! Each take is run at the defaults and with the Loud rehearsal room preset. The gate's rows and their
//! pass marks are §3.4's; the listening row is Raph's.

use crate::wav;
use gfx_dsp::loudness::{lufs, KWeighting};
use gfx_dsp::Effect;
use gfx_leveler::{sung, Leveler};
use std::path::{Path, PathBuf};

/// The pause rows' guard after each marked pause's start (s).
pub const GUARD_S: f64 = 0.2;

/// The Loud rehearsal room preset's detection values (presets/gfx-leveler.json).
pub const LOUD_ROOM: &[(&str, f32)] = &[("boost", 9.0), ("cut", 12.0), ("window", 15.0), ("floor", -40.0), ("voicing", 35.0), ("hpf", 150.0)];

/// A run, read every control tick.
pub struct Ride {
    pub y: Vec<f32>,
    pub ride: Vec<f32>,
    pub active: Vec<bool>,
    pub tick: usize,
}

pub fn ride(x: &[f32], sr: f32, sets: &[(String, f32)]) -> Ride {
    let mut l = Leveler::new();
    l.prepare(sr, 4096, 1);
    for (k, v) in sets {
        l.set_param(k, *v);
    }
    l.reset();
    let t = l.tick_samples() as usize;
    let mut y = x.to_vec();
    let (mut r, mut a) = (Vec::new(), Vec::new());
    for c in (0..y.len()).step_by(t) {
        let e = (c + t).min(y.len());
        l.process(&mut [&mut y[c..e]]);
        r.push(l.ride_db());
        a.push(l.is_active());
    }
    Ride { y, ride: r, active: a, tick: t }
}

/// K-weighted loudness over 400 ms blocks (LUFS), BS.1770's integrated loudness with its −70 LUFS
/// absolute and −10 LU relative gates, over the samples `mask` keeps (all when None).
pub fn integrated(x: &[f32], sr: f32, mask: Option<&[bool]>) -> f64 {
    let mut k = KWeighting::new(sr);
    let w: Vec<f64> = x.iter().map(|&v| k.process(v as f64)).collect();
    let blk = (0.4 * sr) as usize;
    let mut blocks = vec![];
    for c in (0..w.len().saturating_sub(blk)).step_by(blk / 4) {
        if let Some(m) = mask {
            if !m[c..c + blk].iter().all(|&b| b) {
                continue;
            }
        }
        blocks.push(w[c..c + blk].iter().map(|v| v * v).sum::<f64>() / blk as f64);
    }
    let abs: Vec<f64> = blocks.into_iter().filter(|&z| lufs(z) > -70.0).collect();
    if abs.is_empty() {
        return -200.0;
    }
    let ungated = lufs(abs.iter().sum::<f64>() / abs.len() as f64);
    let rel: Vec<f64> = abs.into_iter().filter(|&z| lufs(z) > ungated - 10.0).collect();
    lufs(rel.iter().sum::<f64>() / rel.len().max(1) as f64)
}

/// The spread (dB, standard deviation) of the 3 s loudness over the windows that are mostly sung
/// (≥ 50 % of the window when a mask is given; else the windows within 20 dB of the loudest).
pub fn spread_3s(x: &[f32], sr: f32, sung: Option<&[bool]>) -> f64 {
    let mut k = KWeighting::new(sr);
    let w: Vec<f64> = x.iter().map(|&v| k.process(v as f64)).collect();
    let blk = (3.0 * sr) as usize;
    let mut ls = vec![];
    for c in (0..w.len().saturating_sub(blk)).step_by(blk / 2) {
        let keep = match sung {
            Some(m) => m[c..c + blk].iter().filter(|&&b| b).count() * 2 >= blk,
            None => true,
        };
        if !keep {
            continue;
        }
        // the loudness of the sung part of the window only, when known
        let (mut s, mut n) = (0.0, 0usize);
        for i in c..c + blk {
            if sung.is_none_or(|m| m[i]) {
                s += w[i] * w[i];
                n += 1;
            }
        }
        ls.push(lufs(s / n.max(1) as f64));
    }
    if sung.is_none() {
        let top = ls.iter().cloned().fold(f64::MIN, f64::max);
        ls.retain(|&l| l > top - 20.0);
    }
    let m = ls.iter().sum::<f64>() / ls.len().max(1) as f64;
    (ls.iter().map(|l| (l - m).powi(2)).sum::<f64>() / ls.len().max(1) as f64).sqrt()
}

pub fn read_mono(p: &Path) -> Result<(Vec<f32>, f32), String> {
    let a = wav::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
    Ok((a.channels.into_iter().next().unwrap_or_default(), a.sample_rate as f32))
}

/// Pause spans (s) from a `start end` file.
pub fn read_pauses(p: &Path) -> Result<Vec<(f64, f64)>, String> {
    let s = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let mut v = vec![];
    for line in s.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let mut it = line.split_whitespace().map(|t| t.parse::<f64>());
        match (it.next(), it.next()) {
            (Some(Ok(a)), Some(Ok(b))) if b > a => v.push((a, b)),
            _ => return Err(format!("{}: bad line {line:?}", p.display())),
        }
    }
    Ok(v)
}

fn pause_mask(n: usize, sr: f32, pauses: &[(f64, f64)]) -> Vec<bool> {
    let mut m = vec![false; n];
    for &(a, b) in pauses {
        let (i0, i1) = (((a * sr as f64) as usize).min(n), ((b * sr as f64) as usize).min(n));
        m[i0..i1].iter_mut().for_each(|v| *v = true);
    }
    m
}

/// One gate row: name, measured value, pass mark, pass (None = reported only).
pub struct Row {
    pub name: String,
    pub value: String,
    pub mark: String,
    pub pass: Option<bool>,
}

fn row(name: &str, value: String, mark: &str, pass: Option<bool>) -> Row {
    Row { name: name.into(), value, mark: mark.into(), pass }
}

/// The gate on three takes (§3.4), for one setting.
pub fn gate(t1: &[f32], t2: &[f32], t3: &[f32], sr: f32, pauses: Option<&[(f64, f64)]>, sets: &[(String, f32)], counted_mark: f64) -> Vec<Row> {
    let mut rows = vec![];
    let pm = pauses.map(|p| pause_mask(t1.len(), sr, p));
    // the pause rows start GUARD_S into each marked pause: the 150 ms hangover in which the ride
    // finishes its step (§2.4) and YIN's 29 ms window are the phrase's, not the pause's. The
    // prototype's pauses started later still (its voice truth fell 45 dB with a 50 ms smoother)
    let guard = pauses.map(|p| pause_mask(t1.len(), sr, &p.iter().filter(|(a, b)| b - a > GUARD_S).map(|(a, b)| (a + GUARD_S, *b)).collect::<Vec<_>>()));
    let sung1: Option<Vec<bool>> = pm.as_ref().map(|m| m.iter().map(|&p| !p).collect());
    // bleed level
    let sung_l = integrated(t1, sr, sung1.as_deref());
    let bleed_l = integrated(t3, sr, None);
    rows.push(row("Bleed level (take 3 re take 1's sung loudness)", format!("{:+.1} dB", bleed_l - sung_l), "reported: §3.1's row", None));
    let r1 = ride(t1, sr, sets);
    let at = |m: &[bool], k: usize, t: usize| m[(k * t).min(m.len() - 1)];
    // false activity and rise in pauses
    let (false_share, rise_per_min, src) = match &guard {
        Some(m) => {
            let (mut n, mut f, mut rise) = (0usize, 0usize, 0.0f64);
            for k in 0..r1.active.len() {
                if at(m, k, r1.tick) {
                    n += 1;
                    f += r1.active[k] as usize;
                    if k > 0 && at(m, k - 1, r1.tick) {
                        rise += (r1.ride[k] - r1.ride[k - 1]).max(0.0) as f64;
                    }
                }
            }
            (f as f64 / n.max(1) as f64, rise / (t1.len() as f64 / sr as f64 / 60.0), "take 1's marked pauses from 200 ms in")
        }
        None => {
            // take 3 as all pause, after take 1 has set the ride's state (the bleed follows a song)
            let r3 = ride(&[t1, t3].concat(), sr, sets);
            let k0 = t1.len() / r3.tick;
            let f = r3.active[k0..].iter().filter(|&&a| a).count();
            let rise: f64 = (k0 + 1..r3.ride.len()).map(|k| (r3.ride[k] - r3.ride[k - 1]).max(0.0) as f64).sum();
            let n = r3.active.len() - k0;
            (f as f64 / n.max(1) as f64, rise / (t1.len() as f64 / sr as f64 / 60.0), "take 3 after take 1 (no pauses file)")
        }
    };
    rows.push(row(&format!("False activity in pauses ({src})"), format!("{:.2} %", 100.0 * false_share), "≤ 1 %", Some(false_share <= 0.01)));
    rows.push(row("Gain rise in pauses, per minute of song", format!("{rise_per_min:.2} dB / min"), "≤ 1 dB / min", Some(rise_per_min <= 1.0)));
    // sung time counted, start
    if let Some(m) = &pm {
        let (mut n, mut c) = (0usize, 0usize);
        for k in 0..r1.active.len() {
            if !at(m, k, r1.tick) {
                n += 1;
                c += r1.active[k] as usize;
            }
        }
        let share = c as f64 / n.max(1) as f64;
        rows.push(row("Sung time counted", format!("{:.1} %", 100.0 * share), &format!("≥ {:.0} %", 100.0 * counted_mark), Some(share >= counted_mark)));
        let first_sung = m.iter().position(|&p| !p).unwrap_or(0) as f64 / sr as f64;
        let k0 = (first_sung * sr as f64) as usize / r1.tick;
        let first_active = r1.active[k0.min(r1.active.len())..].iter().position(|&a| a).map(|k| ((k + k0) * r1.tick) as f64 / sr as f64);
        let d = first_active.map(|t| t - first_sung);
        rows.push(row("Start: first phrase counted after", d.map_or("never".into(), |d| format!("{d:.2} s")), "≤ 1 s", Some(d.is_some_and(|d| d <= 1.0))));
    } else {
        rows.push(row("Sung time counted", "needs --pauses".into(), "≥ 50 %", None));
        rows.push(row("Start", "needs --pauses".into(), "≤ 1 s", None));
    }
    // levelling: take 2's 3 s spread
    let r2 = ride(t2, sr, sets);
    let (s_in, s_out, s1) = (spread_3s(t2, sr, None), spread_3s(&r2.y, sr, None), spread_3s(&r1.y, sr, None));
    let ok = s_out <= 0.75 * s_in && s_out <= s1 + 1.0;
    rows.push(row("Levelling (take 2, 3 s loudness spread)", format!("in {s_in:.2} → out {s_out:.2} dB ({:.2} ×); take 1 levelled {s1:.2}", s_out / s_in.max(1e-9)), "≤ 0.75 × in and ≤ take 1 + 1 dB", Some(ok)));
    rows
}

/// A smoothed random walk of ±8 dB (σ ≈ 4 dB) and five −12 dB head turns of 3 s: the prototype's
/// distance walk (proto/test2.py), deterministic. Gain in dB per sample.
pub fn walk(n: usize, sr: f32, seed: u64) -> Vec<f64> {
    let mut r = gfx_dsp::lfo::Rng::new(seed);
    let srd = sr as f64;
    let knots: Vec<f64> = (0..(n as f64 / srd / 3.0) as usize + 3).map(|_| -8.0 + 16.0 * r.next_f64()).collect();
    let mut w: Vec<f64> = (0..n)
        .map(|i| {
            let t = i as f64 / srd / 3.0;
            let (k, f) = (t as usize, t.fract());
            knots[k] + (knots[k + 1] - knots[k]) * f
        })
        .collect();
    // one-pole at 0.3 Hz, forward and back (zero phase)
    let a = (-2.0 * std::f64::consts::PI * 0.3 / srd).exp();
    for pass in 0..2 {
        let mut s = w[if pass == 0 { 0 } else { n - 1 }];
        let idx: Box<dyn Iterator<Item = usize>> = if pass == 0 { Box::new(0..n) } else { Box::new((0..n).rev()) };
        for i in idx {
            s = a * s + (1.0 - a) * w[i];
            w[i] = s;
        }
    }
    let secs = n as f64 / srd;
    for k in 0..5 {
        let s0 = secs * (0.1 + 0.18 * k as f64);
        for i in (s0 * srd) as usize..(((s0 + 3.0) * srd) as usize).min(n) {
            let t = (i as f64 / srd - s0) / 3.0;
            w[i] -= 12.0 * (std::f64::consts::PI * t).sin().max(0.0).powf(0.3);
        }
    }
    w
}

fn looped(src: &[f32], n: usize) -> Vec<f32> {
    if src.is_empty() {
        return vec![0.0; n];
    }
    (0..n).map(|i| src[i % src.len()]).collect()
}

/// Writes synthetic takes into `dir` (README §3.4's three takes, the sung test signal) and returns
/// their paths and the pauses file.
pub fn synthetic(dir: &Path, bleeds: &[PathBuf], bleed_db: f64, f0: f64) -> Result<[PathBuf; 4], String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let sr = 48000.0f32;
    let secs = 180.0;
    let voice_l = -22.0;
    let tk = sung::take(secs, f0, voice_l, sr, 21, 2.0, true);
    let n = tk.x.len();
    // the bleed: the given files (resampled by nearest sample if needed), summed, or synthetic
    let mut bleed = vec![0.0f32; n];
    if bleeds.is_empty() {
        let d = sung::drums(secs, sr, 9);
        let b = sung::bass(secs, sr);
        for i in 0..n {
            bleed[i] = d[i] + 0.7 * b[i];
        }
    } else {
        for p in bleeds {
            let (x, r) = read_mono(p)?;
            let x: Vec<f32> = if r == sr { x } else { (0..(x.len() as f64 * sr as f64 / r as f64) as usize).map(|i| x[((i as f64 * r as f64 / sr as f64) as usize).min(x.len() - 1)]).collect() };
            for (i, v) in looped(&x, n).into_iter().enumerate() {
                bleed[i] += v;
            }
        }
    }
    let bleed = sung::at_lufs(bleed, voice_l + bleed_db, sr);
    let w = walk(n, sr, 22);
    let t1: Vec<f32> = (0..n).map(|i| tk.x[i] + bleed[i]).collect();
    let t2: Vec<f32> = (0..n).map(|i| tk.x[i] * 10f64.powf(w[i] / 20.0) as f32 + bleed[i]).collect();
    let t3: Vec<f32> = bleed[..(40.0 * sr) as usize].to_vec();
    let paths = [dir.join("take1.wav"), dir.join("take2.wav"), dir.join("take3.wav"), dir.join("take1.pauses")];
    for (p, x) in paths.iter().zip([t1, t2, t3]) {
        wav::write(p, &wav::Audio { sample_rate: sr as u32, channels: vec![x] }).map_err(|e| e.to_string())?;
    }
    // pauses: from the end of each phrase to the start of the next
    let mut s = String::from("# synthetic take 1: pauses (start end, s)\n");
    let mut i = 0;
    while i < n {
        if !tk.singing[i] {
            let a = i;
            while i < n && !tk.singing[i] {
                i += 1;
            }
            s += &format!("{:.4} {:.4}\n", a as f64 / sr as f64, i as f64 / sr as f64);
        }
        i += 1;
    }
    std::fs::write(&paths[3], s).map_err(|e| e.to_string())?;
    Ok(paths)
}

/// The command line (see the module's doc).
pub fn main(args: &[String]) -> Result<bool, String> {
    let (mut files, mut pauses, mut sets, mut synth, mut bleeds, mut bleed_db, mut f0) = (vec![], None, vec![], None, vec![], -22.0, 110.0);
    let mut i = 0;
    while i < args.len() {
        let next = || args.get(i + 1).cloned().ok_or_else(|| format!("{} needs a value", args[i]));
        match args[i].as_str() {
            "--pauses" => pauses = Some(PathBuf::from(next()?)),
            "--synthetic" => synth = Some(PathBuf::from(next()?)),
            "--bleed" => bleeds.push(PathBuf::from(next()?)),
            "--bleed-db" => bleed_db = next()?.parse().map_err(|_| "bad --bleed-db")?,
            "--f0" => f0 = next()?.parse().map_err(|_| "bad --f0")?,
            "--set" => {
                let v = next()?;
                let (k, x) = v.split_once('=').ok_or("--set id=value")?;
                sets.push((k.to_string(), x.parse::<f32>().map_err(|_| "bad --set value")?));
            }
            f => {
                files.push(PathBuf::from(f));
                i += 1;
                continue;
            }
        }
        i += 2;
    }
    if let Some(dir) = synth {
        let p = synthetic(&dir, &bleeds, bleed_db, f0)?;
        files = p[..3].to_vec();
        pauses = Some(p[3].clone());
        println!("synthetic takes in {} (bleed {bleed_db:+} dB re the voice, f0 {f0} Hz)\n", dir.display());
    }
    if files.len() != 3 {
        return Err("three takes needed (take1 take2 take3), or --synthetic <dir>".into());
    }
    let (t1, sr) = read_mono(&files[0])?;
    let (t2, sr2) = read_mono(&files[1])?;
    let (t3, sr3) = read_mono(&files[2])?;
    if sr2 != sr || sr3 != sr {
        return Err("the three takes must share a sample rate".into());
    }
    let pz = match &pauses {
        Some(p) => Some(read_pauses(p)?),
        None => None,
    };
    let mut all_pass = true;
    let loud: Vec<(String, f32)> = LOUD_ROOM.iter().map(|(k, v)| (k.to_string(), *v)).collect();
    let mut default_pass = true;
    for (name, s, mark) in [("defaults", sets.clone(), 0.50), ("Loud rehearsal room", [loud, sets.clone()].concat(), 0.40)] {
        println!("## {name}\n\n| Row | Measured | Pass mark | |\n|---|---|---|---|");
        let rows = gate(&t1, &t2, &t3, sr, pz.as_deref(), &s, mark);
        let mut pass = true;
        for r in &rows {
            let tag = match r.pass {
                Some(true) => "pass",
                Some(false) => {
                    pass = false;
                    "**FAIL**"
                }
                None => "",
            };
            println!("| {} | {} | {} | {tag} |", r.name, r.value, r.mark);
        }
        println!();
        if name == "defaults" {
            default_pass = pass;
        } else if !default_pass && !pass {
            all_pass = false;
        }
    }
    println!(
        "{}",
        if default_pass {
            "Gate (measured rows): PASS at the defaults. Listening through the PA and on headphones: Raph's."
        } else if all_pass {
            "Gate: the defaults FAIL, the Loud rehearsal room preset passes: its detection values become the default preset's (§3.4)."
        } else {
            "Gate: FAIL with both settings: §3.4's remedies, in order (a voice range for YIN first)."
        }
    );
    Ok(default_pass || all_pass)
}
