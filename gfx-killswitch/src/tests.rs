// SPDX-License-Identifier: GPL-3.0-or-later
//! The kill switch's own bench suite (README.md §6).

use super::*;

const SR: f32 = 48000.0;

/// The timing tests (cost, arrival) run one at a time: in parallel they measure each other.
static TIMING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// A timing test under [`TIMING`], retried (up to 4 runs, 200 ms apart) when it fails: beside the
/// crate's other tests, on a loaded machine, a block can be preempted for milliseconds; what the
/// timing tests catch (a second engine, gliding knobs, a bypass that runs) fails every run.
fn timed(f: impl Fn()) {
    let _t = TIMING.lock().unwrap_or_else(|e| e.into_inner());
    for k in 0..4 {
        let last = k == 3;
        if last {
            f();
            return;
        }
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(&f)).is_ok() {
            return;
        }
        eprintln!("timing test failed (run {}): again", k + 1);
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
}

fn ks(s: Settings, tempo: f64) -> Killswitch {
    let mut k = Killswitch::new();
    k.prepare(SR, 4800, 1);
    k.set(s);
    k.set_transport(TransportInfo { tempo: Some(tempo), pos_beats: None, playing: false });
    k.reset();
    k
}

/// The gain the switch applies: a constant input of 1.
fn gains(k: &mut Killswitch, n: usize) -> Vec<f32> {
    let mut y = vec![1.0f32; n];
    for c in y.chunks_mut(128) {
        k.process(&mut [c]);
    }
    y
}

#[test]
fn edges_reach_their_target_even_when_short() {
    // 1/32 at 200 BPM is a 9.4 ms step; smooth 20 ms would never arrive with a slew limit
    let mut k = ks(Settings::default().with(p::SYNC, 6.0).with(p::SMOOTH, 20.0).with(p::DEPTH, 100.0), 200.0);
    let g = gains(&mut k, 96000);
    let step = (0.125 * 60.0 / 200.0 * SR as f64) as usize;
    for s in 2..40 {
        let seg = &g[s * step..(s + 1) * step];
        let (lo, hi) = seg.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
        assert!(hi > 0.999 && lo < 0.001, "step {s}: {lo} … {hi}");
    }
}

#[test]
fn smooth_zero_is_a_hard_cut() {
    let mut k = ks(Settings::default().with(p::SMOOTH, 0.0), 120.0);
    let g = gains(&mut k, 24000);
    let edges = g.windows(2).filter(|w| (w[1] - w[0]).abs() > 0.99).count();
    let partial = g.iter().filter(|v| **v > 0.01 && **v < 0.99).count();
    // four 1/16 steps in 0.5 s at 120 BPM: an opening and a closing each (the first opening is the start)
    assert!(edges >= 7 && partial == 0, "{edges} hard edges, {partial} in-between samples");
}

#[test]
fn beat_sync_puts_step_one_on_the_downbeat() {
    // the host plays from bar 3.2 (beat 9) at 120 BPM: 1/16 steps, pattern = step 1 only
    let mut k = ks(Settings::default().with(p::TRIGGER, 2.0).with(p::SYNC, 4.0).with(p::PATTERN, 1.0).with(p::SMOOTH, 0.0).with(p::LENGTH, 50.0), 120.0);
    let spb = 24000.0;
    let mut y = vec![1.0f32; 4 * 24000];
    let mut pos = 9.0f64;
    for c in y.chunks_mut(128) {
        k.set_transport(TransportInfo { tempo: Some(120.0), pos_beats: Some(pos), playing: true });
        k.process(&mut [c]);
        pos += c.len() as f64 / spb;
    }
    // the open steps start every bar of 16 sixteenths... with a 16-step pattern, every 4 beats (bar 4 = beat 12)
    let first_open = y.iter().position(|v| *v > 0.5).unwrap();
    assert_eq!(first_open, (3.0 * spb) as usize, "step 1 opens on beat 12");
}

