// SPDX-License-Identifier: MPL-2.0
//! The geometry the renderer makes itself: the bed and the handles' shapes.

use glam::Vec3;
use std::f32::consts::TAU;

/// A vertex with a colour (the bed's plate and lines).
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct ColoredVertex {
    pub position: [f32; 3],
    pub color: [f32; 4],
}

/// A vertex with a normal (the handles).
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct LitVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
}

pub(crate) struct Bed {
    pub plate: Vec<ColoredVertex>,
    pub lines: Vec<ColoredVertex>,
}

/// The bed's colours (linear sRGB) and how often a grid line is a major one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BedStyle {
    pub plate: [f32; 4],
    pub minor: [f32; 4],
    pub major: [f32; 4],
    pub volume: [f32; 4],
    /// Every `major_every`-th line from the origin is a major line; 0 makes none major.
    pub major_every: u32,
}

impl Default for BedStyle {
    fn default() -> BedStyle {
        BedStyle {
            plate: [0.16, 0.17, 0.19, 1.0],
            minor: [0.26, 0.27, 0.30, 1.0],
            major: [0.416, 0.432, 0.48, 1.0],
            volume: [0.35, 0.37, 0.42, 1.0],
            major_every: 5,
        }
    }
}

/// The plate as two triangles just under z = 0, grid lines every `step` mm, and the build
/// volume's edges.
pub(crate) fn bed(size: Vec3, step: f32, style: &BedStyle) -> Bed {
    let (x, y, z) = (size.x.max(1.0), size.y.max(1.0), size.z.max(0.0));
    let under = -0.2;
    let plate = style.plate;
    let (grid, strong, edges) = (style.minor, style.major, style.volume);
    let major = |i: u32| style.major_every > 0 && i.is_multiple_of(style.major_every);
    let corner = |px, py| ColoredVertex {
        position: [px, py, under],
        color: plate,
    };
    let plate = vec![
        corner(0.0, 0.0),
        corner(x, 0.0),
        corner(x, y),
        corner(0.0, 0.0),
        corner(x, y),
        corner(0.0, y),
    ];

    let mut lines = Vec::new();
    let mut line = |a: [f32; 3], b: [f32; 3], color: [f32; 4]| {
        lines.push(ColoredVertex { position: a, color });
        lines.push(ColoredVertex { position: b, color });
    };
    if step > 0.0 {
        let mut i = 0u32;
        loop {
            let at = i as f32 * step;
            if at > x + 1e-3 {
                break;
            }
            line(
                [at, 0.0, 0.0],
                [at, y, 0.0],
                if major(i) { strong } else { grid },
            );
            i += 1;
        }
        let mut j = 0u32;
        loop {
            let at = j as f32 * step;
            if at > y + 1e-3 {
                break;
            }
            line(
                [0.0, at, 0.0],
                [x, at, 0.0],
                if major(j) { strong } else { grid },
            );
            j += 1;
        }
    }
    if z > 0.0 {
        let c = [[0.0, 0.0], [x, 0.0], [x, y], [0.0, y]];
        for k in 0..4 {
            let (a, b) = (c[k], c[(k + 1) % 4]);
            line([a[0], a[1], z], [b[0], b[1], z], edges);
            line([a[0], a[1], 0.0], [a[0], a[1], z], edges);
        }
    }
    Bed { plate, lines }
}

/// A unit arrow along +X centred on the origin (as Sampo3DRealityKit draws its move
/// handles): a square shaft and a cone head, 1 long.
pub(crate) fn arrow() -> Vec<LitVertex> {
    let mut out = Vec::new();
    // Shaft: a box from x = -0.5 to 0.3, 0.04 thick.
    let (x0, x1, h) = (-0.5f32, 0.3f32, 0.02f32);
    let faces: [([f32; 3], [[f32; 3]; 4]); 4] = [
        (
            [0.0, 0.0, 1.0],
            [[x0, -h, h], [x1, -h, h], [x1, h, h], [x0, h, h]],
        ),
        (
            [0.0, 0.0, -1.0],
            [[x0, h, -h], [x1, h, -h], [x1, -h, -h], [x0, -h, -h]],
        ),
        (
            [0.0, 1.0, 0.0],
            [[x0, h, h], [x1, h, h], [x1, h, -h], [x0, h, -h]],
        ),
        (
            [0.0, -1.0, 0.0],
            [[x0, -h, -h], [x1, -h, -h], [x1, -h, h], [x0, -h, h]],
        ),
    ];
    for (normal, q) in faces {
        for i in [0, 1, 2, 0, 2, 3] {
            out.push(LitVertex {
                position: q[i],
                normal,
            });
        }
    }
    // Head: a cone from x = 0.3 (radius 0.07) to the tip at 0.5.
    let sides = 16;
    let (base, tip, r) = (0.3f32, 0.5f32, 0.07f32);
    for s in 0..sides {
        let a0 = s as f32 / sides as f32 * TAU;
        let a1 = (s + 1) as f32 / sides as f32 * TAU;
        let p0 = [base, r * a0.cos(), r * a0.sin()];
        let p1 = [base, r * a1.cos(), r * a1.sin()];
        let slope = r / (tip - base);
        let n = |a: f32| Vec3::new(slope, a.cos(), a.sin()).normalize().to_array();
        let mid = (a0 + a1) / 2.0;
        out.push(LitVertex {
            position: [tip, 0.0, 0.0],
            normal: n(mid),
        });
        out.push(LitVertex {
            position: p0,
            normal: n(a0),
        });
        out.push(LitVertex {
            position: p1,
            normal: n(a1),
        });
        let back = [-1.0, 0.0, 0.0];
        out.push(LitVertex {
            position: [base, 0.0, 0.0],
            normal: back,
        });
        out.push(LitVertex {
            position: p1,
            normal: back,
        });
        out.push(LitVertex {
            position: p0,
            normal: back,
        });
    }
    out
}

