// SPDX-License-Identifier: GPL-3.0-or-later
//! The nih-plug wrapper (VST3): mono 1 / 1 first, stereo 2 / 2 second (README §2.9). Linear ranges
//! only (golem contract). Reported latency 0. `bypass` is the VST3 bypass parameter. `gr` (the
//! compressor's gain reduction) and `state` (0 silent · 1 attack / hold · 2 decay · 3 lengthened) are
//! read-only meters. Generated from PARAMS (same order and ids).

use crate::{Upright, NP, PARAMS};
use gfx_dsp::Effect;
use nih_plug::prelude::*;
use std::sync::Arc;

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
enum ModelP {
    #[id = "upright"]
    #[name = "Upright"]
    Upright,
    #[id = "gut-upright"]
    #[name = "Gut Upright"]
    GutUpright,
    #[id = "fretless"]
    #[name = "Fretless"]
    Fretless,
    #[id = "fretless-flat"]
    #[name = "Fretless Flat"]
    FretlessFlat,
    #[id = "acoustic-bass"]
    #[name = "Acoustic Bass"]
    AcousticBass,
    #[id = "muted"]
    #[name = "Muted"]
    Muted,
}

/// gfx-acoustic's pickups, in its order.
#[derive(Enum, Debug, PartialEq, Clone, Copy)]
enum PickupP {
    #[id = "single-coil"]
    #[name = "Single Coil"]
    SingleCoil,
    #[id = "humbucker"]
    #[name = "Humbucker"]
    Humbucker,
    #[id = "p-90"]
    #[name = "P-90"]
    P90,
    #[id = "active"]
    #[name = "Active"]
    Active,
    #[id = "piezo"]
    #[name = "Piezo"]
    Piezo,
}

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
enum PosP {
    #[id = "neck"]
    #[name = "Neck"]
    Neck,
    #[id = "middle"]
    #[name = "Middle"]
    Middle,
    #[id = "bridge"]
    #[name = "Bridge"]
    Bridge,
    #[id = "neck-middle"]
    #[name = "Neck + Middle"]
    NeckMiddle,
    #[id = "middle-bridge"]
    #[name = "Middle + Bridge"]
    MiddleBridge,
    #[id = "neck-bridge"]
    #[name = "Neck + Bridge"]
    NeckBridge,
}

fn f(i: usize, unit: &'static str, decimals: usize) -> FloatParam {
    let pi = PARAMS[i];
    FloatParam::new(pi.name, pi.default, FloatRange::Linear { min: pi.min, max: pi.max })
        .with_unit(unit)
        .with_value_to_string(formatters::v2s_f32_rounded(decimals))
}

#[derive(Params)]
struct UprightParams {
    #[id = "model"]
    model: EnumParam<ModelP>,
    #[id = "growl"]
    growl: FloatParam,
    #[id = "decay"]
    decay: FloatParam,
    #[id = "body"]
    body: FloatParam,
    #[id = "attack"]
    attack: FloatParam,
    #[id = "mix"]
    mix: FloatParam,
    #[id = "pickup"]
    pickup: EnumParam<PickupP>,
    #[id = "pickup_pos"]
    pickup_pos: EnumParam<PosP>,
    #[id = "low_note"]
    low_note: FloatParam,
    #[id = "sens"]
    sens: FloatParam,
    #[id = "legato"]
    legato: FloatParam,
    #[id = "floor"]
    floor: FloatParam,
    #[id = "growl_pitch"]
    growl_pitch: FloatParam,
    #[id = "growl_speed"]
    growl_speed: FloatParam,
    #[id = "top"]
    top: FloatParam,
    #[id = "size"]
    size: FloatParam,
    #[id = "piezo"]
    piezo: FloatParam,
    #[id = "slap"]
    slap: FloatParam,
    #[id = "low_cut"]
    low_cut: FloatParam,
    #[id = "comp"]
    comp: FloatParam,
    #[id = "width"]
    width: FloatParam,
    #[id = "level"]
    level: FloatParam,
    #[id = "bypass"]
    bypass: BoolParam,
    /// Read-only meter (golem contract): the compressor's gain reduction.
    #[id = "gr"]
    gr: FloatParam,
    /// Read-only meter: the note shaper's state.
    #[id = "state"]
    state: FloatParam,
}

