// SPDX-License-Identifier: GPL-3.0-or-later
//! Proves the dormant bypass in a BUILT VST3 bundle: the `.so` a host loads, not the crate.
//!
//!   cargo run --release --manifest-path tools/vst3-bypass-check/Cargo.toml -- \
//!       [--tail-s SECONDS] "target/bundled/GoleM FX Tape.vst3" path/to/other.so ...
//!
//! Unit tests and gfx-bench test the crate's sources; a bundle built from other sources (a stale
//! checkout, the wrong branch) passes them all and still ships. Run this on the very files you deliver,
//! before each delivery. Linux only (dlopen of `Contents/x86_64-linux/*.so`).
//!
//! Per plugin it dlopens the binary, takes GetPluginFactory, creates the class (IComponent,
//! IAudioProcessor, IEditController) and drives it as a host does: initialize, stereo buses (or the
//! plugin's own arrangement if it refuses), setupProcessing 48 kHz / 96-frame blocks / 32-bit,
//! setActive, setProcessing, then blocks of 96 with a transport playing and a stereo input whose
//! channels differ (110 Hz left, 173 Hz right, −12 dBFS, plus −80 dBFS noise). The bypass parameter
//! is the one flagged kIsBypass (else titled "Bypass"); none: reported `SKIP`, not a failure. It is
//! switched through IParameterChanges at sample offset 0, as golem's engine does, in two fresh runs:
//!   A. 30 ms of a −70 dBFS noise floor with the defaults, bypass on, 2 s of signal, bypass off;
//!   B. 200 ms of signal, bypass on, 2 s of signal, bypass off, 1 s of signal.
//! Checks, any failing one makes the line `FAIL` and the exit code non-zero:
//!   (a) dormant: once the plugin is dormant its output equals the input bit for bit on every channel,
//!       aligned by getLatencySamples, up to the un-bypass; it must be so 50 ms after the switch at the
//!       latest (`--tail-s` raises that limit for pedals whose trail rings out, e.g. Radio: 3);
//!   (b) cost: the median time of a dormant block ≤ 2 % of a playing block's + 1 µs;
//!   (c) un-bypass: the output stays finite and is not silent within 50 ms (+ latency).
//! Output: one line per plugin with the factory's name, the sha256 of the binary (compare it with
//! the file you send), the latency, when each run went dormant, ns per frame dormant vs playing.

use libloading::{Library, Symbol};
use nih_plug::wrapper::vst3::vst3_sys;
use sha2::{Digest, Sha256};
use std::cell::Cell;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::time::Instant;
use vst3_sys as vst3_com; // the co_class macro refers to `vst3_com`
use vst3_sys::base::{kResultFalse, kResultOk, tresult, IPluginBase, IPluginFactory, PClassInfo};
use vst3_sys::utils::StaticVstPtr;
use vst3_sys::vst::{
    AudioBusBuffers, IAudioProcessor, IComponent, IEditController, IEventList, IParamValueQueue,
    IParameterChanges, ParameterInfo, ProcessContext, ProcessData, ProcessSetup, SpeakerArrangement,
};
use vst3_sys::{ComInterface, VstPtr, IID, VST3};

const SR: f64 = 48_000.0;
const BLOCK: usize = 96;
const K_IS_BYPASS: i32 = 1 << 16;
const K_AUDIO: i32 = 0;
const K_INPUT: i32 = 0;
const K_OUTPUT: i32 = 1;
const K_STEREO: SpeakerArrangement = 3;
/// kPlaying | kProjectTimeMusicValid | kTempoValid | kBarPositionValid | kTimeSigValid | kContTimeValid
const TRANSPORT: u32 = (1 << 1) | (1 << 9) | (1 << 10) | (1 << 11) | (1 << 13) | (1 << 17);

/// One parameter, one point at sample offset 0.
#[VST3(implements(IParamValueQueue))]
struct Queue {
    id: Cell<u32>,
    value: Cell<f64>,
}