/// A flat unit ring in the XY plane, 0.03 wide.
pub(crate) fn ring() -> Vec<LitVertex> {
    let sides = 96;
    let up = [0.0, 0.0, 1.0];
    let mut out = Vec::new();
    for k in 0..sides {
        let a0 = k as f32 / sides as f32 * TAU;
        let a1 = (k + 1) as f32 / sides as f32 * TAU;
        let p = |a: f32, r: f32| [a.cos() * r, a.sin() * r, 0.0];
        let quad = [p(a0, 0.985), p(a0, 1.015), p(a1, 1.015), p(a1, 0.985)];
        for i in [0, 1, 2, 0, 2, 3] {
            out.push(LitVertex {
                position: quad[i],
                normal: up,
            });
        }
    }
    out
}

/// A sphere of radius 0.5.
pub(crate) fn sphere() -> Vec<LitVertex> {
    let (rings, sides) = (12, 24);
    let point = |i: usize, j: usize| {
        let theta = i as f32 / rings as f32 * std::f32::consts::PI;
        let phi = j as f32 / sides as f32 * TAU;
        Vec3::new(
            theta.sin() * phi.cos(),
            theta.sin() * phi.sin(),
            theta.cos(),
        )
    };
    let mut out = Vec::new();
    for i in 0..rings {
        for j in 0..sides {
            let q = [
                point(i, j),
                point(i + 1, j),
                point(i + 1, j + 1),
                point(i, j + 1),
            ];
            for k in [0, 1, 2, 0, 2, 3] {
                out.push(LitVertex {
                    position: (q[k] * 0.5).to_array(),
                    normal: q[k].to_array(),
                });
            }
        }
    }
    out
}

/// Pushes a triangle fan's quads as triangles: `quad` is four corners, one normal each.
fn quad(out: &mut Vec<LitVertex>, corners: [[f32; 3]; 4], normals: [[f32; 3]; 4]) {
    for i in [0, 1, 2, 0, 2, 3] {
        out.push(LitVertex {
            position: corners[i],
            normal: normals[i],
        });
    }
}

const ROUND: usize = 24;

/// A cylinder along +X from −0.5 to 0.5, radius 0.5, capped.
pub(crate) fn cylinder() -> Vec<LitVertex> {
    let mut out = Vec::new();
    let at = |a: f32| (0.5 * a.cos(), 0.5 * a.sin());
    for s in 0..ROUND {
        let (a0, a1) = (
            s as f32 / ROUND as f32 * TAU,
            (s + 1) as f32 / ROUND as f32 * TAU,
        );
        let ((y0, z0), (y1, z1)) = (at(a0), at(a1));
        let (n0, n1) = ([0.0, a0.cos(), a0.sin()], [0.0, a1.cos(), a1.sin()]);
        quad(
            &mut out,
            [[-0.5, y0, z0], [0.5, y0, z0], [0.5, y1, z1], [-0.5, y1, z1]],
            [n0, n0, n1, n1],
        );
        for (x, n) in [(0.5f32, [1.0, 0.0, 0.0]), (-0.5, [-1.0, 0.0, 0.0])] {
            for p in [[x, 0.0, 0.0], [x, y0, z0], [x, y1, z1]] {
                out.push(LitVertex {
                    position: p,
                    normal: n,
                });
            }
        }
    }
    out
}

