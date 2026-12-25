// SPDX-License-Identifier: GPL-3.0-or-later
//! The nih-plug wrapper (VST3): mono 1 / 1 first (a dynamic EQ before an amp must not turn the lane
//! stereo), stereo 2 / 2 second, each with a mono key on its own auxiliary bus (the lane's DI in golem).
//! Linear ranges only (golem contract). `bypass` is the VST3 bypass parameter (a 10 ms crossfade, no
//! tail). Zero latency. Read-only meters `b1_dyn` … `b4_dyn` and `gr` through the fork's output
//! parameters. Generated from PARAMS (same order and ids).

use crate::{DynEq, NP, PARAMS};
use gfx_dsp::Effect;
use nih_plug::prelude::*;
use std::sync::Arc;

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
enum ShapeP {
    #[id = "off"]
    #[name = "Off"]
    Off,
    #[id = "bell"]
    #[name = "Bell"]
    Bell,
    #[id = "low-shelf"]
    #[name = "Low Shelf"]
    LowShelf,
    #[id = "high-shelf"]
    #[name = "High Shelf"]
    HighShelf,
}

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
enum ModeP {
    #[id = "cut-above"]
    #[name = "Cut Above"]
    CutAbove,
    #[id = "lift-below"]
    #[name = "Lift Below"]
    LiftBelow,
    #[id = "boost-above"]
    #[name = "Boost Above"]
    BoostAbove,
    #[id = "cut-below"]
    #[name = "Cut Below"]
    CutBelow,
}

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
enum SourceP {
    #[id = "band"]
    #[name = "Band"]
    Band,
    #[id = "wide"]
    #[name = "Wide"]
    Wide,
    #[id = "key-band"]
    #[name = "Key Band"]
    KeyBand,
    #[id = "key-wide"]
    #[name = "Key Wide"]
    KeyWide,
}

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
enum DetectP {
    #[id = "relative"]
    #[name = "Relative"]
    Relative,
    #[id = "absolute"]
    #[name = "Absolute"]
    Absolute,
}

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
enum AuditionP {
    #[id = "off"]
    #[name = "Off"]
    Off,
    #[id = "band-1"]
    #[name = "Band 1"]
    Band1,
    #[id = "band-2"]
    #[name = "Band 2"]
    Band2,
    #[id = "band-3"]
    #[name = "Band 3"]
    Band3,
    #[id = "band-4"]
    #[name = "Band 4"]
    Band4,
}

fn f(i: usize, unit: &'static str, decimals: usize) -> FloatParam {
    let pi = PARAMS[i];
    FloatParam::new(pi.name, pi.default, FloatRange::Linear { min: pi.min, max: pi.max })
        .with_unit(unit)
        .with_value_to_string(formatters::v2s_f32_rounded(decimals))
}

fn meter(name: &str, min: f32, max: f32) -> FloatParam {
    FloatParam::new(name, 0.0, FloatRange::Linear { min, max })
        .with_unit(" dB")
        .with_value_to_string(formatters::v2s_f32_rounded(1))
        .read_only()
}

