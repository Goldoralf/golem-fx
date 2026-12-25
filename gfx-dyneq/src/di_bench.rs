// SPDX-License-Identifier: GPL-3.0-or-later
//! §5 "Preset readings" on golem's DIs (`--ignored`): for every bass and guitar factory preset, each
//! active band's reading p5 / p50 / p95 over the active ticks (input full band above −50 dBFS), the share
//! of active time it moves by more than 0.5 dB, and its largest move. A preset fails when a band never
//! moves, moves more than 60 % of the time, or never reaches half the figure its `desc` states ("up to
//! N dB", in band order; else the band's range). Voice and keys presets: no take, reported as unverified.
//!
//! The files come from `GFX_DYNEQ_DI` (a folder): bass `finger.wav`, `pick.wav`, `sustain.wav` (golem's
//! bass DIs as WAV); guitar `<take>.wav` (golem's DI) and `<take>-amp.wav` (after an amp and a cab:
//! gfx-dist + gfx-cab for crunch, high-gain, djent; gfx-cab alone for clean, funk), the raw DI being the
//! key of a Key Band preset. README "As coded" gives the commands.

use super::*;
use std::path::{Path, PathBuf};

/// Minimal WAV reader (gfx-organ's sieve bench): PCM 16 / 24 / 32 and float 32, mixed to mono.
fn read_wav(path: &Path) -> Option<(Vec<f32>, f32)> {
    let data = std::fs::read(path).ok()?;
    if data.len() < 12 || &data[0..4] != b"RIFF" || &data[8..12] != b"WAVE" {
        return None;
    }
    let mut pos = 12;
    let (mut fmt, mut ch, mut rate, mut bits) = (0u16, 0u16, 0u32, 0u16);
    let mut body: Option<&[u8]> = None;
    while pos + 8 <= data.len() {
        let id = &data[pos..pos + 4];
        let size = u32::from_le_bytes(data[pos + 4..pos + 8].try_into().ok()?) as usize;
        let b = &data[pos + 8..(pos + 8 + size).min(data.len())];
        if id == b"fmt " {
            fmt = u16::from_le_bytes([b[0], b[1]]);
            ch = u16::from_le_bytes([b[2], b[3]]);
            rate = u32::from_le_bytes([b[4], b[5], b[6], b[7]]);
            bits = u16::from_le_bytes([b[14], b[15]]);
            if fmt == 0xFFFE && b.len() >= 26 {
                fmt = u16::from_le_bytes([b[24], b[25]]);
            }
        } else if id == b"data" {
            body = Some(b);
        }
        pos += 8 + size + (size & 1);
    }
    let body = body?;
    let ch = ch.max(1) as usize;
    let bps = (bits / 8) as usize;
    let frames = body.len() / (bps * ch);
    let mut out = Vec::with_capacity(frames);
    for f in 0..frames {
        let mut acc = 0.0f32;
        for c in 0..ch {
            let o = (f * ch + c) * bps;
            let s = &body[o..o + bps];
            acc += match (fmt, bits) {
                (3, 32) => f32::from_le_bytes([s[0], s[1], s[2], s[3]]),
                (_, 16) => i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.0,
                (_, 24) => ((((s[2] as i32) << 24) | ((s[1] as i32) << 16) | ((s[0] as i32) << 8)) >> 8) as f32 / 8_388_608.0,
                (_, 32) => i32::from_le_bytes([s[0], s[1], s[2], s[3]]) as f32 / 2_147_483_648.0,
                _ => return None,
            };
        }
        out.push(acc / ch as f32);
    }
    Some((out, rate as f32))
}

fn dir() -> Option<PathBuf> {
    std::env::var("GFX_DYNEQ_DI").ok().map(PathBuf::from)
}

/// A preset's values as (id, plain value): enums by label.
fn preset_values(params: &serde_json::Map<String, serde_json::Value>) -> Vec<(String, f32)> {
    params
        .iter()
        .map(|(k, v)| {
            let x = match v {
                serde_json::Value::String(s) => {
                    let lists: [&[&str]; 5] = [&SHAPES, &MODES, &SOURCES, &DETECTS, &AUDITIONS];
                    let suffix = k.rsplit('_').next().unwrap_or("");
                    let list: &[&str] = match (k.as_str(), suffix) {
                        ("detect", _) => lists[3],
                        ("audition", _) => lists[4],
                        (_, "shape") => lists[0],
                        (_, "mode") => lists[1],
                        (_, "sc") => lists[2],
                        _ => panic!("enum {k}"),
                    };
                    list.iter().position(|o| o == s).unwrap_or_else(|| panic!("{k} = {s}")) as f32
                }
                serde_json::Value::Bool(b) => *b as u8 as f32,
                n => n.as_f64().unwrap() as f32,
            };
            (k.clone(), x)
        })
        .collect()
}

/// The "up to N dB" figures of a `desc`, in order.
fn stated(desc: &str) -> Vec<f64> {
    let mut out = Vec::new();
    let mut rest = desc;
    while let Some(i) = rest.find("up to ") {
        rest = &rest[i + 6..];
        let num: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
        if let Ok(v) = num.parse::<f64>() {
            out.push(v);
        }
    }
    out
}

