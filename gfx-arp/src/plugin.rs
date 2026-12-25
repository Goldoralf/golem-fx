// SPDX-License-Identifier: GPL-3.0-or-later
//! The nih-plug wrapper (VST3): mono 1 / 1 first, stereo 2 / 2 second (`pan` alternates steps left / right).
//! Linear ranges only (golem contract). `bypass` is the VST3 bypass parameter (engaging restarts the free
//! clock). `s1` … `s16`, `steps`, `pattern`, `ties`, `accent`, `repeats` are integers (65,535 is exact in a
//! normalised value). Latency 0, or the engine's with `align` (reported on a change of `engine`, `range` or
//! `align` only). Read-only meters `step` (0 idle, 1 – 16) and `note` (0 – 11, 12 none). Generated from
//! PARAMS (same order and ids; `harmony`, `key`, `scale` are gfx-pitch's, option ids included).

use crate::{Arp, Settings, PARAMS};
use gfx_dsp::transport::TransportInfo;
use gfx_dsp::Effect;
use nih_plug::prelude::*;
use std::sync::Arc;

gfx_dsp::sync_param_enum!();

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
enum FigureP {
    #[id = "up"]
    #[name = "Up"]
    V0,
    #[id = "down"]
    #[name = "Down"]
    V1,
    #[id = "up_down"]
    #[name = "Up-Down"]
    V2,
    #[id = "seventh"]
    #[name = "Seventh"]
    V3,
    #[id = "octaves"]
    #[name = "Octaves"]
    V4,
    #[id = "octave_drop"]
    #[name = "Octave Drop"]
    V5,
    #[id = "fifths"]
    #[name = "Fifths"]
    V6,
    #[id = "power_climb"]
    #[name = "Power Climb"]
    V7,
    #[id = "trill"]
    #[name = "Trill"]
    V8,
    #[id = "pedal"]
    #[name = "Pedal"]
    V9,
    #[id = "cascade"]
    #[name = "Cascade"]
    V10,
    #[id = "gallop"]
    #[name = "Gallop"]
    V11,
    #[id = "swoop"]
    #[name = "Swoop"]
    V12,
    #[id = "custom"]
    #[name = "Custom"]
    V13,
}

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
enum OrderP {
    #[id = "forward"]
    #[name = "Forward"]
    V0,
    #[id = "reverse"]
    #[name = "Reverse"]
    V1,
    #[id = "ping_pong"]
    #[name = "Ping-pong"]
    V2,
    #[id = "random"]
    #[name = "Random"]
    V3,
    #[id = "pendulum"]
    #[name = "Pendulum"]
    V4,
    #[id = "walk"]
    #[name = "Walk"]
    V5,
}

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
enum TriggerP {
    #[id = "engage"]
    #[name = "Engage"]
    V0,
    #[id = "pick"]
    #[name = "Pick"]
    V1,
    #[id = "beat"]
    #[name = "Beat"]
    V2,
    #[id = "note"]
    #[name = "Note"]
    V3,
    #[id = "pick_on_beat"]
    #[name = "Pick on Beat"]
    V4,
}

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
enum HarmonyP {
    #[id = "off"]
    #[name = "Off"]
    V0,
    #[id = "scale"]
    #[name = "Scale"]
    V1,
}

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
enum KeyP {
    #[id = "c"]
    #[name = "C"]
    V0,
    #[id = "c#"]
    #[name = "C#"]
    V1,
    #[id = "d"]
    #[name = "D"]
    V2,
    #[id = "d#"]
    #[name = "Eb"]
    V3,
    #[id = "e"]
    #[name = "E"]
    V4,
    #[id = "f"]
    #[name = "F"]
    V5,
    #[id = "f#"]
    #[name = "F#"]
    V6,
    #[id = "g"]
    #[name = "G"]
    V7,
    #[id = "g#"]
    #[name = "Ab"]
    V8,
    #[id = "a"]
    #[name = "A"]
    V9,
    #[id = "a#"]
    #[name = "Bb"]
    V10,
    #[id = "b"]
    #[name = "B"]
    V11,
}

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
enum ScaleP {
    #[id = "major"]
    #[name = "Major"]
    V0,
    #[id = "minor"]
    #[name = "Minor"]
    V1,
    #[id = "harmonic_minor"]
    #[name = "Harmonic Minor"]
    V2,
    #[id = "melodic_minor"]
    #[name = "Melodic Minor"]
    V3,
    #[id = "dorian"]
    #[name = "Dorian"]
    V4,
    #[id = "phrygian"]
    #[name = "Phrygian"]
    V5,
    #[id = "lydian"]
    #[name = "Lydian"]
    V6,
    #[id = "mixolydian"]
    #[name = "Mixolydian"]
    V7,
    #[id = "major_pentatonic"]
    #[name = "Major Pentatonic"]
    V8,
    #[id = "minor_pentatonic"]
    #[name = "Minor Pentatonic"]
    V9,
}

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
enum ArticP {
    #[id = "sustain"]
    #[name = "Sustain"]
    V0,
}

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
enum EngineP {
    #[id = "mono"]
    #[name = "Mono"]
    V0,
    #[id = "poly"]
    #[name = "Poly"]
    V1,
}

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
enum RangeP {
    #[id = "guitar"]
    #[name = "Guitar"]
    V0,
    #[id = "bass"]
    #[name = "Bass"]
    V1,
}