#[derive(Params)]
struct DynEqParams {
    #[id = "amount"]
    amount: FloatParam,
    #[id = "sens"]
    sens: FloatParam,
    #[id = "time"]
    time: FloatParam,
    #[id = "level"]
    level: FloatParam,
    #[id = "b1_shape"]
    b1_shape: EnumParam<ShapeP>,
    #[id = "b1_freq"]
    b1_freq: FloatParam,
    #[id = "b1_q"]
    b1_q: FloatParam,
    #[id = "b1_gain"]
    b1_gain: FloatParam,
    #[id = "b1_mode"]
    b1_mode: EnumParam<ModeP>,
    #[id = "b1_thresh"]
    b1_thresh: FloatParam,
    #[id = "b1_ratio"]
    b1_ratio: FloatParam,
    #[id = "b1_range"]
    b1_range: FloatParam,
    #[id = "b1_attack"]
    b1_attack: FloatParam,
    #[id = "b1_release"]
    b1_release: FloatParam,
    #[id = "b1_sc"]
    b1_sc: EnumParam<SourceP>,
    #[id = "b2_shape"]
    b2_shape: EnumParam<ShapeP>,
    #[id = "b2_freq"]
    b2_freq: FloatParam,
    #[id = "b2_q"]
    b2_q: FloatParam,
    #[id = "b2_gain"]
    b2_gain: FloatParam,
    #[id = "b2_mode"]
    b2_mode: EnumParam<ModeP>,
    #[id = "b2_thresh"]
    b2_thresh: FloatParam,
    #[id = "b2_ratio"]
    b2_ratio: FloatParam,
    #[id = "b2_range"]
    b2_range: FloatParam,
    #[id = "b2_attack"]
    b2_attack: FloatParam,
    #[id = "b2_release"]
    b2_release: FloatParam,
    #[id = "b2_sc"]
    b2_sc: EnumParam<SourceP>,
    #[id = "b3_shape"]
    b3_shape: EnumParam<ShapeP>,
    #[id = "b3_freq"]
    b3_freq: FloatParam,
    #[id = "b3_q"]
    b3_q: FloatParam,
    #[id = "b3_gain"]
    b3_gain: FloatParam,
    #[id = "b3_mode"]
    b3_mode: EnumParam<ModeP>,
    #[id = "b3_thresh"]
    b3_thresh: FloatParam,
    #[id = "b3_ratio"]
    b3_ratio: FloatParam,
    #[id = "b3_range"]
    b3_range: FloatParam,
    #[id = "b3_attack"]
    b3_attack: FloatParam,
    #[id = "b3_release"]
    b3_release: FloatParam,
    #[id = "b3_sc"]
    b3_sc: EnumParam<SourceP>,
    #[id = "b4_shape"]
    b4_shape: EnumParam<ShapeP>,
    #[id = "b4_freq"]
    b4_freq: FloatParam,
    #[id = "b4_q"]
    b4_q: FloatParam,
    #[id = "b4_gain"]
    b4_gain: FloatParam,
    #[id = "b4_mode"]
    b4_mode: EnumParam<ModeP>,
    #[id = "b4_thresh"]
    b4_thresh: FloatParam,
    #[id = "b4_ratio"]
    b4_ratio: FloatParam,
    #[id = "b4_range"]
    b4_range: FloatParam,
    #[id = "b4_attack"]
    b4_attack: FloatParam,
    #[id = "b4_release"]
    b4_release: FloatParam,
    #[id = "b4_sc"]
    b4_sc: EnumParam<SourceP>,
    #[id = "detect"]
    detect: EnumParam<DetectP>,
    #[id = "knee"]
    knee: FloatParam,
    #[id = "guard"]
    guard: FloatParam,
    #[id = "link"]
    link: FloatParam,
    #[id = "audition"]
    audition: EnumParam<AuditionP>,
    #[id = "delta"]
    delta: BoolParam,
    #[id = "bypass"]
    bypass: BoolParam,
    /// Read-only meters (golem contract): each band's dynamic gain (dB, signed: + = boost) and the largest
    /// dynamic cut of any band (dB, ≥ 0).
    #[id = "b1_dyn"]
    b1_dyn: FloatParam,
    #[id = "b2_dyn"]
    b2_dyn: FloatParam,
    #[id = "b3_dyn"]
    b3_dyn: FloatParam,
    #[id = "b4_dyn"]
    b4_dyn: FloatParam,
    #[id = "gr"]
    gr: FloatParam,
}

