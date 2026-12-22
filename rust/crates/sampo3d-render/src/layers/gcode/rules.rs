// SPDX-License-Identifier: MPL-2.0
//! What the G-code shader decides for one move, in Rust: what's drawn and the colour inputs
//! (`docs/spec.md`, "The G-code move buffer"). `gcode.wgsl` computes the same on the GPU;
//! the spec's vectors (`spec/gcode/moves.json`) check both.

use super::{Segment, bounds, coloring, kind};

/// What one move draws as.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Drawn {
    /// A bead this wide and tall (mm).
    Bead {
        width: f32,
        height: f32,
    },
    /// A line, when travel shows.
    Travel,
    Nothing,
}

/// What `start → end` with `segment` draws, its line type visible.
pub fn drawn(start: [f32; 3], end: [f32; 3], segment: &Segment) -> Drawn {
    let length =
        ((end[0] - start[0]).powi(2) + (end[1] - start[1]).powi(2) + (end[2] - start[2]).powi(2))
            .sqrt();
    match (segment.info & 0xff) as u8 {
        kind::EXTRUSION if length >= 1e-5 => Drawn::Bead {
            width: segment.width.max(0.05),
            height: segment.height.max(0.05),
        },
        kind::TRAVEL => Drawn::Travel,
        _ => Drawn::Nothing,
    }
}

/// The value a numeric colouring reads from a move; `None` for line type and tool.
pub fn value(segment: &Segment, colouring: u32) -> Option<f32> {
    let (w, h, s) = (segment.width, segment.height, segment.speed);
    match colouring {
        coloring::SPEED => Some(s),
        coloring::FAN => Some((segment.info >> 24) as f32 / 255.0),
        coloring::HEIGHT => Some(h),
        coloring::WIDTH => Some(w),
        coloring::FLOW => Some(((w - h) * h + std::f32::consts::FRAC_PI_4 * h * h).max(0.0) * s),
        _ => None,
    }
}

/// Where a value sits on the gradient, 0…1.
pub fn gradient_position(value: f32, min: f32, max: f32) -> f32 {
    let span = max - min;
    if span > 1e-6 {
        ((value - min) / span).clamp(0.0, 1.0)
    } else {
        0.5
    }
}

/// The palette's tool colour a move takes.
pub fn tool_index(tool: u8, tool_count: u32) -> u32 {
    u32::from(tool).min(bounds::uploaded_tool_count(tool_count) - 1)
}