impl Default for UprightParams {
    fn default() -> Self {
        Self {
            model: EnumParam::new("Model", ModelP::Upright),
            growl: f(1, " %", 0),
            decay: f(2, " %", 0),
            body: f(3, " %", 0),
            attack: f(4, " %", 0),
            mix: f(5, " %", 0),
            pickup: EnumParam::new("Pickup", PickupP::SingleCoil),
            pickup_pos: EnumParam::new("Pickup Position", PosP::Neck),
            low_note: f(8, " Hz", 1),
            sens: f(9, " %", 0),
            legato: f(10, " %", 0),
            floor: f(11, " dB", 0),
            growl_pitch: f(12, " %", 0),
            growl_speed: f(13, " %", 0),
            top: f(14, " %", 0),
            size: f(15, " %", 0),
            piezo: f(16, " %", 0),
            slap: f(17, " %", 0),
            low_cut: f(18, " Hz", 0),
            comp: f(19, " %", 0),
            width: f(20, " %", 0),
            level: f(21, " dB", 1),
            bypass: BoolParam::new("Bypass", false).make_bypass(),
            gr: FloatParam::new("Comp GR", 0.0, FloatRange::Linear { min: 0.0, max: 30.0 })
                .with_unit(" dB")
                .with_value_to_string(formatters::v2s_f32_rounded(1))
                .read_only(),
            state: FloatParam::new("Note State", 0.0, FloatRange::Linear { min: 0.0, max: 3.0 }).read_only(),
        }
    }
}

impl UprightParams {
    fn values(&self) -> [f32; NP] {
        let b = |v: bool| if v { 1.0 } else { 0.0 };
        [
            self.model.value() as usize as f32,
            self.growl.value(),
            self.decay.value(),
            self.body.value(),
            self.attack.value(),
            self.mix.value(),
            self.pickup.value() as usize as f32,
            self.pickup_pos.value() as usize as f32,
            self.low_note.value(),
            self.sens.value(),
            self.legato.value(),
            self.floor.value(),
            self.growl_pitch.value(),
            self.growl_speed.value(),
            self.top.value(),
            self.size.value(),
            self.piezo.value(),
            self.slap.value(),
            self.low_cut.value(),
            self.comp.value(),
            self.width.value(),
            self.level.value(),
            b(self.bypass.value()),
        ]
    }
}

pub struct GfxUpright {
    params: Arc<UprightParams>,
    dsp: Upright,
    last: [f32; NP],
}

impl Default for GfxUpright {
    fn default() -> Self {
        Self { params: Arc::new(UprightParams::default()), dsp: Upright::new(), last: [f32::NAN; NP] }
    }
}

impl GfxUpright {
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

impl Plugin for GfxUpright {
    const NAME: &'static str = "GoleM FX Upright";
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
        gfx_ui::editor(self.params.clone(), gfx_ui::bundle!("gfx-upright"))
    }

    fn initialize(&mut self, layout: &AudioIOLayout, config: &BufferConfig, _ctx: &mut impl InitContext<Self>) -> bool {
        let channels = layout.main_output_channels.map_or(1, |c| c.get() as usize);
        self.sync(true);
        // the body kernels are resampled to the host rate here, never in process
        self.dsp.prepare(config.sample_rate, config.max_buffer_size as usize, channels);
        true
    }

    fn reset(&mut self) {
        self.sync(true);
        self.dsp.reset();
    }

    fn process(&mut self, buffer: &mut Buffer, _aux: &mut AuxiliaryBuffers, _ctx: &mut impl ProcessContext<Self>) -> ProcessStatus {
        self.sync(false);
        self.dsp.process(buffer.as_slice());
        self.params.gr.set_output_value(self.dsp.gain_reduction_db().clamp(0.0, 30.0));
        self.params.state.set_output_value(self.dsp.state());
        ProcessStatus::Normal
    }
}

impl Vst3Plugin for GfxUpright {
    const VST3_CLASS_ID: [u8; 16] = *b"GoleMFxUpright01";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx];
}

nih_export_vst3!(GfxUpright);