impl Default for DynEqParams {
    fn default() -> Self {
        Self {
            amount: f(0, " %", 0),
            sens: f(1, " dB", 1),
            time: f(2, " %", 0),
            level: f(3, " dB", 1),
            b1_shape: EnumParam::new(PARAMS[4].name, ShapeP::Bell),
            b1_freq: f(5, " Hz", 0),
            b1_q: f(6, "", 2),
            b1_gain: f(7, " dB", 1),
            b1_mode: EnumParam::new(PARAMS[8].name, ModeP::CutAbove),
            b1_thresh: f(9, " dB", 1),
            b1_ratio: f(10, ":1", 1),
            b1_range: f(11, " dB", 1),
            b1_attack: f(12, " ms", 1),
            b1_release: f(13, " ms", 0),
            b1_sc: EnumParam::new(PARAMS[14].name, SourceP::Band),
            b2_shape: EnumParam::new(PARAMS[15].name, ShapeP::Bell),
            b2_freq: f(16, " Hz", 0),
            b2_q: f(17, "", 2),
            b2_gain: f(18, " dB", 1),
            b2_mode: EnumParam::new(PARAMS[19].name, ModeP::CutAbove),
            b2_thresh: f(20, " dB", 1),
            b2_ratio: f(21, ":1", 1),
            b2_range: f(22, " dB", 1),
            b2_attack: f(23, " ms", 1),
            b2_release: f(24, " ms", 0),
            b2_sc: EnumParam::new(PARAMS[25].name, SourceP::Band),
            b3_shape: EnumParam::new(PARAMS[26].name, ShapeP::Bell),
            b3_freq: f(27, " Hz", 0),
            b3_q: f(28, "", 2),
            b3_gain: f(29, " dB", 1),
            b3_mode: EnumParam::new(PARAMS[30].name, ModeP::CutAbove),
            b3_thresh: f(31, " dB", 1),
            b3_ratio: f(32, ":1", 1),
            b3_range: f(33, " dB", 1),
            b3_attack: f(34, " ms", 1),
            b3_release: f(35, " ms", 0),
            b3_sc: EnumParam::new(PARAMS[36].name, SourceP::Band),
            b4_shape: EnumParam::new(PARAMS[37].name, ShapeP::HighShelf),
            b4_freq: f(38, " Hz", 0),
            b4_q: f(39, "", 2),
            b4_gain: f(40, " dB", 1),
            b4_mode: EnumParam::new(PARAMS[41].name, ModeP::CutAbove),
            b4_thresh: f(42, " dB", 1),
            b4_ratio: f(43, ":1", 1),
            b4_range: f(44, " dB", 1),
            b4_attack: f(45, " ms", 1),
            b4_release: f(46, " ms", 0),
            b4_sc: EnumParam::new(PARAMS[47].name, SourceP::Band),
            detect: EnumParam::new(PARAMS[48].name, DetectP::Relative),
            knee: f(49, " dB", 1),
            guard: f(50, " dBFS", 0),
            link: f(51, " %", 0),
            audition: EnumParam::new(PARAMS[52].name, AuditionP::Off),
            delta: BoolParam::new(PARAMS[53].name, false),
            bypass: BoolParam::new(PARAMS[54].name, false).make_bypass(),
            b1_dyn: meter("Band 1 Dynamics", -30.0, 30.0),
            b2_dyn: meter("Band 2 Dynamics", -30.0, 30.0),
            b3_dyn: meter("Band 3 Dynamics", -30.0, 30.0),
            b4_dyn: meter("Band 4 Dynamics", -30.0, 30.0),
            gr: meter("Gain Reduction", 0.0, 30.0),
        }
    }
}

impl DynEqParams {
    fn values(&self) -> [f32; NP] {
        let b = |v: bool| if v { 1.0 } else { 0.0 };
        [
            self.amount.value(),
            self.sens.value(),
            self.time.value(),
            self.level.value(),
            self.b1_shape.value() as usize as f32,
            self.b1_freq.value(),
            self.b1_q.value(),
            self.b1_gain.value(),
            self.b1_mode.value() as usize as f32,
            self.b1_thresh.value(),
            self.b1_ratio.value(),
            self.b1_range.value(),
            self.b1_attack.value(),
            self.b1_release.value(),
            self.b1_sc.value() as usize as f32,
            self.b2_shape.value() as usize as f32,
            self.b2_freq.value(),
            self.b2_q.value(),
            self.b2_gain.value(),
            self.b2_mode.value() as usize as f32,
            self.b2_thresh.value(),
            self.b2_ratio.value(),
            self.b2_range.value(),
            self.b2_attack.value(),
            self.b2_release.value(),
            self.b2_sc.value() as usize as f32,
            self.b3_shape.value() as usize as f32,
            self.b3_freq.value(),
            self.b3_q.value(),
            self.b3_gain.value(),
            self.b3_mode.value() as usize as f32,
            self.b3_thresh.value(),
            self.b3_ratio.value(),
            self.b3_range.value(),
            self.b3_attack.value(),
            self.b3_release.value(),
            self.b3_sc.value() as usize as f32,
            self.b4_shape.value() as usize as f32,
            self.b4_freq.value(),
            self.b4_q.value(),
            self.b4_gain.value(),
            self.b4_mode.value() as usize as f32,
            self.b4_thresh.value(),
            self.b4_ratio.value(),
            self.b4_range.value(),
            self.b4_attack.value(),
            self.b4_release.value(),
            self.b4_sc.value() as usize as f32,
            self.detect.value() as usize as f32,
            self.knee.value(),
            self.guard.value(),
            self.link.value(),
            self.audition.value() as usize as f32,
            b(self.delta.value()),
            b(self.bypass.value()),
        ]
    }
}

