// SPDX-License-Identifier: GPL-3.0-or-later
//! gfx-upright's gate 1 (gfx-upright README §2.11 and the review's "gate, tightened") on files: golem's
//! bass DIs until Raph's annotated takes exist, the same code path then.
//!
//!   gfx-bench upright <take.wav>… [--model n] [--set id=v]…
//!   gfx-bench upright --levels <di.wav>…      the K table and the piezo match (README §2.9)
//!
//! - Mono (a stereo file's first channel), any rate.
//! - A take's annotations, if present, sit beside it as `<take>.notes`: one `seconds kind` per line,
//!   kind `pick` or `legato` (a hammer-on, pull-off or landed slide), `#` comments. With them the pick
//!   and legato rows are scored; without them the runner reports what it detected and says the rows
//!   are pending.
//! - Each take runs at the defaults (or `--model` / `--set`), with Flux on and off: Flux's added
//!   re-arms are the legato events it fires that the run without it does not have within 60 ms.
//! - T60 per band: on every note held 1 s or more (pick to next pick), the output's band level (the
//!   shaper's LR8 crossovers, 10 ms maximum every 5 ms) fitted from −5 dB under its peak down to −35 dB,
//!   or to the note's end if that is 15 dB or more; the ratio to the model's target.

use crate::wav;
use gfx_dsp::crossover::{Order, Tree};
use gfx_dsp::Effect;
use gfx_upright::{control, Upright, MODELS, VOICINGS};
use std::path::{Path, PathBuf};

/// An annotated note.
#[derive(Clone, Copy, PartialEq)]
pub enum Note {
    Pick(f64),
    Legato(f64),
}

/// The events of a run (seconds).
#[derive(Default)]
pub struct Events {
    pub picks: Vec<f64>,
    pub legatos: Vec<f64>,
    /// Picks whose next 30 ms peak more than 30 dB under the phrase (a pick in a tail).
    pub picks_in_tails: usize,
    /// Each pick's next-30-ms peak re the phrase level (dB).
    pub pick_rel_db: Vec<f32>,
    pub gap_picks: u64,
    pub jump_events: u64,
    pub flux_events: u64,
    pub y: Vec<f32>,
}

fn upright(sr: f32, sets: &[(String, f32)], flux: bool) -> Upright {
    let mut e = Upright::new();
    e.prepare(sr, 4096, 1);
    for (k, v) in sets {
        e.set_param(k, *v);
    }
    e.reset();
    e.control_mut().use_flux = flux;
    e
}

/// Runs a take in 16-sample blocks, reading the event counters after each.
pub fn run(x: &[f32], sr: f32, sets: &[(String, f32)], flux: bool) -> Events {
    let mut e = upright(sr, sets, flux);
    let mut ev = Events { y: x.to_vec(), ..Default::default() };
    let (mut p0, mut l0) = (0, 0);
    let blk = 16;
    for c in (0..x.len()).step_by(blk) {
        let end = (c + blk).min(x.len());
        e.process(&mut [&mut ev.y[c..end]]);
        let ctl = e.control();
        let t = end as f64 / sr as f64;
        if ctl.picks > p0 {
            ev.picks.push(t);
            let w = (0.030 * sr) as usize;
            let pk = x[c..(c + w).min(x.len())].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            let rel = 20.0 * pk.max(1e-9).log10() - ctl.phrase_db;
            ev.pick_rel_db.push(rel);
            if rel < -30.0 {
                ev.picks_in_tails += 1;
            }
        }
        if ctl.legatos > l0 {
            ev.legatos.push(t);
        }
        p0 = ctl.picks;
        l0 = ctl.legatos;
    }
    let ctl = e.control();
    ev.gap_picks = ctl.gap_picks;
    ev.jump_events = ctl.jump_events;
    ev.flux_events = ctl.flux_events;
    ev
}

pub fn read_notes(path: &Path) -> std::io::Result<Vec<Note>> {
    let text = std::fs::read_to_string(path)?;
    let mut out = vec![];
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        let mut it = line.split_whitespace();
        let (Some(t), Some(k)) = (it.next(), it.next()) else { continue };
        let Ok(t) = t.parse::<f64>() else { continue };
        out.push(if k.starts_with('l') { Note::Legato(t) } else { Note::Pick(t) });
    }
    Ok(out)
}

fn near(ts: &[f64], t: f64, before: f64, after: f64) -> Option<f64> {
    ts.iter().copied().filter(|&e| e >= t - before && e <= t + after).map(|e| e - t).reduce(f64::min)
}

/// The output's band levels (dB, every 5 ms; 10 ms maximum).
fn band_levels(y: &[f32], sr: f32) -> [Vec<f64>; 4] {
    let mut t = Tree::new(Order::Lr8, 4);
    t.prepare(sr, 0.0);
    for (k, f) in control::XOVER.iter().enumerate() {
        t.set_freq_now(k, *f);
    }
    let step = (0.005 * sr) as usize;
    let w = (0.010 * sr) as usize;
    let mut bands: [Vec<f64>; 4] = Default::default();
    let mut b = [0.0; 4];
    let mut raw: [Vec<f64>; 4] = Default::default();
    for &v in y {
        t.process(v as f64, &mut b);
        for k in 0..4 {
            raw[k].push(b[k].abs());
        }
    }
    for k in 0..4 {
        let mut i = 0;
        while i + w <= raw[k].len() {
            let m = raw[k][i..i + w].iter().cloned().fold(0.0, f64::max);
            bands[k].push(20.0 * m.max(1e-12).log10());
            i += step;
        }
    }
    bands
}

