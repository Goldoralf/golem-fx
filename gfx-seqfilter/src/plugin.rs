// SPDX-License-Identifier: GPL-3.0-or-later
//! The nih-plug wrapper (VST3): mono 1 / 1 first, stereo 2 / 2 second (`stereo_phase` offsets the right
//! channel). Linear ranges only (golem contract). `bypass` is the VST3 bypass parameter (engaging restarts
//! the clock and clears the filter). `steps`, `pattern`, `accent`, `slide` are integers (65,535 is exact in
//! a normalised value). Latency 0. Read-only meters `step` (0 bypassed, 1 – 16) and `fc` (Hz). Generated
//! from PARAMS (same order and ids; `pattern`, `accent`, `steps`, `swing`, `trigger`, `sens`, `restart` are
//! gfx-killswitch's, `s1` … `s16`, `order`, `hold` gfx-arp's).

use crate::{SeqFilter, Settings, PARAMS};
use gfx_dsp::transport::TransportInfo;
use gfx_dsp::Effect;
use nih_plug::prelude::*;
use std::sync::Arc;

gfx_dsp::sync_param_enum!();

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
enum SourceP {
    #[id = "sequence"]
    #[name = "Sequence"]
    V0,
    #[id = "lfo"]
    #[name = "LFO"]
    V1,
    #[id = "random"]
    #[name = "Random"]
    V2,
    #[id = "off"]
    #[name = "Off"]
    V3,
}

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
enum TypeP {
    #[id = "lowpass"]
    #[name = "Low-pass"]
    V0,
    #[id = "bandpass"]
    #[name = "Band-pass"]
    V1,
    #[id = "highpass"]
    #[name = "High-pass"]
    V2,
    #[id = "notch"]
    #[name = "Notch"]
    V3,
    #[id = "peak"]
    #[name = "Peak"]
    V4,
}

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
enum VoiceP {
    #[id = "ladder"]
    #[name = "Ladder"]
    V0,
    #[id = "svf"]
    #[name = "SVF"]
    V1,
    #[id = "clean"]
    #[name = "Clean"]
    V2,
}

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
enum PolesP {
    #[id = "2"]
    #[name = "2"]
    V0,
    #[id = "4"]
    #[name = "4"]
    V1,
}

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
enum SingP {
    #[id = "gated"]
    #[name = "Gated"]
    V0,
    #[id = "free"]
    #[name = "Free"]
    V1,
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
}

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
enum QuantizeP {
    #[id = "off"]
    #[name = "Off"]
    V0,
    #[id = "semitone"]
    #[name = "Semitone"]
    V1,
}

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
enum ShapeP {
    #[id = "sine"]
    #[name = "Sine"]
    V0,
    #[id = "triangle"]
    #[name = "Triangle"]
    V1,
    #[id = "ramp_up"]
    #[name = "Ramp Up"]
    V2,
    #[id = "ramp_down"]
    #[name = "Ramp Down"]
    V3,
    #[id = "square"]
    #[name = "Square"]
    V4,
}

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
enum EnvDestP {
    #[id = "cutoff"]
    #[name = "Cutoff"]
    V0,
    #[id = "depth"]
    #[name = "Depth"]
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
struct SfParams {
    #[id = "cutoff"]
    cutoff: FloatParam,
    #[id = "reso"]
    reso: FloatParam,
    #[id = "depth"]
    depth: FloatParam,
    #[id = "mix"]
    mix: FloatParam,
    #[id = "source"]
    source: EnumParam<SourceP>,
    #[id = "type"]
    ty: EnumParam<TypeP>,
    #[id = "voice"]
    voice: EnumParam<VoiceP>,
    #[id = "poles"]
    poles: EnumParam<PolesP>,
    #[id = "drive"]
    drive: FloatParam,
    #[id = "sing"]
    sing: EnumParam<SingP>,
    #[id = "level"]
    level: FloatParam,
    #[id = "bass_keep"]
    bass_keep: FloatParam,
    #[id = "sync"]
    sync: EnumParam<SyncParam>,
    #[id = "rate"]
    rate: FloatParam,
    #[id = "steps"]
    steps: IntParam,
    #[id = "swing"]
    swing: FloatParam,
    #[id = "order"]
    order: EnumParam<OrderP>,
    #[id = "trigger"]
    trigger: EnumParam<TriggerP>,
    #[id = "sens"]
    sens: FloatParam,
    #[id = "restart"]
    restart: BoolParam,
    #[id = "s1"]
    s1: FloatParam,
    #[id = "s2"]
    s2: FloatParam,
    #[id = "s3"]
    s3: FloatParam,
    #[id = "s4"]
    s4: FloatParam,
    #[id = "s5"]
    s5: FloatParam,
    #[id = "s6"]
    s6: FloatParam,
    #[id = "s7"]
    s7: FloatParam,
    #[id = "s8"]
    s8: FloatParam,
    #[id = "s9"]
    s9: FloatParam,
    #[id = "s10"]
    s10: FloatParam,
    #[id = "s11"]
    s11: FloatParam,
    #[id = "s12"]
    s12: FloatParam,
    #[id = "s13"]
    s13: FloatParam,
    #[id = "s14"]
    s14: FloatParam,
    #[id = "s15"]
    s15: FloatParam,
    #[id = "s16"]
    s16: FloatParam,
    #[id = "pattern"]
    pattern: IntParam,
    #[id = "accent"]
    accent: IntParam,
    #[id = "slide"]
    slide: IntParam,
    #[id = "quantize"]
    quantize: EnumParam<QuantizeP>,
    #[id = "slew"]
    slew: FloatParam,
    #[id = "lfo_shape"]
    lfo_shape: EnumParam<ShapeP>,
    #[id = "contour"]
    contour: FloatParam,
    #[id = "decay"]
    decay: FloatParam,
    #[id = "accent_depth"]
    accent_depth: FloatParam,
    #[id = "env_amt"]
    env_amt: FloatParam,
    #[id = "env_dest"]
    env_dest: EnumParam<EnvDestP>,
    #[id = "env_sens"]
    env_sens: FloatParam,
    #[id = "env_att"]
    env_att: FloatParam,
    #[id = "env_rel"]
    env_rel: FloatParam,
    #[id = "stereo_phase"]
    stereo_phase: FloatParam,
    #[id = "bypass"]
    bypass: BoolParam,
    #[id = "hold"]
    hold: BoolParam,
    #[id = "step"]
    step: FloatParam,
    #[id = "fc"]
    fc: FloatParam,
}

impl Default for SfParams {
    fn default() -> Self {
        Self {
            cutoff: f(0, " Hz", 0),
            reso: f(1, " %", 0),
            depth: f(2, " %", 0),
            mix: f(3, " %", 0),
            source: EnumParam::new(PARAMS[4].name, SourceP::V0),
            ty: EnumParam::new(PARAMS[5].name, TypeP::V0),
            voice: EnumParam::new(PARAMS[6].name, VoiceP::V0),
            poles: EnumParam::new(PARAMS[7].name, PolesP::V1),
            drive: f(8, " %", 0),
            sing: EnumParam::new(PARAMS[9].name, SingP::V0),
            level: f(10, " dB", 1),
            bass_keep: f(11, " Hz", 0),
            sync: EnumParam::new(PARAMS[12].name, SyncParam::D16),
            rate: f(13, " Hz", 1),
            steps: int(14),
            swing: f(15, " %", 0),
            order: EnumParam::new(PARAMS[16].name, OrderP::V0),
            trigger: EnumParam::new(PARAMS[17].name, TriggerP::V2),
            sens: f(18, " %", 0),
            restart: BoolParam::new(PARAMS[19].name, false),
            s1: f(20, " st", 1),
            s2: f(21, " st", 1),
            s3: f(22, " st", 1),
            s4: f(23, " st", 1),
            s5: f(24, " st", 1),
            s6: f(25, " st", 1),
            s7: f(26, " st", 1),
            s8: f(27, " st", 1),
            s9: f(28, " st", 1),
            s10: f(29, " st", 1),
            s11: f(30, " st", 1),
            s12: f(31, " st", 1),
            s13: f(32, " st", 1),
            s14: f(33, " st", 1),
            s15: f(34, " st", 1),
            s16: f(35, " st", 1),
            pattern: int(36),
            accent: int(37),
            slide: int(38),
            quantize: EnumParam::new(PARAMS[39].name, QuantizeP::V0),
            slew: f(40, " %", 0),
            lfo_shape: EnumParam::new(PARAMS[41].name, ShapeP::V1),
            contour: f(42, " %", 0),
            decay: f(43, " ms", 0),
            accent_depth: f(44, " %", 0),
            env_amt: f(45, " %", 0),
            env_dest: EnumParam::new(PARAMS[46].name, EnvDestP::V0),
            env_sens: f(47, " %", 0),
            env_att: f(48, " ms", 0),
            env_rel: f(49, " ms", 0),
            stereo_phase: f(50, " °", 0),
            bypass: BoolParam::new(PARAMS[51].name, false).make_bypass(),
            hold: BoolParam::new(PARAMS[52].name, false),
            step: FloatParam::new("Step", 0.0, FloatRange::Linear { min: 0.0, max: 16.0 }).read_only(),
            fc: FloatParam::new("Cutoff Now", 0.0, FloatRange::Linear { min: 0.0, max: 20000.0 }).with_unit(" Hz").read_only(),
        }
    }
}

impl SfParams {
    fn settings(&self) -> Settings {
        Settings {
            v: [
                self.cutoff.value(),
                self.reso.value(),
                self.depth.value(),
                self.mix.value(),
                self.source.value() as usize as f32,
                self.ty.value() as usize as f32,
                self.voice.value() as usize as f32,
                self.poles.value() as usize as f32,
                self.drive.value(),
                self.sing.value() as usize as f32,
                self.level.value(),
                self.bass_keep.value(),
                self.sync.value() as usize as f32,
                self.rate.value(),
                self.steps.value() as f32,
                self.swing.value(),
                self.order.value() as usize as f32,
                self.trigger.value() as usize as f32,
                self.sens.value(),
                if self.restart.value() { 1.0 } else { 0.0 },
                self.s1.value(),
                self.s2.value(),
                self.s3.value(),
                self.s4.value(),
                self.s5.value(),
                self.s6.value(),
                self.s7.value(),
                self.s8.value(),
                self.s9.value(),
                self.s10.value(),
                self.s11.value(),
                self.s12.value(),
                self.s13.value(),
                self.s14.value(),
                self.s15.value(),
                self.s16.value(),
                self.pattern.value() as f32,
                self.accent.value() as f32,
                self.slide.value() as f32,
                self.quantize.value() as usize as f32,
                self.slew.value(),
                self.lfo_shape.value() as usize as f32,
                self.contour.value(),
                self.decay.value(),
                self.accent_depth.value(),
                self.env_amt.value(),
                self.env_dest.value() as usize as f32,
                self.env_sens.value(),
                self.env_att.value(),
                self.env_rel.value(),
                self.stereo_phase.value(),
                if self.bypass.value() { 1.0 } else { 0.0 },
                if self.hold.value() { 1.0 } else { 0.0 },
            ],
        }
    }
}

pub struct GfxSeqFilter {
    params: Arc<SfParams>,
    dsp: SeqFilter,
}

impl Default for GfxSeqFilter {
    fn default() -> Self {
        Self { params: Arc::new(SfParams::default()), dsp: SeqFilter::new() }
    }
}

impl Plugin for GfxSeqFilter {
    const NAME: &'static str = "GoleM FX Seq Filter";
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
        gfx_ui::editor(self.params.clone(), gfx_ui::bundle!("gfx-seqfilter"))
    }

    fn initialize(&mut self, layout: &AudioIOLayout, config: &BufferConfig, _ctx: &mut impl InitContext<Self>) -> bool {
        let channels = layout.main_output_channels.map_or(1, |c| c.get() as usize);
        self.dsp.prepare(config.sample_rate, config.max_buffer_size as usize, channels);
        self.dsp.set(self.params.settings());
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
        }
        let t = ctx.transport();
        self.dsp.set_transport(TransportInfo { tempo: t.tempo, pos_beats: t.pos_beats(), playing: t.playing });
        self.dsp.process(buffer.as_slice());
        let (step, fc) = self.dsp.meters();
        self.params.step.set_output_value(step);
        self.params.fc.set_output_value(fc);
        ProcessStatus::Normal
    }
}

impl Vst3Plugin for GfxSeqFilter {
    const VST3_CLASS_ID: [u8; 16] = *b"GoleMFxSeqFilt01";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Filter];
}

nih_export_vst3!(GfxSeqFilter);