fn f(i: usize, unit: &'static str, decimals: usize) -> FloatParam {
    let pi = PARAMS[i];
    FloatParam::new(pi.name, pi.default, FloatRange::Linear { min: pi.min, max: pi.max })
        .with_unit(unit)
        .with_value_to_string(formatters::v2s_f32_rounded(decimals))
}

fn int(i: usize) -> IntParam {
    let pi = PARAMS[i];
    IntParam::new(pi.name, pi.default as i32, IntRange::Linear { min: pi.min as i32, max: pi.max as i32 })
}

#[derive(Params)]
struct ArpParams {
    #[id = "figure"]
    figure: EnumParam<FigureP>,
    #[id = "sync"]
    sync: EnumParam<SyncParam>,
    #[id = "mix"]
    mix: FloatParam,
    #[id = "length"]
    length: FloatParam,
    #[id = "glide"]
    glide: FloatParam,
    #[id = "swing"]
    swing: FloatParam,
    #[id = "s1"]
    s1: IntParam,
    #[id = "s2"]
    s2: IntParam,
    #[id = "s3"]
    s3: IntParam,
    #[id = "s4"]
    s4: IntParam,
    #[id = "s5"]
    s5: IntParam,
    #[id = "s6"]
    s6: IntParam,
    #[id = "s7"]
    s7: IntParam,
    #[id = "s8"]
    s8: IntParam,
    #[id = "s9"]
    s9: IntParam,
    #[id = "s10"]
    s10: IntParam,
    #[id = "s11"]
    s11: IntParam,
    #[id = "s12"]
    s12: IntParam,
    #[id = "s13"]
    s13: IntParam,
    #[id = "s14"]
    s14: IntParam,
    #[id = "s15"]
    s15: IntParam,
    #[id = "s16"]
    s16: IntParam,
    #[id = "steps"]
    steps: IntParam,
    #[id = "pattern"]
    pattern: IntParam,
    #[id = "ties"]
    ties: IntParam,
    #[id = "accent"]
    accent: IntParam,
    #[id = "order"]
    order: EnumParam<OrderP>,
    #[id = "accent_depth"]
    accent_depth: FloatParam,
    #[id = "trigger"]
    trigger: EnumParam<TriggerP>,
    #[id = "sens"]
    sens: FloatParam,
    #[id = "rate"]
    rate: FloatParam,
    #[id = "repeats"]
    repeats: IntParam,
    #[id = "edge"]
    edge: FloatParam,
    #[id = "restart"]
    restart: BoolParam,
    #[id = "hold"]
    hold: BoolParam,
    #[id = "harmony"]
    harmony: EnumParam<HarmonyP>,
    #[id = "key"]
    key: EnumParam<KeyP>,
    #[id = "scale"]
    scale: EnumParam<ScaleP>,
    #[id = "shift"]
    shift: FloatParam,
    #[id = "artic"]
    artic: EnumParam<ArticP>,
    #[id = "level"]
    level: FloatParam,
    #[id = "pan"]
    pan: FloatParam,
    #[id = "engine"]
    engine: EnumParam<EngineP>,
    #[id = "range"]
    range: EnumParam<RangeP>,
    #[id = "align"]
    align: BoolParam,
    #[id = "bypass"]
    bypass: BoolParam,
    #[id = "step"]
    step: FloatParam,
    #[id = "note"]
    note: FloatParam,
}

impl Default for ArpParams {
    fn default() -> Self {
        Self {
            figure: EnumParam::new(PARAMS[0].name, FigureP::V0),
            sync: EnumParam::new(PARAMS[1].name, SyncParam::D16),
            mix: f(2, " %", 0),
            length: f(3, " %", 0),
            glide: f(4, " ms", 0),
            swing: f(5, " %", 0),
            s1: int(6),
            s2: int(7),
            s3: int(8),
            s4: int(9),
            s5: int(10),
            s6: int(11),
            s7: int(12),
            s8: int(13),
            s9: int(14),
            s10: int(15),
            s11: int(16),
            s12: int(17),
            s13: int(18),
            s14: int(19),
            s15: int(20),
            s16: int(21),
            steps: int(22),
            pattern: int(23),
            ties: int(24),
            accent: int(25),
            order: EnumParam::new(PARAMS[26].name, OrderP::V0),
            accent_depth: f(27, " dB", 1),
            trigger: EnumParam::new(PARAMS[28].name, TriggerP::V1),
            sens: f(29, " %", 0),
            rate: f(30, " Hz", 1),
            repeats: int(31),
            edge: f(32, " ms", 1),
            restart: BoolParam::new(PARAMS[33].name, false),
            hold: BoolParam::new(PARAMS[34].name, false),
            harmony: EnumParam::new(PARAMS[35].name, HarmonyP::V0),
            key: EnumParam::new(PARAMS[36].name, KeyP::V0),
            scale: EnumParam::new(PARAMS[37].name, ScaleP::V0),
            shift: f(38, " st", 1),
            artic: EnumParam::new(PARAMS[39].name, ArticP::V0),
            level: f(40, " dB", 1),
            pan: f(41, " %", 0),
            engine: EnumParam::new(PARAMS[42].name, EngineP::V0),
            range: EnumParam::new(PARAMS[43].name, RangeP::V0),
            align: BoolParam::new(PARAMS[44].name, false),
            bypass: BoolParam::new(PARAMS[45].name, false).make_bypass(),
            step: FloatParam::new("Step", 0.0, FloatRange::Linear { min: 0.0, max: 16.0 }).read_only(),
            note: FloatParam::new("Note", 12.0, FloatRange::Linear { min: 0.0, max: 12.0 }).read_only(),
        }
    }
}