/// A cone along +X: its base, radius 0.5, at −0.5 and its tip at 0.5.
pub(crate) fn cone() -> Vec<LitVertex> {
    let mut out = Vec::new();
    for s in 0..ROUND {
        let (a0, a1) = (
            s as f32 / ROUND as f32 * TAU,
            (s + 1) as f32 / ROUND as f32 * TAU,
        );
        let p = |a: f32| [-0.5, 0.5 * a.cos(), 0.5 * a.sin()];
        // The side's slope: radius 0.5 over length 1.
        let n = |a: f32| Vec3::new(0.5, a.cos(), a.sin()).normalize().to_array();
        let mid = (a0 + a1) / 2.0;
        out.extend([
            LitVertex {
                position: [0.5, 0.0, 0.0],
                normal: n(mid),
            },
            LitVertex {
                position: p(a0),
                normal: n(a0),
            },
            LitVertex {
                position: p(a1),
                normal: n(a1),
            },
        ]);
        for q in [[-0.5, 0.0, 0.0], p(a1), p(a0)] {
            out.push(LitVertex {
                position: q,
                normal: [-1.0, 0.0, 0.0],
            });
        }
    }
    out
}

/// A cube from −0.5 to 0.5.
pub(crate) fn cube() -> Vec<LitVertex> {
    let mut out = Vec::new();
    for axis in 0..3 {
        for sign in [-1.0f32, 1.0] {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            let mut n = [0.0; 3];
            n[axis] = sign;
            let corner = |a: f32, b: f32| {
                let mut p = [0.0; 3];
                p[axis] = 0.5 * sign;
                p[u] = a * 0.5;
                p[v] = b * 0.5 * sign;
                p
            };
            quad(
                &mut out,
                [
                    corner(-1.0, -1.0),
                    corner(1.0, -1.0),
                    corner(1.0, 1.0),
                    corner(-1.0, 1.0),
                ],
                [n; 4],
            );
        }
    }
    out
}

/// A torus of radius 1 about +Z, with a round tube of radius 0.035.
pub(crate) fn torus() -> Vec<LitVertex> {
    let (segments, sides, tube) = (96, 12, 0.035f32);
    let point = |i: usize, j: usize| {
        let a = i as f32 / segments as f32 * TAU;
        let b = j as f32 / sides as f32 * TAU;
        let ring = Vec3::new(a.cos(), a.sin(), 0.0);
        let n = ring * b.cos() + Vec3::Z * b.sin();
        ((ring + n * tube).to_array(), n.to_array())
    };
    let mut out = Vec::new();
    for i in 0..segments {
        for j in 0..sides {
            let c = [
                point(i, j),
                point(i + 1, j),
                point(i + 1, j + 1),
                point(i, j + 1),
            ];
            quad(
                &mut out,
                [c[0].0, c[1].0, c[2].0, c[3].0],
                [c[0].1, c[1].1, c[2].1, c[3].1],
            );
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bed_has_a_plate_grid_and_edges() {
        let bed = bed(Vec3::new(235.0, 235.0, 250.0), 10.0, &BedStyle::default());
        assert_eq!(bed.plate.len(), 6);
        // 24 lines each way (0…230 in tens; 235 isn't a multiple) plus 8 edges.
        assert_eq!(bed.lines.len(), (24 + 24 + 8) * 2);
    }

    #[test]
    fn handle_shapes_are_triangle_lists_of_unit_size() {
        for shape in [
            arrow(),
            ring(),
            sphere(),
            cylinder(),
            cone(),
            cube(),
            torus(),
        ] {
            assert_eq!(shape.len() % 3, 0);
            assert!(
                shape
                    .iter()
                    .all(|v| v.position.iter().all(|c| c.abs() <= 1.04))
            );
        }
    }
}

#[cfg(test)]
mod shape_tests {
    use super::*;

    #[test]
    fn major_lines_follow_the_style() {
        let style = BedStyle {
            major_every: 2,
            ..BedStyle::default()
        };
        let bed = bed(Vec3::new(40.0, 40.0, 0.0), 10.0, &style);
        // Lines at 0, 10, 20, 30, 40 each way: 0, 20 and 40 are major.
        let majors = bed
            .lines
            .chunks(2)
            .filter(|l| l[0].color == style.major)
            .count();
        assert_eq!(majors, 6);
    }

    #[test]
    fn closed_shapes_have_outward_normals() {
        for (shape, ring) in [
            (cylinder(), false),
            (cone(), false),
            (cube(), false),
            (torus(), true),
        ] {
            let outward = shape.chunks(3).all(|t| {
                let centre = (Vec3::from(t[0].position)
                    + Vec3::from(t[1].position)
                    + Vec3::from(t[2].position))
                    / 3.0;
                let n = Vec3::from(t[0].normal);
                // The torus's centre is its ring, not the origin.
                let from = if ring {
                    centre - Vec3::new(centre.x, centre.y, 0.0).normalize()
                } else {
                    centre
                };
                from.dot(n) > -1e-4
            });
            assert!(outward);
        }
    }
}
