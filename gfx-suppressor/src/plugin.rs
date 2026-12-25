// SPDX-License-Identifier: GPL-3.0-or-later
//! The nih-plug wrapper (VST3), displayed "GoleM FX Anti-Feedback": mono 1 / 1 first, stereo 2 / 2 second
//! (the analysis reads (L + R) / 2, the same notches on both channels). Zero latency. Linear ranges only
//! (golem contract). `bypass` is the VST3 bypass parameter; `learn` (golem's "Ring out" button) and `clear`
//! are gestures. The 27 meters are read-only parameters (golem's fork: `read_only()` + `set_output_value`),
//! in [`crate::METERS`] order. `ringout` (persisted) keeps the sticky ring-out slots, so a DAW session
//! reopens with them (README §2.4; golem pulses `clear` at insert so a chunk from another room cannot
//! come back unseen). Generated from PARAMS.

use crate::{Suppressor, NP, PARAMS};
use gfx_dsp::Effect;
use nih_plug::prelude::*;
use std::sync::{Arc, RwLock};

/// `content`: rank = value, append-only.
#[derive(Enum, Debug, PartialEq, Clone, Copy)]
enum ContentP {
    #[id = "music"]
    #[name = "Music"]
    Music,
    #[id = "speech"]
    #[name = "Speech"]
    Speech,
}

fn f(i: usize, unit: &'static str, decimals: usize) -> FloatParam {
    let pi = PARAMS[i];
    FloatParam::new(pi.name, pi.default, FloatRange::Linear { min: pi.min, max: pi.max })
        .with_unit(unit)
        .with_value_to_string(formatters::v2s_f32_rounded(decimals))
}

fn meter(name: &'static str, min: f32, max: f32, unit: &'static str) -> FloatParam {
    FloatParam::new(name, min, FloatRange::Linear { min, max }).with_unit(unit).with_value_to_string(formatters::v2s_f32_rounded(1)).read_only()
}

/// The sticky slots: (hz, cut, width), hz 0 = none.
type Ringout = [[f32; 3]; 6];

#[derive(Params)]
struct SuppressorParams {
    #[id = "sens"]
    sens: FloatParam,
    #[id = "depth"]
    depth: FloatParam,
    #[id = "width"]
    width: FloatParam,
    #[id = "lift"]
    lift: FloatParam,
    #[id = "content"]
    content: EnumParam<ContentP>,
    #[id = "learn"]
    learn: BoolParam,
    #[id = "live_count"]
    live_count: IntParam,
    #[id = "lowest"]
    lowest: FloatParam,
    #[id = "highest"]
    highest: FloatParam,
    #[id = "floor"]
    floor: FloatParam,
    #[id = "shift"]
    shift: FloatParam,
    #[id = "polarity"]
    polarity: BoolParam,
    #[id = "clear"]
    clear: BoolParam,
    #[id = "fix1_hz"]
    fix1_hz: FloatParam,
    #[id = "fix1_cut"]
    fix1_cut: FloatParam,
    #[id = "fix1_w"]
    fix1_w: FloatParam,
    #[id = "fix2_hz"]
    fix2_hz: FloatParam,
    #[id = "fix2_cut"]
    fix2_cut: FloatParam,
    #[id = "fix2_w"]
    fix2_w: FloatParam,
    #[id = "fix3_hz"]
    fix3_hz: FloatParam,
    #[id = "fix3_cut"]
    fix3_cut: FloatParam,
    #[id = "fix3_w"]
    fix3_w: FloatParam,
    #[id = "fix4_hz"]
    fix4_hz: FloatParam,
    #[id = "fix4_cut"]
    fix4_cut: FloatParam,
    #[id = "fix4_w"]
    fix4_w: FloatParam,
    #[id = "fix5_hz"]
    fix5_hz: FloatParam,
    #[id = "fix5_cut"]
    fix5_cut: FloatParam,
    #[id = "fix5_w"]
    fix5_w: FloatParam,
    #[id = "fix6_hz"]
    fix6_hz: FloatParam,
    #[id = "fix6_cut"]
    fix6_cut: FloatParam,
    #[id = "fix6_w"]
    fix6_w: FloatParam,
    #[id = "bypass"]
    bypass: BoolParam,
    /// Read-only meters (README §3.4).
    #[id = "state"]
    m_state: FloatParam,
    #[id = "gr"]
    m_gr: FloatParam,
    #[id = "count"]
    m_count: FloatParam,
    #[id = "live1_hz"]
    m_live1_hz: FloatParam,
    #[id = "live1_cut"]
    m_live1_cut: FloatParam,
    #[id = "live1_w"]
    m_live1_w: FloatParam,
    #[id = "live1_kind"]
    m_live1_kind: FloatParam,
    #[id = "live2_hz"]
    m_live2_hz: FloatParam,
    #[id = "live2_cut"]
    m_live2_cut: FloatParam,
    #[id = "live2_w"]
    m_live2_w: FloatParam,
    #[id = "live2_kind"]
    m_live2_kind: FloatParam,
    #[id = "live3_hz"]
    m_live3_hz: FloatParam,
    #[id = "live3_cut"]
    m_live3_cut: FloatParam,
    #[id = "live3_w"]
    m_live3_w: FloatParam,
    #[id = "live3_kind"]
    m_live3_kind: FloatParam,
    #[id = "live4_hz"]
    m_live4_hz: FloatParam,
    #[id = "live4_cut"]
    m_live4_cut: FloatParam,
    #[id = "live4_w"]
    m_live4_w: FloatParam,
    #[id = "live4_kind"]
    m_live4_kind: FloatParam,
    #[id = "live5_hz"]
    m_live5_hz: FloatParam,
    #[id = "live5_cut"]
    m_live5_cut: FloatParam,
    #[id = "live5_w"]
    m_live5_w: FloatParam,
    #[id = "live5_kind"]
    m_live5_kind: FloatParam,
    #[id = "live6_hz"]
    m_live6_hz: FloatParam,
    #[id = "live6_cut"]
    m_live6_cut: FloatParam,
    #[id = "live6_w"]
    m_live6_w: FloatParam,
    #[id = "live6_kind"]
    m_live6_kind: FloatParam,
    #[persist = "ringout"]
    ringout: Arc<RwLock<Ringout>>,
}

