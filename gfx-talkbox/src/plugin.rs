// SPDX-License-Identifier: GPL-3.0-or-later
//! The nih-plug wrapper (VST3): mono 1 / 1 first, stereo 2 / 2 second (both channels on the same mouth, picks
//! detected on the mid). Linear ranges only (golem contract). `bypass` is the VST3 bypass parameter; `hold` a
//! footswitch gesture, never stored on. `points` is an integer. Latency 0. Read-only meters `talk_pos`
//! (Mouth Position, 0 – 100 %) and `state` (0 disengaged by auto-engage, 1 talking). Generated from PARAMS
//! (same order and ids).

use crate::{p, Settings, Talkbox, TABLE as PARAMS};
use gfx_dsp::transport::TransportInfo;
use gfx_dsp::Effect;
use nih_plug::prelude::*;
use std::sync::Arc;

gfx_dsp::sync_param_enum!();

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
enum PathP {
    #[id = "wow"]
    #[name = "Wow"]
    V0,
    #[id = "yeah"]
    #[name = "Yeah"]
    V1,
    #[id = "ooh_aah_ee"]
    #[name = "Ooh-Aah-Ee"]
    V2,
    #[id = "mwah"]
    #[name = "Mwah"]
    V3,
    #[id = "oy"]
    #[name = "Oy"]
    V4,
    #[id = "why"]
    #[name = "Why"]
    V5,
    #[id = "ee_oh"]
    #[name = "Ee-Oh"]
    V6,
    #[id = "custom"]
    #[name = "Custom"]
    V7,
}

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
enum SourceP {
    #[id = "pedal"]
    #[name = "Pedal"]
    V0,
    #[id = "envelope"]
    #[name = "Envelope"]
    V1,
    #[id = "lfo"]
    #[name = "LFO"]
    V2,
    #[id = "pick"]
    #[name = "Pick"]
    V3,
}

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
enum MouthP {
    #[id = "man"]
    #[name = "Man"]
    V0,
    #[id = "woman"]
    #[name = "Woman"]
    V1,
    #[id = "child"]
    #[name = "Child"]
    V2,
}

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
enum VowelP {
    #[id = "oo"]
    #[name = "OO"]
    V0,
    #[id = "uu"]
    #[name = "UU"]
    V1,
    #[id = "oh"]
    #[name = "OH"]
    V2,
    #[id = "aw"]
    #[name = "AW"]
    V3,
    #[id = "ah"]
    #[name = "AH"]
    V4,
    #[id = "uh"]
    #[name = "UH"]
    V5,
    #[id = "ae"]
    #[name = "AE"]
    V6,
    #[id = "eh"]
    #[name = "EH"]
    V7,
    #[id = "ih"]
    #[name = "IH"]
    V8,
    #[id = "ee"]
    #[name = "EE"]
    V9,
    #[id = "er"]
    #[name = "ER"]
    V10,
    #[id = "closed"]
    #[name = "Closed"]
    V11,
}

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
enum PickShapeP {
    #[id = "rise"]
    #[name = "Rise"]
    V0,
    #[id = "rise_fall"]
    #[name = "Rise-Fall"]
    V1,
    #[id = "fall"]
    #[name = "Fall"]
    V2,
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
struct TalkboxParams {
    #[id = "talk"]
    talk: FloatParam,
    #[id = "q"]
    q: FloatParam,
    #[id = "tube"]
    tube: FloatParam,
    #[id = "drive"]
    drive: FloatParam,
    #[id = "path"]
    path: EnumParam<PathP>,
    #[id = "source"]
    source: EnumParam<SourceP>,
    #[id = "mouth"]
    mouth: EnumParam<MouthP>,
    #[id = "formant"]
    formant: FloatParam,
    #[id = "points"]
    points: IntParam,
    #[id = "v1"]
    v1: EnumParam<VowelP>,
    #[id = "v2"]
    v2: EnumParam<VowelP>,
    #[id = "v3"]
    v3: EnumParam<VowelP>,
    #[id = "v4"]
    v4: EnumParam<VowelP>,
    #[id = "depth"]
    depth: FloatParam,
    #[id = "env_sens"]
    env_sens: FloatParam,
    #[id = "env_att"]
    env_att: FloatParam,
    #[id = "env_rel"]
    env_rel: FloatParam,
    #[id = "rate"]
    rate: FloatParam,
    #[id = "sync"]
    sync: EnumParam<SyncParam>,
    #[id = "sens"]
    sens: FloatParam,
    #[id = "pick_shape"]
    pick_shape: EnumParam<PickShapeP>,
    #[id = "glide"]
    glide: FloatParam,
    #[id = "length"]
    length: FloatParam,
    #[id = "even"]
    even: FloatParam,
    #[id = "auto_engage"]
    auto_engage: BoolParam,
    #[id = "engage_pos"]
    engage_pos: FloatParam,
    #[id = "engage_wait"]
    engage_wait: FloatParam,
    #[id = "mix"]
    mix: FloatParam,
    #[id = "bass_keep"]
    bass_keep: FloatParam,
    #[id = "level"]
    level: FloatParam,
    #[id = "bypass"]
    bypass: BoolParam,
    #[id = "hold"]
    hold: BoolParam,
    #[id = "talk_pos"]
    talk_pos: FloatParam,
    #[id = "state"]
    state: FloatParam,
}

impl Default for TalkboxParams {
    fn default() -> Self {
        Self {
            talk: f(0, " %", 0),
            q: f(1, " %", 0),
            tube: f(2, " %", 0),
            drive: f(3, " %", 0),
            path: EnumParam::new(PARAMS[4].name, PathP::V0),
            source: EnumParam::new(PARAMS[5].name, SourceP::V0),
            mouth: EnumParam::new(PARAMS[6].name, MouthP::V0),
            formant: f(7, " st", 1),
            points: int(8),
            v1: EnumParam::new(PARAMS[9].name, VowelP::V0),
            v2: EnumParam::new(PARAMS[10].name, VowelP::V4),
            v3: EnumParam::new(PARAMS[11].name, VowelP::V9),
            v4: EnumParam::new(PARAMS[12].name, VowelP::V9),
            depth: f(13, " %", 0),
            env_sens: f(14, " %", 0),
            env_att: f(15, " ms", 0),
            env_rel: f(16, " ms", 0),
            rate: f(17, " Hz", 2),
            sync: EnumParam::new(PARAMS[18].name, SyncParam::Off),
            sens: f(19, " %", 0),
            pick_shape: EnumParam::new(PARAMS[20].name, PickShapeP::V1),
            glide: f(21, " ms", 0),
            length: f(24, " m", 2),
            even: f(25, " %", 0),
            auto_engage: BoolParam::new(PARAMS[26].name, false),
            engage_pos: f(27, " %", 1),
            engage_wait: f(28, " ms", 0),
            mix: f(29, " %", 0),
            bass_keep: f(30, " Hz", 0),
            level: f(31, " dB", 1),
            bypass: BoolParam::new(PARAMS[32].name, false).make_bypass(),
            hold: BoolParam::new(PARAMS[33].name, false),
            talk_pos: FloatParam::new("Mouth Position", 50.0, FloatRange::Linear { min: 0.0, max: 100.0 }).with_unit(" %").read_only(),
            state: FloatParam::new("State", 1.0, FloatRange::Linear { min: 0.0, max: 1.0 }).read_only(),
        }
    }
}

fn b(x: bool) -> f32 {
    if x {
        1.0
    } else {
        0.0
    }
}

impl TalkboxParams {
    fn settings(&self) -> Settings {
        Settings {
            v: [
                self.talk.value(),
                self.q.value(),
                self.tube.value(),
                self.drive.value(),
                self.path.value() as usize as f32,
                self.source.value() as usize as f32,
                self.mouth.value() as usize as f32,
                self.formant.value(),
                self.points.value() as f32,
                self.v1.value() as usize as f32,
                self.v2.value() as usize as f32,
                self.v3.value() as usize as f32,
                self.v4.value() as usize as f32,
                self.depth.value(),
                self.env_sens.value(),
                self.env_att.value(),
                self.env_rel.value(),
                self.rate.value(),
                self.sync.value() as usize as f32,
                self.sens.value(),
                self.pick_shape.value() as usize as f32,
                self.glide.value(),
                // not offered in v1 (gate (e)): Off, 50 ms
                PARAMS[p::CONSONANT].default,
                PARAMS[p::CONS_TIME].default,
                self.length.value(),
                self.even.value(),
                b(self.auto_engage.value()),
                self.engage_pos.value(),
                self.engage_wait.value(),
                self.mix.value(),
                self.bass_keep.value(),
                self.level.value(),
                b(self.bypass.value()),
                b(self.hold.value()),
            ],
        }
    }
}

pub struct GfxTalkbox {
    params: Arc<TalkboxParams>,
    dsp: Talkbox,
}

impl Default for GfxTalkbox {
    fn default() -> Self {
        Self { params: Arc::new(TalkboxParams::default()), dsp: Talkbox::new() }
    }
}

impl Plugin for GfxTalkbox {
    const NAME: &'static str = "GoleM FX Talkbox";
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
        gfx_ui::editor(self.params.clone(), gfx_ui::bundle!("gfx-talkbox"))
    }

    fn initialize(&mut self, layout: &AudioIOLayout, config: &BufferConfig, ctx: &mut impl InitContext<Self>) -> bool {
        let channels = layout.main_output_channels.map_or(1, |c| c.get() as usize);
        self.dsp.prepare(config.sample_rate, config.max_buffer_size as usize, channels);
        self.dsp.set(self.params.settings());
        ctx.set_latency_samples(0);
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
        let (pos, state) = self.dsp.meters();
        self.params.talk_pos.set_output_value(pos);
        self.params.state.set_output_value(state);
        ProcessStatus::Normal
    }
}

impl Vst3Plugin for GfxTalkbox {
    const VST3_CLASS_ID: [u8; 16] = *b"GoleMFxTalkbox01";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Filter];
}

nih_export_vst3!(GfxTalkbox);