#[test]
fn swing_lengthens_the_first_of_each_pair() {
    let mut k = ks(Settings::default().with(p::SWING, 30.0).with(p::SMOOTH, 0.0).with(p::LENGTH, 50.0).with(p::SYNC, 2.0), 120.0);
    let g = gains(&mut k, 48000 * 2);
    let rises: Vec<usize> = g.windows(2).enumerate().filter(|(_, w)| w[0] < 0.5 && w[1] >= 0.5).map(|(i, _)| i + 1).collect();
    let t = 12000.0; // an eighth at 120 BPM
    let (a, b) = ((rises[1] - rises[0]) as f64, (rises[2] - rises[1]) as f64);
    assert!((a / t - 1.3).abs() < 0.01 && (b / t - 0.7).abs() < 0.01 || (a / t - 0.7).abs() < 0.01 && (b / t - 1.3).abs() < 0.01, "{a} {b}");
}

#[test]
fn engage_restarts_and_kill_crossfades() {
    let mut k = ks(Settings::default().with(p::BYPASS, 1.0), 120.0);
    gains(&mut k, 7000);
    k.set(k.settings().with(p::BYPASS, 0.0));
    let g = gains(&mut k, 2000);
    // just engaged: step 1 is open (after the 5 ms engage fade)
    assert!(g[480..1000].iter().all(|v| *v > 0.99));
    k.set(k.settings().with(p::KILL, 1.0));
    let g = gains(&mut k, 480);
    let steps = g.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    assert!(g[470] < 1e-3 && steps < 0.1, "kill: last {}, biggest step {steps}", g[470]);
}

