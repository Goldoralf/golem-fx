// SPDX-License-Identifier: GPL-3.0-or-later
//! The nih-plug wrapper (VST3): mono 1 / 1 first (a voice lane is mono), stereo 2 / 2 second, each with
//! the key (music follow) on its own auxiliary bus of 1 or 2 channels, as gfx-ducker. Linear ranges only
//! (golem contract). `bypass` is the VST3 bypass parameter; `freeze` is a gesture. Zero latency.
//! `ride`, `loud` and `state` are read-only meters.

use crate::{Leveler, NP, PARAMS};
use gfx_dsp::Effect;
use nih_plug::prelude::*;
use std::sync::Arc;

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
enum DetectP {
    #[id = "voice"]
    #[name = "Voice"]
    Voice,
    #[id = "level"]
    #[name = "Level"]
    Level,
}

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
enum PauseP {
    #[id = "hold"]
    #[name = "Hold"]
    Hold,
    #[id = "return"]
    #[name = "Return"]
    Return,
}

fn f(i: usize, unit: &'static str, decimals: usize) -> FloatParam {
    let pi = PARAMS[i];
    FloatParam::new(pi.name, pi.default, FloatRange::Linear { min: pi.min, max: pi.max })
        .with_unit(unit)
        .with_value_to_string(formatters::v2s_f32_rounded(decimals))
}

#[derive(Params)]
struct LevelerParams {
    #[id = "target"]
    target: FloatParam,
    #[id = "time"]
    time: FloatParam,
    #[id = "boost"]
    boost: FloatParam,
    #[id = "cut"]
    cut: FloatParam,
    #[id = "detect"]
    detect: EnumParam<DetectP>,
    #[id = "freeze"]
    freeze: BoolParam,
    #[id = "amount"]
    amount: FloatParam,
    #[id = "cut_rate"]
    cut_rate: FloatParam,
    #[id = "catch"]
    catch: FloatParam,
    #[id = "pause"]
    pause: EnumParam<PauseP>,
    #[id = "integ"]
    integ: FloatParam,
    #[id = "window"]
    window: FloatParam,
    #[id = "floor"]
    floor: FloatParam,
    #[id = "voicing"]
    voicing: FloatParam,
    #[id = "hpf"]
    hpf: FloatParam,
    #[id = "music"]
    music: FloatParam,
    #[id = "above"]
    above: FloatParam,
    #[id = "output"]
    output: FloatParam,
    #[id = "bypass"]
    bypass: BoolParam,
    /// Read-only meters (golem contract): the applied ride (dB, bipolar), the voice loudness being
    /// levelled (LUFS) and voice active (0 / 1).
    #[id = "ride"]
    ride: FloatParam,
    #[id = "loud"]
    loud: FloatParam,
    #[id = "state"]
    state: FloatParam,
}

impl Default for LevelerParams {
    fn default() -> Self {
        Self {
            target: f(0, " LUFS", 1),
            time: f(1, " ms", 0),
            boost: f(2, " dB", 1),
            cut: f(3, " dB", 1),
            detect: EnumParam::new("Detect", DetectP::Voice),
            freeze: BoolParam::new("Freeze", false),
            amount: f(6, " %", 0),
            cut_rate: f(7, " %", 0),
            catch: f(8, " %", 0),
            pause: EnumParam::new("In Pauses", PauseP::Hold),
            integ: f(10, " ms", 0),
            window: f(11, " dB", 1),
            floor: f(12, " LUFS", 1),
            voicing: f(13, " %", 0),
            hpf: f(14, " Hz", 0),
            music: f(15, " %", 0),
            above: f(16, " LU", 1),
            output: f(17, " dB", 1),
            bypass: BoolParam::new("Bypass", false).make_bypass(),
            ride: FloatParam::new("Ride", 0.0, FloatRange::Linear { min: -24.0, max: 24.0 })
                .with_unit(" dB")
                .with_value_to_string(formatters::v2s_f32_rounded(1))
                .read_only(),
            loud: FloatParam::new("Voice Loudness", -18.0, FloatRange::Linear { min: -70.0, max: 0.0 })
                .with_unit(" LUFS")
                .with_value_to_string(formatters::v2s_f32_rounded(1))
                .read_only(),
            state: FloatParam::new("Voice", 0.0, FloatRange::Linear { min: 0.0, max: 1.0 }).read_only(),
        }
    }
}

impl LevelerParams {
    fn values(&self) -> [f32; NP] {
        let b = |v: bool| if v { 1.0 } else { 0.0 };
        [
            self.target.value(),
            self.time.value(),
            self.boost.value(),
            self.cut.value(),
            self.detect.value() as usize as f32,
            b(self.freeze.value()),
            self.amount.value(),
            self.cut_rate.value(),
            self.catch.value(),
            self.pause.value() as usize as f32,
            self.integ.value(),
            self.window.value(),
            self.floor.value(),
            self.voicing.value(),
            self.hpf.value(),
            self.music.value(),
            self.above.value(),
            self.output.value(),
            b(self.bypass.value()),
        ]
    }
}

pub struct GfxLeveler {
    params: Arc<LevelerParams>,
    dsp: Leveler,
    last: [f32; NP],
}

impl Default for GfxLeveler {
    fn default() -> Self {
        Self { params: Arc::new(LevelerParams::default()), dsp: Leveler::new(), last: [f32::NAN; NP] }
    }
}

impl GfxLeveler {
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

impl Plugin for GfxLeveler {
    const NAME: &'static str = "GoleM FX Leveler";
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
            aux_input_ports: &[new_nonzero_u32(2)],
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
        gfx_ui::editor(self.params.clone(), gfx_ui::bundle!("gfx-leveler"))
    }

    fn initialize(&mut self, layout: &AudioIOLayout, config: &BufferConfig, _ctx: &mut impl InitContext<Self>) -> bool {
        let channels = layout.main_output_channels.map_or(1, |c| c.get() as usize);
        self.sync(true);
        self.dsp.prepare(config.sample_rate, config.max_buffer_size as usize, channels);
        self.dsp.reset();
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
                let k1: &[f32] = &k[k.len().min(2) - 1][..];
                let keys = [k0, k1];
                self.dsp.process_with_key(buffer.as_slice(), Some(&keys[..k.len().min(2)]));
            }
            _ => self.dsp.process_with_key(buffer.as_slice(), None),
        }
        self.params.ride.set_output_value(self.dsp.ride_db());
        self.params.loud.set_output_value(self.dsp.loud_lufs().clamp(-70.0, 0.0));
        self.params.state.set_output_value(if self.dsp.voice_state() { 1.0 } else { 0.0 });
        ProcessStatus::Normal
    }
}

impl Vst3Plugin for GfxLeveler {
    const VST3_CLASS_ID: [u8; 16] = *b"GoleMFxLevelr001";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Dynamics];
}

nih_export_vst3!(GfxLeveler);