fn pct(v: &mut [f64], q: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[((v.len() - 1) as f64 * q).round() as usize]
}

/// Per band: readings, moves (dB) over the active ticks of one file.
fn read_preset(set: &[(String, f32)], x: &[f32], key: Option<&[f32]>, sr: f32) -> [(Vec<f64>, Vec<f64>); BANDS] {
    let mut m = DynEq::new();
    m.prepare(sr, 512, 1);
    for (k, v) in set {
        m.set_param(k, *v);
    }
    m.reset();
    let t = m.tick_samples();
    let mut out: [(Vec<f64>, Vec<f64>); BANDS] = Default::default();
    let mut y = x.to_vec();
    for (k, chunk) in y.chunks_mut(t).enumerate() {
        let len = chunk.len();
        match key {
            Some(kk) => m.process_with_key(&mut [chunk], Some(&[&kk[k * t..k * t + len]])),
            None => m.process(&mut [chunk]),
        }
        let active = if key.is_some() { true } else { m.full_db(0) > -50.0 };
        if active {
            for (b, o) in out.iter_mut().enumerate() {
                o.0.push(m.level_db(b, 0));
                o.1.push(m.dyn_db(b, 0));
            }
        }
    }
    out
}

#[test]
#[ignore]
fn preset_readings() {
    let Some(d) = dir() else {
        eprintln!("GFX_DYNEQ_DI not set: skipped");
        return;
    };
    let file: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../presets/gfx-dyneq.json")).unwrap()).unwrap();
    let mut failures = Vec::new();
    for p in file["presets"].as_array().unwrap() {
        let id = p["id"].as_str().unwrap();
        let inst = p["inst"].as_str().unwrap();
        let desc = p["desc"].as_str().unwrap();
        let params = p["params"].as_object().unwrap();
        let set = preset_values(params);
        let get = |k: &str| set.iter().find(|(i, _)| i == k).map(|(_, v)| *v).unwrap_or_else(|| PARAMS.iter().find(|q| q.id == k).unwrap().default);
        // the takes for this preset: (label, main, key)
        let keyed = (0..BANDS).any(|b| get(&format!("b{}_sc", b + 1)) as usize >= SRC_KEY_BAND);
        let takes: Vec<(&str, String, Option<String>)> = match (inst, p["gain"].as_str().unwrap()) {
            ("bass", _) => ["finger", "pick", "sustain"].iter().map(|t| (*t, format!("{t}.wav"), None)).collect(),
            ("guitar", "high") => ["crunch", "high-gain", "djent"].iter().map(|t| (*t, format!("{t}-amp.wav"), keyed.then(|| format!("{t}.wav")))).collect(),
            ("guitar", _) if id.starts_with("acoustic") => ["clean", "funk"].iter().map(|t| (*t, format!("{t}.wav"), None)).collect(),
            ("guitar", _) => ["clean", "funk"].iter().map(|t| (*t, format!("{t}-amp.wav"), None)).collect(),
            _ => {
                eprintln!("{id} ({inst}): unverified, no {inst} take");
                continue;
            }
        };
        let active: Vec<usize> = (0..BANDS).filter(|&b| get(&format!("b{}_shape", b + 1)) as usize != OFF && get(&format!("b{}_range", b + 1)) > 0.0).collect();
        let figures = stated(desc);
        let mut acc: Vec<(Vec<f64>, Vec<f64>)> = vec![Default::default(); BANDS];
        for (_, main, key) in &takes {
            let (x, sr) = read_wav(&d.join(main)).unwrap_or_else(|| panic!("{} missing", d.join(main).display()));
            let k = key.as_ref().map(|k| read_wav(&d.join(k)).unwrap().0);
            let r = read_preset(&set, &x, k.as_deref(), sr);
            for b in 0..BANDS {
                acc[b].0.extend_from_slice(&r[b].0);
                acc[b].1.extend_from_slice(&r[b].1);
            }
        }
        for (j, &b) in active.iter().enumerate() {
            let (lv, g) = &mut acc[b];
            let moving = g.iter().filter(|v| v.abs() > 0.5).count() as f64 / g.len().max(1) as f64;
            let largest = g.iter().fold(0.0f64, |m, v| m.max(v.abs()));
            let want = if figures.len() == active.len() { figures[j] } else { get(&format!("b{}_range", b + 1)) as f64 };
            let (p5, p50, p75, p95, top) = (pct(lv, 0.05), pct(lv, 0.5), pct(lv, 0.75), pct(lv, 0.95), pct(lv, 1.0));
            let ok = largest > 0.5 && moving <= 0.6 && largest >= 0.5 * want;
            eprintln!(
                "{id} b{}: reading p5 / p50 / p75 / p95 / top {p5:.1} / {p50:.1} / {p75:.1} / {p95:.1} / {top:.1} dB, moves > 0.5 dB {:.0} % of the time, largest {largest:.1} dB (desc {want} dB){}",
                b + 1,
                moving * 100.0,
                if ok { "" } else { "  FAIL" }
            );
            if !ok {
                failures.push(format!("{id} b{}", b + 1));
            }
        }
    }
    assert!(failures.is_empty(), "presets failing their readings: {failures:?}");
}