impl IParamValueQueue for Queue {
    unsafe fn get_parameter_id(&self) -> u32 {
        self.id.get()
    }
    unsafe fn get_point_count(&self) -> i32 {
        1
    }
    unsafe fn get_point(&self, index: i32, sample_offset: *mut i32, value: *mut f64) -> tresult {
        if index != 0 {
            return kResultFalse;
        }
        *sample_offset = 0;
        *value = self.value.get();
        kResultOk
    }
    unsafe fn add_point(&self, _: i32, _: f64, _: *mut i32) -> tresult {
        kResultFalse
    }
}

/// The block's input parameter changes: nothing, or the one queue.
#[VST3(implements(IParameterChanges))]
struct Changes {
    queue: Box<Queue>,
    count: Cell<i32>,
}

/// Single-interface classes: the object pointer is the interface pointer a host passes.
unsafe fn static_ptr<I: ComInterface + ?Sized>(p: *const c_void) -> StaticVstPtr<I> {
    std::mem::transmute_copy::<*const c_void, StaticVstPtr<I>>(&p)
}

impl IParameterChanges for Changes {
    unsafe fn get_parameter_count(&self) -> i32 {
        self.count.get()
    }
    unsafe fn get_parameter_data(&self, index: i32) -> StaticVstPtr<dyn IParamValueQueue> {
        if index == 0 && self.count.get() > 0 {
            static_ptr(&*self.queue as *const Queue as *const c_void)
        } else {
            static_ptr(std::ptr::null())
        }
    }
    unsafe fn add_parameter_data(&self, _: *const u32, _: *mut i32) -> StaticVstPtr<dyn IParamValueQueue> {
        static_ptr(std::ptr::null())
    }
}