impl ArpParams {
    fn settings(&self) -> Settings {
        Settings {
            v: [
                self.figure.value() as usize as f32,
                self.sync.value() as usize as f32,
                self.mix.value(),
                self.length.value(),
                self.glide.value(),
                self.swing.value(),
                self.s1.value() as f32,
                self.s2.value() as f32,
                self.s3.value() as f32,
                self.s4.value() as f32,
                self.s5.value() as f32,
                self.s6.value() as f32,
                self.s7.value() as f32,
                self.s8.value() as f32,
                self.s9.value() as f32,
                self.s10.value() as f32,
                self.s11.value() as f32,
                self.s12.value() as f32,
                self.s13.value() as f32,
                self.s14.value() as f32,
                self.s15.value() as f32,
                self.s16.value() as f32,
                self.steps.value() as f32,
                self.pattern.value() as f32,
                self.ties.value() as f32,
                self.accent.value() as f32,
                self.order.value() as usize as f32,
                self.accent_depth.value(),
                self.trigger.value() as usize as f32,
                self.sens.value(),
                self.rate.value(),
                self.repeats.value() as f32,
                self.edge.value(),
                if self.restart.value() { 1.0 } else { 0.0 },
                if self.hold.value() { 1.0 } else { 0.0 },
                self.harmony.value() as usize as f32,
                self.key.value() as usize as f32,
                self.scale.value() as usize as f32,
                self.shift.value(),
                self.artic.value() as usize as f32,
                self.level.value(),
                self.pan.value(),
                self.engine.value() as usize as f32,
                self.range.value() as usize as f32,
                if self.align.value() { 1.0 } else { 0.0 },
                if self.bypass.value() { 1.0 } else { 0.0 },
            ],
        }
    }
}

pub struct GfxArp {
    params: Arc<ArpParams>,
    dsp: Arp,
    reported: u32,
}

impl Default for GfxArp {
    fn default() -> Self {
        Self { params: Arc::new(ArpParams::default()), dsp: Arp::new(), reported: 0 }
    }
}

impl Plugin for GfxArp {
    const NAME: &'static str = "GoleM FX Arp";
    const VENDOR: &'static str = "GoleM";
    const URL: &'static str = "https://golem.fm";
    const EMAIL: &'static str = "contact@golem.fm";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(1),
            main_output_channels: NonZeroU32::new(1),
            ..AudioIOLayout::const_default()
        },
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            ..AudioIOLayout::const_default()
        },
    ];

    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    #[cfg(feature = "gui")]
    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        gfx_ui::editor(self.params.clone(), gfx_ui::bundle!("gfx-arp"))
    }

    fn initialize(&mut self, layout: &AudioIOLayout, config: &BufferConfig, ctx: &mut impl InitContext<Self>) -> bool {
        let channels = layout.main_output_channels.map_or(1, |c| c.get() as usize);
        self.dsp.prepare(config.sample_rate, config.max_buffer_size as usize, channels);
        self.dsp.set(self.params.settings());
        self.reported = self.dsp.latency_samples() as u32;
        ctx.set_latency_samples(self.reported);
        true
    }

    fn reset(&mut self) {
        self.dsp.set(self.params.settings());
        self.dsp.reset();
    }

    fn process(&mut self, buffer: &mut Buffer, _aux: &mut AuxiliaryBuffers, ctx: &mut impl ProcessContext<Self>) -> ProcessStatus {
        let s = self.params.settings();
        if s != self.dsp.settings() {
            self.dsp.set(s);
            let l = self.dsp.latency_samples() as u32;
            if l != self.reported {
                self.reported = l;
                ctx.set_latency_samples(l);
            }
        }
        let t = ctx.transport();
        self.dsp.set_transport(TransportInfo { tempo: t.tempo, pos_beats: t.pos_beats(), playing: t.playing });
        self.dsp.process(buffer.as_slice());
        let (step, note) = self.dsp.meters();
        self.params.step.set_output_value(step);
        self.params.note.set_output_value(note);
        ProcessStatus::Normal
    }
}

impl Vst3Plugin for GfxArp {
    const VST3_CLASS_ID: [u8; 16] = *b"GoleMFxArpeggi01";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::PitchShift];
}

nih_export_vst3!(GfxArp);
