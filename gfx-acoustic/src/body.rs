// SPDX-License-Identifier: GPL-3.0-or-later
//! The body engine (README §2.5) lives in gfx-dsp `body` since 2026-12-25 (moved for gfx-upright, its
//! arithmetic untouched: `renders_are_bit_identical_to_before_the_body_move`). This crate keeps its
//! tables (`bodies.rs`) and their kernels (`data/bodies.f32`): the mics are Bridge 0, Sound hole 0.5,
//! Neck 1.

pub use gfx_dsp::body::*;

use crate::bodies::BODIES;

static FIR_DATA: &[u8] = include_bytes!("../data/bodies.f32");

/// Model `m`'s kernel for mic `k` (0 bridge, 1 sound hole, 2 neck) at 48 kHz.
pub fn kernel_48k(m: usize, k: usize) -> Vec<f32> {
    let off = (m * 3 + k) * FIR_LEN * 4;
    FIR_DATA[off..off + FIR_LEN * 4].as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect()
}

/// Every model's three kernels at 48 kHz, in [`BODIES`] order.
pub fn kernels_48k() -> Vec<[Vec<f32>; 3]> {
    (0..BODIES.len()).map(|m| std::array::from_fn(|i| kernel_48k(m, i))).collect()
}

/// Every model's kernels at `fs` (built once in `prepare`).
pub fn kernels(fs: f64) -> Kernels {
    Kernels::build(fs, &kernels_48k())
}