/// The 20 factory presets (presets/gfx-killswitch.json, enums as indices) plus extra settings that reach
/// the clock's other paths: offset, swing with width, every tremolo shape, a sparse accent pattern.
const PRESETS: [&[(usize, f32)]; 26] = [
    &[(p::DEPTH, 100.0), (p::LENGTH, 50.0), (p::SYNC, 4.0), (p::TRIGGER, 0.0), (p::SMOOTH, 1.0), (p::SHAPE, 0.0), (p::PATTERN, 65535.0), (p::STEPS, 16.0), (p::ACCENT, 0.0), (p::SWING, 0.0)],
    &[(p::DEPTH, 0.0), (p::LENGTH, 95.0), (p::SYNC, 4.0), (p::TRIGGER, 0.0), (p::SMOOTH, 0.3), (p::SHAPE, 0.0), (p::KILL, 0.0)],
    &[(p::DEPTH, 100.0), (p::LENGTH, 50.0), (p::SYNC, 0.0), (p::RATE, 16.0), (p::TRIGGER, 0.0), (p::SMOOTH, 0.0), (p::SHAPE, 0.0)],
    &[(p::DEPTH, 100.0), (p::LENGTH, 40.0), (p::SYNC, 0.0), (p::RATE, 14.0), (p::TRIGGER, 0.0), (p::SMOOTH, 0.5), (p::SHAPE, 0.0)],
    &[(p::DEPTH, 100.0), (p::LENGTH, 45.0), (p::SYNC, 4.0), (p::TRIGGER, 2.0), (p::SMOOTH, 0.3), (p::SHAPE, 0.0), (p::PATTERN, 65535.0), (p::STEPS, 16.0)],
    &[(p::DEPTH, 100.0), (p::LENGTH, 45.0), (p::SYNC, 4.0), (p::TRIGGER, 0.0), (p::SMOOTH, 0.3), (p::SHAPE, 0.0)],
    &[(p::DEPTH, 100.0), (p::LENGTH, 50.0), (p::SYNC, 5.0), (p::TRIGGER, 1.0), (p::SENS, 50.0), (p::SMOOTH, 0.5), (p::SHAPE, 0.0)],
    &[(p::DEPTH, 100.0), (p::LENGTH, 70.0), (p::SYNC, 4.0), (p::TRIGGER, 2.0), (p::SMOOTH, 3.0), (p::SHAPE, 0.0), (p::PATTERN, 28077.0), (p::STEPS, 16.0), (p::ACCENT, 0.0), (p::SWING, 0.0)],
    &[(p::DEPTH, 70.0), (p::LENGTH, 95.0), (p::SYNC, 1.0), (p::TRIGGER, 2.0), (p::SMOOTH, 2.0), (p::SHAPE, 3.0), (p::PATTERN, 65535.0), (p::STEPS, 16.0)],
    &[(p::DEPTH, 70.0), (p::LENGTH, 55.0), (p::SYNC, 4.0), (p::TRIGGER, 2.0), (p::SMOOTH, 2.0), (p::SHAPE, 0.0), (p::PATTERN, 65535.0), (p::STEPS, 16.0), (p::ACCENT, 4369.0)],
    &[(p::DEPTH, 100.0), (p::LENGTH, 60.0), (p::SYNC, 2.0), (p::TRIGGER, 2.0), (p::SMOOTH, 3.0), (p::SHAPE, 0.0), (p::SWING, 30.0), (p::PATTERN, 65535.0), (p::STEPS, 16.0)],
    &[(p::DEPTH, 60.0), (p::LENGTH, 50.0), (p::SYNC, 2.0), (p::TRIGGER, 2.0), (p::SMOOTH, 1.0), (p::SHAPE, 1.0), (p::PATTERN, 65535.0), (p::STEPS, 16.0)],
    &[(p::DEPTH, 100.0), (p::LENGTH, 95.0), (p::SYNC, 1.0), (p::TRIGGER, 0.0), (p::SMOOTH, 1.0), (p::SHAPE, 3.0), (p::PATTERN, 65535.0), (p::STEPS, 16.0)],
    &[(p::DEPTH, 100.0), (p::LENGTH, 80.0), (p::SYNC, 4.0), (p::TRIGGER, 2.0), (p::SMOOTH, 0.2), (p::SHAPE, 0.0), (p::PATTERN, 10661.0), (p::STEPS, 16.0)],
    &[(p::DEPTH, 100.0), (p::LENGTH, 60.0), (p::SYNC, 5.0), (p::TRIGGER, 2.0), (p::SMOOTH, 1.0), (p::SHAPE, 0.0), (p::PATTERN, 18761.0), (p::STEPS, 12.0)],
    &[(p::DEPTH, 100.0), (p::LENGTH, 60.0), (p::SYNC, 2.0), (p::TRIGGER, 0.0), (p::SMOOTH, 2.0), (p::SHAPE, 0.0)],
    &[(p::DEPTH, 70.0), (p::LENGTH, 60.0), (p::SYNC, 2.0), (p::TRIGGER, 0.0), (p::SMOOTH, 3.0), (p::SHAPE, 0.0)],
    &[(p::DEPTH, 100.0), (p::LENGTH, 45.0), (p::SYNC, 4.0), (p::TRIGGER, 1.0), (p::SENS, 40.0), (p::SMOOTH, 2.0), (p::SHAPE, 0.0)],
    &[(p::DEPTH, 100.0), (p::LENGTH, 50.0), (p::SYNC, 6.0), (p::TRIGGER, 2.0), (p::SMOOTH, 0.5), (p::SHAPE, 0.0), (p::PATTERN, 65535.0), (p::STEPS, 16.0)],
    &[(p::DEPTH, 100.0), (p::LENGTH, 50.0), (p::SYNC, 3.0), (p::TRIGGER, 2.0), (p::SMOOTH, 2.0), (p::SHAPE, 0.0), (p::WIDTH, 100.0)],
    // beyond the presets
    &[(p::SYNC, 4.0), (p::TRIGGER, 2.0), (p::OFFSET, 30.0), (p::SWING, 45.0), (p::WIDTH, 60.0), (p::PATTERN, 0x5a5a as f32), (p::STEPS, 11.0)],
    &[(p::SYNC, 0.0), (p::RATE, 9.0), (p::TRIGGER, 1.0), (p::SENS, 80.0), (p::OFFSET, 55.0), (p::SWING, 20.0), (p::WIDTH, 30.0)],
    &[(p::SYNC, 3.0), (p::TRIGGER, 2.0), (p::SHAPE, 2.0), (p::SWING, 75.0), (p::STEPS, 5.0), (p::PATTERN, 0b10110 as f32)],
    &[(p::SYNC, 2.0), (p::TRIGGER, 0.0), (p::SHAPE, 4.0), (p::DEPTH, 40.0), (p::WIDTH, 100.0)],
    &[(p::SYNC, 6.0), (p::TRIGGER, 1.0), (p::SHAPE, 1.0), (p::OFFSET, 10.0), (p::STEPS, 3.0)],
    &[(p::SYNC, 5.0), (p::TRIGGER, 2.0), (p::ACCENT, 0x8421 as f32), (p::DEPTH, 85.0), (p::SMOOTH, 20.0), (p::LENGTH, 5.0), (p::SWING, 10.0)],
];