struct Rng(u32);
impl Rng {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

/// What one run feeds the plugin: `pre` samples (noise floor or signal) with the defaults, bypass on
/// for `post`, bypass off for `after`.
struct Plan {
    floor_first: bool,
    pre: usize,
    post: usize,
    after: usize,
}

struct Run {
    input: Vec<Vec<f32>>,  // main input channels
    output: Vec<Vec<f32>>, // main output channels
    block_ns: Vec<u64>,    // per block, block b starts at b * BLOCK
    latency: usize,
    switch: usize,
    unbypass: usize,
}

fn tchar_string(s: &[i16]) -> String {
    let units: Vec<u16> = s.iter().take_while(|c| **c != 0).map(|c| *c as u16).collect();
    String::from_utf16_lossy(&units)
}

fn so_of(arg: &Path) -> Result<PathBuf, String> {
    if arg.is_dir() {
        let dir = arg.join("Contents/x86_64-linux");
        let so = std::fs::read_dir(&dir)
            .map_err(|e| format!("{}: {e}", dir.display()))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .find(|p| p.extension().is_some_and(|x| x == "so"))
            .ok_or(format!("no .so in {}", dir.display()))?;
        Ok(so)
    } else {
        Ok(arg.to_path_buf())
    }
}

unsafe fn find_bypass(ctrl: &VstPtr<dyn IEditController>) -> Option<(u32, String)> {
    let mut by_title = None;
    for i in 0..ctrl.get_parameter_count() {
        let mut info: ParameterInfo = std::mem::zeroed();
        if ctrl.get_parameter_info(i, &mut info) != kResultOk {
            continue;
        }
        let title = tchar_string(&info.title);
        if info.flags & K_IS_BYPASS != 0 {
            return Some((info.id, title));
        }
        if by_title.is_none() && title.eq_ignore_ascii_case("bypass") {
            by_title = Some((info.id, title));
        }
    }
    by_title
}

unsafe fn run(factory: &VstPtr<dyn IPluginFactory>, info: &PClassInfo, bypass: Option<u32>, plan: &Plan) -> Result<Run, String> {
    let mut obj: *mut c_void = std::ptr::null_mut();
    let iid: IID = <dyn IComponent as ComInterface>::IID;
    if factory.create_instance(&info.cid, &iid, &mut obj) != kResultOk || obj.is_null() {
        return Err("createInstance failed".into());
    }
    let comp = VstPtr::<dyn IComponent>::owned(obj as *mut _).ok_or("null component")?;
    if comp.initialize(std::ptr::null_mut()) != kResultOk {
        return Err("initialize failed".into());
    }
    let proc_ = comp.cast::<dyn IAudioProcessor>().ok_or("no IAudioProcessor")?;

    // buses: stereo main in / out, the others as the plugin has them; its own layout if refused
    let n_in = comp.get_bus_count(K_AUDIO, K_INPUT).max(0) as usize;
    let n_out = comp.get_bus_count(K_AUDIO, K_OUTPUT).max(0) as usize;
    let current = |dir: i32, n: usize| -> Vec<SpeakerArrangement> {
        (0..n)
            .map(|i| {
                let mut a: SpeakerArrangement = 0;
                proc_.get_bus_arrangement(dir, i as i32, &mut a);
                a
            })
            .collect()
    };
    let mut ins = current(K_INPUT, n_in);
    let mut outs = current(K_OUTPUT, n_out);
    if let Some(a) = ins.first_mut() {
        *a = K_STEREO;
    }
    if let Some(a) = outs.first_mut() {
        *a = K_STEREO;
    }
    proc_.set_bus_arrangements(ins.as_mut_ptr(), n_in as i32, outs.as_mut_ptr(), n_out as i32);
    let ins = current(K_INPUT, n_in);
    let outs = current(K_OUTPUT, n_out);
    for i in 0..n_in {
        comp.activate_bus(K_AUDIO, K_INPUT, i as i32, 1);
    }
    for i in 0..n_out {
        comp.activate_bus(K_AUDIO, K_OUTPUT, i as i32, 1);
    }
    let chans = |a: SpeakerArrangement| a.count_ones() as usize;
    if n_out == 0 || chans(outs[0]) == 0 {
        return Err("no main audio output".into());
    }

    let setup = ProcessSetup { process_mode: 0, symbolic_sample_size: 0, max_samples_per_block: BLOCK as i32, sample_rate: SR };
    if proc_.setup_processing(&setup) != kResultOk {
        return Err("setupProcessing refused".into());
    }
    if comp.set_active(1) != kResultOk {
        return Err("setActive refused".into());
    }
    proc_.set_processing(1);

    // the whole input, then the buffers a host hands over per block
    let total = (plan.pre + plan.post + plan.after).div_ceil(BLOCK) * BLOCK;
    let main_in = if n_in > 0 { chans(ins[0]) } else { 0 };
    let mut rng = Rng(0x9E37_79B9);
    let amp = 10f32.powf(-12.0 / 20.0);
    let floor = 10f32.powf(-70.0 / 20.0);
    let tiny = 10f32.powf(-80.0 / 20.0);
    let input: Vec<Vec<f32>> = (0..main_in)
        .map(|c| {
            let f = [110.0, 173.0][c.min(1)];
            (0..total)
                .map(|n| {
                    if plan.floor_first && n < plan.pre {
                        floor * rng.next()
                    } else {
                        let t = n as f64 / SR;
                        amp * (2.0 * std::f64::consts::PI * f * t + c as f64 * 0.7).sin() as f32 + tiny * rng.next()
                    }
                })
                .collect()
        })
        .collect();
    let mut in_bufs: Vec<Vec<Vec<f32>>> = ins.iter().map(|&a| vec![vec![0f32; BLOCK]; chans(a)]).collect();
    let mut out_bufs: Vec<Vec<Vec<f32>>> = outs.iter().map(|&a| vec![vec![0f32; BLOCK]; chans(a)]).collect();
    let mut in_ptrs: Vec<Vec<*mut f32>> = in_bufs.iter_mut().map(|b| b.iter_mut().map(|c| c.as_mut_ptr()).collect()).collect();
    let mut out_ptrs: Vec<Vec<*mut f32>> = out_bufs.iter_mut().map(|b| b.iter_mut().map(|c| c.as_mut_ptr()).collect()).collect();
    let mut in_abb: Vec<AudioBusBuffers> = in_ptrs
        .iter_mut()
        .map(|p| AudioBusBuffers { num_channels: p.len() as i32, silence_flags: 0, buffers: p.as_mut_ptr() as *mut *mut c_void })
        .collect();
    let mut out_abb: Vec<AudioBusBuffers> = out_ptrs
        .iter_mut()
        .map(|p| AudioBusBuffers { num_channels: p.len() as i32, silence_flags: 0, buffers: p.as_mut_ptr() as *mut *mut c_void })
        .collect();
    let changes = Changes::allocate(Queue::allocate(Cell::new(bypass.unwrap_or(0)), Cell::new(0.0)), Cell::new(0));
    let mut ctx = ProcessContext { state: TRANSPORT, sample_rate: SR, tempo: 120.0, time_sig_num: 4, time_sig_den: 4, ..Default::default() };

    let switch = plan.pre;
    let unbypass = plan.pre + plan.post;
    let mut output = vec![vec![0f32; total]; chans(outs[0])];
    let mut block_ns = Vec::with_capacity(total / BLOCK);
    for b in 0..total / BLOCK {
        let start = b * BLOCK;
        for (c, buf) in in_bufs.first_mut().map(|v| v.as_mut_slice()).unwrap_or(&mut []).iter_mut().enumerate() {
            buf.copy_from_slice(&input[c][start..start + BLOCK]);
        }
        for bus in out_bufs.iter_mut() {
            for ch in bus.iter_mut() {
                ch.fill(0.0);
            }
        }
        let change = match bypass {
            Some(_) if start == switch => Some(1.0),
            Some(_) if start == unbypass => Some(0.0),
            _ => None,
        };
        changes.count.set(change.is_some() as i32);
        changes.queue.value.set(change.unwrap_or(0.0));
        ctx.project_time_samples = start as i64;
        ctx.continuous_time_samples = start as i64;
        ctx.project_time_music = start as f64 / SR * 2.0; // quarter notes at 120 BPM
        ctx.bar_position_music = (ctx.project_time_music / 4.0).floor() * 4.0;
        let mut data = ProcessData {
            process_mode: 0,
            symbolic_sample_size: 0,
            num_samples: BLOCK as i32,
            num_inputs: in_abb.len() as i32,
            num_outputs: out_abb.len() as i32,
            inputs: if in_abb.is_empty() { std::ptr::null_mut() } else { in_abb.as_mut_ptr() },
            outputs: out_abb.as_mut_ptr(),
            input_param_changes: static_ptr(&*changes as *const Changes as *const c_void),
            output_param_changes: static_ptr::<dyn IParameterChanges>(std::ptr::null()),
            input_events: static_ptr::<dyn IEventList>(std::ptr::null()),
            output_events: static_ptr::<dyn IEventList>(std::ptr::null()),
            context: &mut ctx,
        };
        let t = Instant::now();
        let r = proc_.process(&mut data);
        block_ns.push(t.elapsed().as_nanos() as u64);
        if r != kResultOk {
            return Err(format!("process returned {r} at block {b}"));
        }
        for (c, ch) in out_bufs[0].iter().enumerate() {
            output[c][start..start + BLOCK].copy_from_slice(ch);
        }
    }
    let latency = proc_.get_latency_samples() as usize;
    proc_.set_processing(0);
    comp.set_active(0);
    comp.terminate();
    Ok(Run { input, output, block_ns, latency, switch, unbypass })
}

fn median(mut v: Vec<u64>) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_unstable();
    v[v.len() / 2] as f64
}