/// T60 from a band level every 5 ms between two frames: fit from −5 dB under the peak (taken after
/// 50 ms) down to −35 dB or the end; None if the fall fitted is under 15 dB.
fn fit_t60(env: &[f64], a: usize, b: usize) -> Option<f64> {
    let a = a + 10;
    if b <= a + 20 || b > env.len() {
        return None;
    }
    let seg = &env[a..b];
    let pk_i = (0..seg.len()).max_by(|&i, &j| seg[i].total_cmp(&seg[j]))?;
    let pk = seg[pk_i];
    let (mut sx, mut sy, mut sxx, mut sxy, mut n, mut lo) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0f64);
    for (i, e) in seg.iter().enumerate().skip(pk_i) {
        let d = e - pk;
        if d < -35.0 {
            break;
        }
        if d <= -5.0 {
            let t = i as f64 * 0.005;
            sx += t;
            sy += e;
            sxx += t * t;
            sxy += t * e;
            n += 1.0;
            lo = lo.min(d);
        }
    }
    if lo > -15.0 || n < 4.0 {
        return None;
    }
    let slope = (n * sxy - sx * sy) / (n * sxx - sx * sx);
    (slope < 0.0).then(|| -60.0 / slope)
}

fn render(x: &[f32], sr: f32, sets: &[(&str, f32)]) -> Vec<f32> {
    let mut e = Upright::new();
    e.prepare(sr, 4096, 1);
    for (k, v) in sets {
        e.set_param(k, *v);
    }
    e.reset();
    let mut y = x.to_vec();
    for c in y.chunks_mut(512) {
        e.process(&mut [c]);
    }
    y
}

/// Each model's defaults re the bypass (BS.1770 integrated loudness, LU) on each DI, and the piezo
/// voice's power re the body's (dB; uncorrelated, from `piezo` 0 and 100 %).
pub fn levels(dis: &[PathBuf]) -> std::io::Result<bool> {
    let mut takes = vec![];
    for d in dis {
        let a = wav::read(d)?;
        takes.push((a.channels[0].clone(), a.sample_rate as f32));
    }
    let mut ok = true;
    println!("{:16} {}   mean   (LU re bypass)", "model", dis.iter().map(|d| format!("{:>9}", d.file_stem().unwrap_or_default().to_string_lossy())).collect::<String>());
    for (m, name) in MODELS.iter().enumerate() {
        let mut v = vec![];
        for (x, sr) in &takes {
            let y = render(x, *sr, &[("model", m as f32)]);
            v.push(crate::leveler::integrated(&y, *sr, None) - crate::leveler::integrated(x, *sr, None));
        }
        let mean = v.iter().sum::<f64>() / v.len() as f64;
        ok &= mean.abs() <= 1.0;
        println!("{name:16} {} {mean:+6.2}", v.iter().map(|d| format!("{d:+9.2}")).collect::<String>());
    }
    for m in [0usize, 1, 4] {
        let mut v = vec![];
        for (x, sr) in &takes {
            let p = |y: &[f32]| y.iter().map(|s| (*s as f64).powi(2)).sum::<f64>() / y.len() as f64;
            let b = p(&render(x, *sr, &[("model", m as f32), ("piezo", 0.0)]));
            let both = p(&render(x, *sr, &[("model", m as f32), ("piezo", 100.0)]));
            v.push(10.0 * ((2.0 * both - b).max(1e-30) / b).log10());
        }
        println!("{} piezo voice re body: {} dB", MODELS[m], v.iter().map(|d| format!("{d:+.2}")).collect::<Vec<_>>().join(" "));
    }
    Ok(ok)
}