/// gfx-killswitch moved onto gfx-dsp `stepclock` (gfx-arp, 2026-12-25): every preset and the extra settings,
/// mono and stereo, 44.1 – 192 kHz, transport playing (from bar 3.2, with a loop back) and stopped, with
/// mid-render changes of offset, swing and steps, a restart and an engage, render bit for bit as before
/// (FNV-1a of the f32 bits). The reference hash was taken on the code before the move; it is checked
/// with the dormant bypass off (`never_dormant`, the switch as it was).
#[test]
fn renders_are_bit_identical_to_before_the_stepclock_move() {
    // heavy: not beside a timing test
    let _t = TIMING.lock().unwrap_or_else(|e| e.into_inner());
    assert_eq!(render_hash(true), 1421358152776681120, "reference hash (taken before the move)");
}

/// The same renders with the dormant bypass (2027-01-01): they move only where the engage at block 34
/// follows a bypass that settled (44.1 and 48 kHz: 386 samples bypassed, the 5 ms fade is 220 – 240),
/// whose wake starts the pick detector from rest instead of where it was left running while bypassed.
/// Everything before the wake is checked bit for bit in `dormant::renders_move_only_after_a_dormant_wake`.
#[test]
fn renders_with_the_dormant_bypass() {
    let _t = TIMING.lock().unwrap_or_else(|e| e.into_inner());
    assert_eq!(render_hash(false), 3784029785411092977, "dormant bypass hash");
}