pub struct GfxDynEq {
    params: Arc<DynEqParams>,
    dsp: DynEq,
    last: [f32; NP],
}

impl Default for GfxDynEq {
    fn default() -> Self {
        Self { params: Arc::new(DynEqParams::default()), dsp: DynEq::new(), last: [f32::NAN; NP] }
    }
}

impl GfxDynEq {
    fn sync(&mut self, force: bool) {
        let v = self.params.values();
        for (k, p) in PARAMS.iter().enumerate() {
            if force || v[k] != self.last[k] {
                self.last[k] = v[k];
                self.dsp.set_param(p.id, v[k]);
            }
        }
    }
}

impl Plugin for GfxDynEq {
    const NAME: &'static str = "GoleM FX Dynamic EQ";
    const VENDOR: &'static str = "GoleM";
    const URL: &'static str = "https://golem.fm";
    const EMAIL: &'static str = "contact@golem.fm";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(1),
            main_output_channels: NonZeroU32::new(1),
            aux_input_ports: &[new_nonzero_u32(1)],
            names: PortNames { aux_inputs: &["Key"], ..PortNames::const_default() },
            ..AudioIOLayout::const_default()
        },
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            aux_input_ports: &[new_nonzero_u32(1)],
            names: PortNames { aux_inputs: &["Key"], ..PortNames::const_default() },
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
        gfx_ui::editor(self.params.clone(), gfx_ui::bundle!("gfx-dyneq"))
    }

    fn initialize(&mut self, layout: &AudioIOLayout, config: &BufferConfig, ctx: &mut impl InitContext<Self>) -> bool {
        let channels = layout.main_output_channels.map_or(1, |c| c.get() as usize);
        self.sync(true);
        self.dsp.prepare(config.sample_rate, config.max_buffer_size as usize, channels);
        ctx.set_latency_samples(0);
        true
    }

    fn reset(&mut self) {
        self.sync(true);
        self.dsp.reset();
    }

    fn process(&mut self, buffer: &mut Buffer, aux: &mut AuxiliaryBuffers, _ctx: &mut impl ProcessContext<Self>) -> ProcessStatus {
        self.sync(false);
        let key = aux.inputs.first().map(|b| b.as_slice_immutable());
        match key {
            Some(k) if !k.is_empty() => {
                let k0: &[f32] = &k[0][..];
                let keys = [k0];
                self.dsp.process_with_key(buffer.as_slice(), Some(&keys[..]));
            }
            _ => self.dsp.process_with_key(buffer.as_slice(), None),
        }
        let m = self.dsp.meters();
        self.params.gr.set_output_value(m.gr.clamp(0.0, 30.0));
        for (p, v) in [&self.params.b1_dyn, &self.params.b2_dyn, &self.params.b3_dyn, &self.params.b4_dyn].into_iter().zip(m.dyn_db) {
            p.set_output_value(v.clamp(-30.0, 30.0));
        }
        ProcessStatus::Normal
    }
}

impl Vst3Plugin for GfxDynEq {
    const VST3_CLASS_ID: [u8; 16] = *b"GoleMFxDynEq0001";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Eq, Vst3SubCategory::Dynamics];
}

nih_export_vst3!(GfxDynEq);