/// First sample from which the output is the latency-aligned input on every channel up to the
/// un-bypass (`None`: never, or only its last 500 ms: a chance match is no dormancy).
fn dormant_at(r: &Run) -> Option<usize> {
    let mut at = r.switch;
    for (c, out) in r.output.iter().enumerate() {
        let inp = if r.input.is_empty() { None } else { Some(&r.input[c.min(r.input.len() - 1)]) };
        for n in (r.switch..r.unbypass).rev() {
            let want = match (inp, n.checked_sub(r.latency)) {
                (Some(i), Some(m)) => i[m],
                _ => 0.0,
            };
            if out[n].to_bits() != want.to_bits() {
                at = at.max(n + 1);
                break;
            }
        }
    }
    (at + (SR / 2.0) as usize <= r.unbypass).then_some(at)
}

struct Verdict {
    line: String,
    fail: bool,
}

fn check(arg: &Path, tail_s: f64) -> Verdict {
    let fail = |name: &str, msg: String| Verdict { line: format!("{name}  FAIL {msg}"), fail: true };
    let so = match so_of(arg) {
        Ok(p) => p,
        Err(e) => return fail(&arg.display().to_string(), e),
    };
    let bytes = match std::fs::read(&so) {
        Ok(b) => b,
        Err(e) => return fail(&so.display().to_string(), e.to_string()),
    };
    let sha: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
    unsafe {
        let lib = match Library::new(&so) {
            Ok(l) => l,
            Err(e) => return fail(&so.display().to_string(), e.to_string()),
        };
        if let Ok(entry) = lib.get::<extern "C" fn(*mut c_void) -> bool>(b"ModuleEntry") {
            entry(std::ptr::null_mut());
        }
        let verdict = (|| -> Result<Verdict, String> {
            let get_factory: Symbol<extern "system" fn() -> *mut c_void> = lib.get(b"GetPluginFactory").map_err(|e| e.to_string())?;
            let factory = VstPtr::<dyn IPluginFactory>::owned(get_factory() as *mut _).ok_or("null factory")?;
            let mut info: PClassInfo = std::mem::zeroed();
            if factory.get_class_info(0, &mut info) != kResultOk {
                return Err("getClassInfo failed".into());
            }
            let name = std::ffi::CStr::from_ptr(info.name.as_ptr()).to_string_lossy().to_string();
            let head = format!("{name}  sha256={sha}");

            // the bypass parameter, from a first instance's controller
            let mut obj: *mut c_void = std::ptr::null_mut();
            let iid: IID = <dyn IComponent as ComInterface>::IID;
            if factory.create_instance(&info.cid, &iid, &mut obj) != kResultOk || obj.is_null() {
                return Err(format!("{name}: createInstance failed"));
            }
            let comp = VstPtr::<dyn IComponent>::owned(obj as *mut _).ok_or("null component")?;
            comp.initialize(std::ptr::null_mut());
            let ctrl = comp.cast::<dyn IEditController>().ok_or(format!("{name}: no IEditController"))?;
            let bypass = find_bypass(&ctrl);
            drop(ctrl);
            comp.terminate();
            drop(comp);
            let Some((bypass_id, _)) = bypass else {
                return Ok(Verdict { line: format!("{head}  no bypass param: SKIP"), fail: false });
            };

            let limit = (0.05f64).max(tail_s);
            let post = ((limit + 1.5).max(2.0) * SR) as usize / BLOCK * BLOCK;
            let a = run(&factory, &info, Some(bypass_id), &Plan { floor_first: true, pre: 1440, post, after: 9600 })
                .map_err(|e| format!("{head}  run A: {e}"))?;
            let b = run(&factory, &info, Some(bypass_id), &Plan { floor_first: false, pre: 9600, post, after: 48_000 })
                .map_err(|e| format!("{head}  run B: {e}"))?;

            let mut why = Vec::new();
            let mut dormant_ms = Vec::new();
            let mut dormant_ns = Vec::new();
            let mut playing_ns = Vec::new();
            for (tag, r) in [("A", &a), ("B", &b)] {
                if r.output.iter().flatten().any(|x| !x.is_finite()) {
                    why.push(format!("run {tag}: non-finite output"));
                }
                let at = dormant_at(r);
                let from = match at {
                    Some(at) => {
                        let ms = (at - r.switch) as f64 * 1000.0 / SR;
                        dormant_ms.push(format!("{ms:.1}"));
                        if ms > limit * 1000.0 + 1e-9 {
                            why.push(format!("run {tag}: dormant only {ms:.1} ms after the switch (limit {:.0} ms)", limit * 1000.0));
                        }
                        at
                    }
                    None => {
                        dormant_ms.push("never".into());
                        why.push(format!("run {tag}: never the input bit for bit while bypassed"));
                        r.switch + (limit * SR) as usize
                    }
                };
                // (b) dormant blocks: 10 blocks after the dormant point, up to the un-bypass
                let first = from.div_ceil(BLOCK) + 10;
                dormant_ns.extend((first..r.unbypass / BLOCK).map(|k| r.block_ns[k]));
                // playing blocks: before the switch (run B, after 10 warm-up blocks), and 50 ms after the un-bypass
                if !r.input.is_empty() && tag == "B" {
                    playing_ns.extend((10..r.switch / BLOCK).map(|k| r.block_ns[k]));
                }
                playing_ns.extend((r.unbypass / BLOCK + 25..r.block_ns.len()).map(|k| r.block_ns[k]));
                // (c) un-bypass: finite, heard within 50 ms (+ latency)
                let end = (r.unbypass + 2400 + r.latency).min(r.output[0].len());
                let peak = r.output.iter().flat_map(|o| o[r.unbypass..end].iter()).fold(0f32, |m, x| m.max(x.abs()));
                if !(peak > 1e-4) {
                    why.push(format!("run {tag}: silent after the un-bypass (peak {peak:e})"));
                }
            }
            if a.latency != b.latency {
                why.push(format!("latency differs between runs ({} / {})", a.latency, b.latency));
            }
            let (d, p) = (median(dormant_ns), median(playing_ns));
            if !(d <= 0.02 * p + 1000.0) {
                why.push(format!("dormant block {d:.0} ns > 2 % of playing {p:.0} ns + 1 µs"));
            }
            let line = format!(
                "{head}  latency={}  dormant-after A/B={} ms  bypassed {:.2} ns/frame vs playing {:.2} ns/frame  {}",
                b.latency,
                dormant_ms.join("/"),
                d / BLOCK as f64,
                p / BLOCK as f64,
                if why.is_empty() { "PASS".to_string() } else { format!("FAIL: {}", why.join("; ")) }
            );
            Ok(Verdict { line, fail: !why.is_empty() })
        })();
        std::mem::forget(lib); // the plugin's statics may outlive the instance (logger)
        verdict.unwrap_or_else(|e| Verdict { line: format!("{e}  FAIL"), fail: true })
    }
}

fn main() -> std::process::ExitCode {
    let mut tail_s = 0.0;
    let mut plugins = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--tail-s" {
            tail_s = args.next().and_then(|s| s.parse().ok()).expect("--tail-s SECONDS");
        } else {
            plugins.push(PathBuf::from(a));
        }
    }
    if plugins.is_empty() {
        eprintln!("usage: vst3-bypass-check [--tail-s SECONDS] <X.vst3 | X.so>...");
        return std::process::ExitCode::from(2);
    }
    let mut failed = false;
    for p in &plugins {
        let v = check(p, tail_s);
        println!("{}", v.line);
        failed |= v.fail;
    }
    if failed {
        std::process::ExitCode::FAILURE
    } else {
        std::process::ExitCode::SUCCESS
    }
}