impl Default for SuppressorParams {
    fn default() -> Self {
        Self {
            sens: f(0, " %", 0),
            depth: f(1, " dB", 1),
            width: f(2, " ¢", 0),
            lift: f(3, " s", 0),
            content: EnumParam::new("Content", ContentP::Music),
            learn: BoolParam::new(PARAMS[5].name, false),
            live_count: IntParam::new(PARAMS[6].name, PARAMS[6].default as i32, IntRange::Linear { min: PARAMS[6].min as i32, max: PARAMS[6].max as i32 }),
            lowest: f(7, " Hz", 0),
            highest: f(8, " Hz", 0),
            floor: f(9, " dBFS", 0),
            shift: f(10, " Hz", 1),
            polarity: BoolParam::new(PARAMS[11].name, false),
            clear: BoolParam::new(PARAMS[12].name, false),
            fix1_hz: f(13, " Hz", 1),
            fix1_cut: f(14, " dB", 1),
            fix1_w: f(15, " ¢", 0),
            fix2_hz: f(16, " Hz", 1),
            fix2_cut: f(17, " dB", 1),
            fix2_w: f(18, " ¢", 0),
            fix3_hz: f(19, " Hz", 1),
            fix3_cut: f(20, " dB", 1),
            fix3_w: f(21, " ¢", 0),
            fix4_hz: f(22, " Hz", 1),
            fix4_cut: f(23, " dB", 1),
            fix4_w: f(24, " ¢", 0),
            fix5_hz: f(25, " Hz", 1),
            fix5_cut: f(26, " dB", 1),
            fix5_w: f(27, " ¢", 0),
            fix6_hz: f(28, " Hz", 1),
            fix6_cut: f(29, " dB", 1),
            fix6_w: f(30, " ¢", 0),
            bypass: BoolParam::new("Bypass", false).make_bypass(),
            m_state: meter("State", 0.0, 5.0, ""),
            m_gr: meter("Max Cut", 0.0, 30.0, " dB"),
            m_count: meter("Notches", 0.0, 12.0, ""),
            m_live1_hz: meter("Live 1 Freq", 0.0, 20000.0, " Hz"),
            m_live1_cut: meter("Live 1 Cut", 0.0, 30.0, " dB"),
            m_live1_w: meter("Live 1 Width", 0.0, 240.0, " ¢"),
            m_live1_kind: meter("Live 1 Kind", 0.0, 4.0, ""),
            m_live2_hz: meter("Live 2 Freq", 0.0, 20000.0, " Hz"),
            m_live2_cut: meter("Live 2 Cut", 0.0, 30.0, " dB"),
            m_live2_w: meter("Live 2 Width", 0.0, 240.0, " ¢"),
            m_live2_kind: meter("Live 2 Kind", 0.0, 4.0, ""),
            m_live3_hz: meter("Live 3 Freq", 0.0, 20000.0, " Hz"),
            m_live3_cut: meter("Live 3 Cut", 0.0, 30.0, " dB"),
            m_live3_w: meter("Live 3 Width", 0.0, 240.0, " ¢"),
            m_live3_kind: meter("Live 3 Kind", 0.0, 4.0, ""),
            m_live4_hz: meter("Live 4 Freq", 0.0, 20000.0, " Hz"),
            m_live4_cut: meter("Live 4 Cut", 0.0, 30.0, " dB"),
            m_live4_w: meter("Live 4 Width", 0.0, 240.0, " ¢"),
            m_live4_kind: meter("Live 4 Kind", 0.0, 4.0, ""),
            m_live5_hz: meter("Live 5 Freq", 0.0, 20000.0, " Hz"),
            m_live5_cut: meter("Live 5 Cut", 0.0, 30.0, " dB"),
            m_live5_w: meter("Live 5 Width", 0.0, 240.0, " ¢"),
            m_live5_kind: meter("Live 5 Kind", 0.0, 4.0, ""),
            m_live6_hz: meter("Live 6 Freq", 0.0, 20000.0, " Hz"),
            m_live6_cut: meter("Live 6 Cut", 0.0, 30.0, " dB"),
            m_live6_w: meter("Live 6 Width", 0.0, 240.0, " ¢"),
            m_live6_kind: meter("Live 6 Kind", 0.0, 4.0, ""),
            ringout: Arc::new(RwLock::new([[0.0; 3]; 6])),
        }
    }
}