pub fn main(args: &[String]) -> std::io::Result<bool> {
    if args.first().map(String::as_str) == Some("--levels") {
        return levels(&args[1..].iter().map(PathBuf::from).collect::<Vec<_>>());
    }
    let mut takes: Vec<PathBuf> = vec![];
    let mut sets: Vec<(String, f32)> = vec![];
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--model" if i + 1 < args.len() => {
                sets.push(("model".into(), args[i + 1].parse().unwrap_or(0.0)));
                i += 2;
            }
            "--set" if i + 1 < args.len() => {
                if let Some((k, v)) = args[i + 1].split_once('=') {
                    sets.push((k.into(), v.parse().unwrap_or(0.0)));
                }
                i += 2;
            }
            a => {
                takes.push(PathBuf::from(a));
                i += 1;
            }
        }
    }
    if takes.is_empty() {
        eprintln!("usage: gfx-bench upright <take.wav>… [--model n] [--set id=v]…");
        return Ok(false);
    }
    let model = sets.iter().rev().find(|(k, _)| k == "model").map_or(0, |(_, v)| *v as usize).min(MODELS.len() - 1);
    let target = VOICINGS[model].t60;
    println!("gfx-upright gate 1, model {} (targets T60 {:?} s)", MODELS[model], target);
    let mut all_pass = true;
    let mut scored = false;
    let mut ratios: [Vec<f64>; 4] = Default::default();
    for take in &takes {
        let a = wav::read(take)?;
        let sr = a.sample_rate as f32;
        let x = a.channels[0].clone();
        let on = run(&x, sr, &sets, true);
        let off = run(&x, sr, &sets, false);
        let dur = x.len() as f64 / sr as f64;
        let flux_added = on.legatos.iter().filter(|&&t| near(&off.legatos, t, 0.06, 0.06).is_none() && near(&off.picks, t, 0.06, 0.06).is_none()).count();
        println!("\n{} ({:.1} s, {} Hz)", take.display(), dur, a.sample_rate);
        println!("  picks {} (re-pluck detector {}), {} in tails 30 dB under the phrase", on.picks.len(), on.gap_picks, on.picks_in_tails);
        println!("  legato events {} (YIN jumps {}, Flux {}); without Flux {}; Flux's added re-arms {}", on.legatos.len(), on.jump_events, on.flux_events, off.legatos.len(), flux_added);
        // T60 per band on the held notes
        let lv = band_levels(&on.y, sr);
        let mut fits = [0usize; 4];
        for (k, &t) in on.picks.iter().enumerate() {
            let next = on.picks.get(k + 1).copied().unwrap_or(dur);
            if next - t < 1.0 {
                continue;
            }
            let (a0, b0) = ((t / 0.005) as usize, (next / 0.005) as usize);
            for bd in 0..4 {
                if let Some(t60) = fit_t60(&lv[bd], a0, b0.min(lv[bd].len())) {
                    ratios[bd].push(t60 / target[bd]);
                    fits[bd] += 1;
                }
            }
        }
        println!("  held notes fitted per band {fits:?}");
        if std::env::var_os("UPRIGHT_EVENTS").is_some() {
            let p: Vec<String> = on.picks.iter().zip(&on.pick_rel_db).map(|(t, r)| format!("{t:.3}({r:.0})")).collect();
            let l: Vec<String> = on.legatos.iter().map(|t| format!("{t:.3}")).collect();
            println!("  picks at {}\n  legatos at {}", p.join(" "), l.join(" "));
        }
        let notes_path = take.with_extension("notes");
        match read_notes(&notes_path) {
            Ok(notes) if !notes.is_empty() => {
                scored = true;
                let picks: Vec<f64> = notes.iter().filter_map(|n| if let Note::Pick(t) = n { Some(*t) } else { None }).collect();
                let legs: Vec<f64> = notes.iter().filter_map(|n| if let Note::Legato(t) = n { Some(*t) } else { None }).collect();
                let rearmed = picks.iter().filter(|&&t| near(&on.picks, t, 0.002, 0.010).is_some()).count();
                let all_notes: Vec<f64> = picks.iter().chain(legs.iter()).copied().collect();
                let false_p = on.picks.iter().filter(|&&t| near(&all_notes, t, 0.060, 0.010).is_none()).count();
                let pr = 100.0 * rearmed as f64 / picks.len().max(1) as f64;
                let fr = 100.0 * false_p as f64 / all_notes.len().max(1) as f64;
                let leg_hit = |ev: &Events| legs.iter().filter(|&&t| near(&ev.legatos, t, 0.0, 0.060).is_some() || near(&ev.picks, t, 0.0, 0.060).is_some()).count();
                let (lon, loff) = (leg_hit(&on), leg_hit(&off));
                let lr = 100.0 * lon as f64 / legs.len().max(1) as f64;
                let pass = pr >= 98.0 && fr <= 1.0 && on.picks_in_tails == 0 && (legs.is_empty() || lr >= 90.0);
                all_pass &= pass;
                println!("  picks re-armed within 10 ms {pr:.1} % (≥ 98), false picks {fr:.2} per 100 notes (≤ 1)");
                println!("  legato re-armed within 60 ms {lr:.1} % (≥ 90), {:.1} % without Flux", 100.0 * loff as f64 / legs.len().max(1) as f64);
                println!("  {}", if pass { "PASS" } else { "FAIL" });
            }
            _ => println!("  no {} : pick and legato rows pending Raph's annotated takes", notes_path.display()),
        }
    }
    println!("\nT60 / target per band (median, worst):");
    for bd in 0..4 {
        let mut r = ratios[bd].clone();
        if r.is_empty() {
            println!("  band {bd}: no held note fitted");
            continue;
        }
        r.sort_by(f64::total_cmp);
        let med = r[r.len() / 2];
        let worst = r.iter().cloned().max_by(|a, b| (a - 1.0).abs().total_cmp(&(b - 1.0).abs())).unwrap_or(1.0);
        println!("  band {bd}: {med:.2}, {worst:.2} over {} notes", r.len());
    }
    if !scored {
        println!("\npending: no take annotated; the pick, false-pick and legato rows wait for Raph's takes");
    }
    Ok(all_pass)
}