fn render_hash(never_dormant: bool) -> u64 {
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
        let n = (sr * 1.6) as usize;
        // plucks: decaying noise bursts every 0.27 s, so the pick detector fires
        let mut seed = 0x1234_5678u32;
        let mut x = vec![0.0f32; n];
        for (i, v) in x.iter_mut().enumerate() {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let t = (i as f32 / sr) % 0.27;
            *v = (seed as f32 / u32::MAX as f32 - 0.5) * 0.8 * (-t * 18.0).exp() + 0.2 * (i as f32 * 0.03).sin();
        }
        for (pi, ps) in PRESETS.iter().enumerate() {
            for playing in [false, true] {
                for nch in [1usize, 2] {
                    let mut s = Settings::default();
                    for &(i, v) in ps.iter() {
                        s = s.with(i, v);
                    }
                    let mut k = Killswitch::new();
                    k.never_dormant = never_dormant;
                    k.prepare(sr, 512, nch);
                    k.set(s);
                    k.set_transport(TransportInfo { tempo: Some(132.0), pos_beats: if playing { Some(9.0) } else { None }, playing });
                    k.reset();
                    let mut l = x.clone();
                    let mut r: Vec<f32> = x.iter().map(|v| -0.7 * v).collect();
                    let spb = sr as f64 * 60.0 / 132.0;
                    let mut pos = 9.0f64;
                    let mut start = 0usize;
                    let mut blk = 0usize;
                    while start < n {
                        let len = [256usize, 97, 512, 33][blk % 4].min(n - start);
                        let tr = if playing { Some(pos) } else { None };
                        k.set_transport(TransportInfo { tempo: Some(132.0), pos_beats: tr, playing });
                        // mid-render changes: offset, swing, steps; a restart pulse; an engage
                        match blk {
                            9 => k.set(k.settings().with(p::OFFSET, 25.0 + pi as f32)),
                            17 => k.set(k.settings().with(p::SWING, 35.0)),
                            23 => k.set(k.settings().with(p::RESTART, 1.0)),
                            24 => k.set(k.settings().with(p::RESTART, 0.0).with(p::STEPS, 7.0)),
                            31 => k.set(k.settings().with(p::BYPASS, 1.0)),
                            34 => k.set(k.settings().with(p::BYPASS, 0.0)),
                            _ => {}
                        }
                        let (a, b) = (&mut l[start..start + len], &mut r[start..start + len]);
                        if nch == 1 {
                            k.process(&mut [a]);
                        } else {
                            k.process(&mut [a, b]);
                        }
                        pos += len as f64 / spb;
                        // a loop back to bar 3.2 after ~1 s
                        if pos > 9.0 + 2.2 && pos < 9.0 + 2.2 + len as f64 / spb {
                            pos = 9.0;
                        }
                        start += len;
                        blk += 1;
                    }
                    fnv(&l);
                    if nch == 2 {
                        fnv(&r);
                    }
                    let (st, pk) = k.counters();
                    fnv(&[st as f32, pk as f32]);
                }
            }
        }
    }
    h
}

// ---- dormant bypass and arrival (golem-rack, 2027-01-01; gfx-dsp `bypass_kit`)

mod dormant {
    use super::*;
    use gfx_dsp::bypass_kit as kit;

    /// A preset's kill switch: 1/16, depth 80, length 40, some swing, autopan width.
    const SCENE: [(&str, f32); 5] = [("depth", 80.0), ("length", 40.0), ("sync", 4.0), ("swing", 20.0), ("width", 40.0)];

    fn mk(block: usize, extra: &[(&str, f32)]) -> Killswitch {
        let mut k = Killswitch::new();
        for &(id, v) in SCENE.iter().chain(extra) {
            k.set_param(id, v);
        }
        k.prepare(kit::SR, block, 2);
        k.reset();
        k
    }

    fn mk_default(block: usize) -> Killswitch {
        let mut k = Killswitch::new();
        k.prepare(kit::SR, block, 2);
        k.reset();
        k
    }

    #[test]
    fn bypassed_output_is_the_input_bit_for_bit() {
        let ms = kit::assert_bit_for_bit(&mk, &[("depth", 40.0), ("sync", 2.0)], 5.5);
        eprintln!("killswitch: the input bit for bit {ms} ms after the switch");
    }

    #[test]
    fn bypassed_costs_nothing() {
        timed(|| kit::assert_cheap("killswitch", &mk));
    }

    #[test]
    fn unbypass_and_bypass_on_a_held_note() {
        // 1/16 at the fallback 120 BPM is 125 ms: the un-bypass at 1 s falls on a step boundary of the
        // pedal on all along, so the engage's restart at step 1 lines up with it
        let x = kit::held_note(96000, 110.0);
        let s = kit::assert_switches("killswitch", &mk, &x, 0.02, 0.0);
        eprintln!("killswitch worst: {s}");
    }

    #[test]
    fn arrival_in_a_chain() {
        let x = kit::held_note(48000, 110.0);
        let scene: Vec<(&str, f32)> = SCENE.iter().copied().chain([("rate", 14.0), ("offset", 30.0)]).collect();
        timed(|| {
            kit::assert_arrival("killswitch", &mk_default, &scene, &x, &|k: &Killswitch| k.is_dormant(), 5.0, 200.0);
        });
    }