impl SuppressorParams {
    fn values(&self) -> [f32; NP] {
        let b = |v: bool| if v { 1.0 } else { 0.0 };
        [
            self.sens.value(),
            self.depth.value(),
            self.width.value(),
            self.lift.value(),
            self.content.value() as usize as f32,
            b(self.learn.value()),
            self.live_count.value() as f32,
            self.lowest.value(),
            self.highest.value(),
            self.floor.value(),
            self.shift.value(),
            b(self.polarity.value()),
            b(self.clear.value()),
            self.fix1_hz.value(),
            self.fix1_cut.value(),
            self.fix1_w.value(),
            self.fix2_hz.value(),
            self.fix2_cut.value(),
            self.fix2_w.value(),
            self.fix3_hz.value(),
            self.fix3_cut.value(),
            self.fix3_w.value(),
            self.fix4_hz.value(),
            self.fix4_cut.value(),
            self.fix4_w.value(),
            self.fix5_hz.value(),
            self.fix5_cut.value(),
            self.fix5_w.value(),
            self.fix6_hz.value(),
            self.fix6_cut.value(),
            self.fix6_w.value(),
            b(self.bypass.value()),
        ]
    }

    /// The meters in [`crate::METERS`] order.
    fn meters(&self) -> [&FloatParam; 27] {
        [&self.m_state, &self.m_gr, &self.m_count, &self.m_live1_hz, &self.m_live1_cut, &self.m_live1_w, &self.m_live1_kind, &self.m_live2_hz, &self.m_live2_cut, &self.m_live2_w, &self.m_live2_kind, &self.m_live3_hz, &self.m_live3_cut, &self.m_live3_w, &self.m_live3_kind, &self.m_live4_hz, &self.m_live4_cut, &self.m_live4_w, &self.m_live4_kind, &self.m_live5_hz, &self.m_live5_cut, &self.m_live5_w, &self.m_live5_kind, &self.m_live6_hz, &self.m_live6_cut, &self.m_live6_w, &self.m_live6_kind]
    }
}

pub struct GfxSuppressor {
    params: Arc<SuppressorParams>,
    dsp: Suppressor,
    last: [f32; NP],
    sticky: Ringout,
}

impl Default for GfxSuppressor {
    fn default() -> Self {
        Self { params: Arc::new(SuppressorParams::default()), dsp: Suppressor::new(), last: [f32::NAN; NP], sticky: [[0.0; 3]; 6] }
    }
}

impl GfxSuppressor {
    fn sync(&mut self, force: bool) {
        let v = self.params.values();
        for (k, p) in PARAMS.iter().enumerate() {
            if force || v[k] != self.last[k] {
                self.last[k] = v[k];
                self.dsp.set_param(p.id, v[k]);
            }
        }
    }

    /// The persisted sticky slots back into the processor (after a reset or a state load).
    fn restore(&mut self) {
        if let Ok(r) = self.params.ringout.read() {
            self.sticky = *r;
        }
        let s = self.sticky;
        self.dsp.restore_sticky(&s);
    }
}

impl Plugin for GfxSuppressor {
    const NAME: &'static str = "GoleM FX Anti-Feedback";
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
        gfx_ui::editor(self.params.clone(), gfx_ui::bundle!("gfx-suppressor"))
    }

    fn initialize(&mut self, layout: &AudioIOLayout, config: &BufferConfig, _ctx: &mut impl InitContext<Self>) -> bool {
        let channels = layout.main_output_channels.map_or(1, |c| c.get() as usize);
        self.sync(true);
        self.dsp.prepare(config.sample_rate, config.max_buffer_size as usize, channels);
        self.restore();
        true
    }

    fn reset(&mut self) {
        self.sync(true);
        self.dsp.reset();
        self.restore();
    }

    fn process(&mut self, buffer: &mut Buffer, _aux: &mut AuxiliaryBuffers, _ctx: &mut impl ProcessContext<Self>) -> ProcessStatus {
        self.sync(false);
        self.dsp.process(buffer.as_slice());
        let m = *self.dsp.meters();
        for (p, v) in self.params.meters().into_iter().zip(m) {
            p.set_output_value(v);
        }
        // the sticky slots into the persisted field when they change (never blocks the audio thread)
        let st = self.dsp.sticky();
        if st != self.sticky {
            if let Ok(mut w) = self.params.ringout.try_write() {
                *w = st;
                self.sticky = st;
            }
        }
        ProcessStatus::Normal
    }
}

impl Vst3Plugin for GfxSuppressor {
    const VST3_CLASS_ID: [u8; 16] = *b"GoleMFxAntiFb001";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Eq];
}

nih_export_vst3!(GfxSuppressor);