    /// The knobs a patch sets before any signal land at once: the first loud block renders as a pedal
    /// that was loaded with them.
    #[test]
    fn a_patch_before_any_signal_lands_at_once() {
        let x = kit::held_note(9600, 110.0);
        let mut a = mk_default(64);
        let floor = kit::pink(1440, 3e-4, 5);
        let mut fa = floor.clone();
        a.process(&mut [&mut fa]);
        for &(id, v) in SCENE.iter() {
            a.set_param(id, v);
        }
        let mut ya = x.clone();
        for c in ya.chunks_mut(64) {
            a.process(&mut [c]);
        }
        let mut b = mk(64, &[]);
        let mut fb = floor.clone();
        b.process(&mut [&mut fb]);
        let mut yb = x.clone();
        for c in yb.chunks_mut(64) {
            b.process(&mut [c]);
        }
        let d = ya.iter().zip(&yb).map(|(p, q)| (p - q).abs()).fold(0.0f32, f32::max);
        assert!(d < 1e-6, "the patch glided: {d}");
    }

    /// Beat-synced with the transport playing, the woken pedal re-derives its phase from the host: once
    /// the 5 ms engage has faded in, it renders bit for bit as the pedal on all along.
    #[test]
    fn woken_in_beat_sync_follows_the_transport() {
        let sr = kit::SR;
        let n = 96000;
        let x = kit::held_note(n, 110.0);
        let r: Vec<f32> = x.iter().map(|v| -0.6 * v).collect();
        let run = |wake_at: Option<usize>| {
            let mut k = mk(96, &[("trigger", 2.0), ("sync", 5.0), ("swing", 30.0), ("offset", 20.0)]);
            if wake_at.is_some() {
                k.set_param("bypass", 1.0);
            }
            let (mut a, mut b) = (x.clone(), r.clone());
            let spb = sr as f64 * 60.0 / 132.0;
            let mut i = 0;
            while i < n {
                if Some(i) == wake_at {
                    k.set_param("bypass", 0.0);
                }
                k.set_transport(TransportInfo { tempo: Some(132.0), pos_beats: Some(5.25 + i as f64 / spb), playing: true });
                k.process(&mut [&mut a[i..i + 96], &mut b[i..i + 96]]);
                if wake_at.is_some_and(|w| i + 96 < w) {
                    assert!(k.is_dormant());
                }
                i += 96;
            }
            (a, b)
        };
        let (on_l, on_r) = run(None);
        let w = 480 * 96;
        let (l, r) = run(Some(w));
        let from = w + 480;
        assert!(on_l[from..].iter().zip(&l[from..]).all(|(p, q)| p.to_bits() == q.to_bits()), "L off the transport's phase");
        assert!(on_r[from..].iter().zip(&r[from..]).all(|(p, q)| p.to_bits() == q.to_bits()), "R off the transport's phase");
    }

    /// The old renders (`render_hash`'s) with and without the dormant bypass are bit for bit the same up
    /// to the engage that follows a settled bypass.
    #[test]
    fn renders_move_only_after_a_dormant_wake() {
        let x = kit::pink(48000, 0.2, 9);
        for (pi, ps) in PRESETS.iter().enumerate() {
            let run = |never: bool| {
                let mut k = Killswitch::new();
                k.never_dormant = never;
                k.prepare(48000.0, 512, 1);
                let mut s = Settings::default();
                for &(i, v) in ps.iter() {
                    s = s.with(i, v);
                }
                k.set(s);
                k.reset();
                let mut y = x.clone();
                for (b, c) in y.chunks_mut(128).enumerate() {
                    match b {
                        100 => k.set(k.settings().with(p::BYPASS, 1.0)),
                        200 => k.set(k.settings().with(p::BYPASS, 0.0)),
                        _ => {}
                    }
                    k.process(&mut [c]);
                }
                y
            };
            let (a, b) = (run(true), run(false));
            assert!(a[..200 * 128].iter().zip(&b).all(|(p, q)| p.to_bits() == q.to_bits()), "preset {pi}: moved before the wake");
        }
    }
}
