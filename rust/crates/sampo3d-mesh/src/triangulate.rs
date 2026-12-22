// SPDX-License-Identifier: MPL-2.0
//! Polygon triangulation by ear clipping, holes joined to their outline by bridges. Quadratic,
//! which suits the caps and holes of a scan (hundreds to a few thousand corners); decimation
//! runs before the base cut on big meshes, so caps stay small.

use crate::soup::{STOP_EVERY, V3, cross, normalized};
use crate::{Cancelled, Stop};

pub(crate) type P = [f64; 2];

/// A polygon corner: the caller's vertex id and where it lies in the plane.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Corner {
    pub id: usize,
    pub p: P,
}

pub(crate) fn cross2(o: P, a: P, b: P) -> f64 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}

/// Twice the signed area; positive when counterclockwise.
pub(crate) fn signed_area(poly: &[P]) -> f64 {
    let n = poly.len();
    (0..n)
        .map(|i| {
            let (a, b) = (poly[i], poly[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum()
}

/// Whether `p` is inside `poly` (even-odd).
pub(crate) fn contains(poly: &[P], p: P) -> bool {
    let mut inside = false;
    let n = poly.len();
    if n == 0 {
        return false;
    }
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (poly[i], poly[j]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// An orthonormal basis (u, v) of the plane with normal `n`, so (u, v, n) is right-handed.
pub(crate) fn basis(n: V3) -> (V3, V3) {
    let helper = if n[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let u = normalized(cross(helper, n));
    (u, cross(n, u))
}

/// Newell's normal of a loop of points: robust for loops that aren't flat.
pub(crate) fn newell_normal(points: &[V3]) -> V3 {
    let mut n = [0.0; 3];
    let count = points.len();
    for i in 0..count {
        let (a, b) = (points[i], points[(i + 1) % count]);
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    normalized(n)
}

/// Triangles over `outline` (counterclockwise) minus `holes` (clockwise), as the caller's ids,
/// each counterclockwise.
pub(crate) fn triangulate(
    outline: &[Corner],
    holes: &[Vec<Corner>],
    stop: Stop<'_>,
) -> Result<Vec<[usize; 3]>, Cancelled> {
    let mut polygon = outline.to_vec();
    let max_x = |h: &Vec<Corner>| h.iter().map(|c| c.p[0]).fold(f64::NEG_INFINITY, f64::max);
    // Join holes from the one reaching furthest right, as the bridge search expects.
    let mut ordered: Vec<&Vec<Corner>> = holes.iter().filter(|h| h.len() >= 3).collect();
    ordered.sort_by(|a, b| max_x(b).total_cmp(&max_x(a)));
    for hole in ordered {
        polygon = bridge(&polygon, hole);
    }
    ear_clip(&polygon, stop)
}

fn length2(p: P) -> f64 {
    p[0] * p[0] + p[1] * p[1]
}

fn minus(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}

pub(crate) fn point_in_triangle(p: P, a: P, b: P, c: P) -> bool {
    cross2(a, b, p) >= 0.0 && cross2(b, c, p) >= 0.0 && cross2(c, a, p) >= 0.0
}

/// Joins a hole into the polygon with a two-way cut from the hole's rightmost corner to a
/// corner of the polygon it can see.
fn bridge(polygon: &[Corner], hole: &[Corner]) -> Vec<Corner> {
    let Some(m_index) = (0..hole.len()).reduce(|best, i| {
        if hole[best].p[0] < hole[i].p[0] {
            i
        } else {
            best
        }
    }) else {
        return polygon.to_vec();
    };
    if polygon.is_empty() {
        return polygon.to_vec();
    }
    let m = hole[m_index].p;
    let count = polygon.len();
    // The closest crossing of the ray from m towards +x.
    let mut best: Option<(f64, usize)> = None;
    for i in 0..count {
        let (a, b) = (polygon[i].p, polygon[(i + 1) % count].p);
        if (a[1] - m[1]) * (b[1] - m[1]) > 0.0 || a[1] == b[1] {
            continue;
        }
        let x = a[0] + (m[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
        if x < m[0] {
            continue;
        }
        let candidate = if a[0] > b[0] { i } else { (i + 1) % count };
        if best.is_none_or(|(bx, _)| x < bx) {
            best = Some((x, candidate));
        }
    }
    let mut target = match best {
        Some((_, index)) => index,
        None => (0..count)
            .reduce(|b, i| {
                if length2(minus(polygon[i].p, m)) < length2(minus(polygon[b].p, m)) {
                    i
                } else {
                    b
                }
            })
            .expect("the polygon has corners"),
    };
    if let Some((bx, _)) = best {
        // A reflex corner inside the triangle (m, crossing, candidate) would block the view;
        // take the one closest in angle to the ray.
        let i = [bx, m[1]];
        let p = polygon[target].p;
        let mut best_angle = f64::INFINITY;
        for k in 0..count {
            if k == target {
                continue;
            }
            let q = polygon[k].p;
            if !(point_in_triangle(q, m, i, p) || point_in_triangle(q, m, p, i)) {
                continue;
            }
            let prev = polygon[(k + count - 1) % count].p;
            let next = polygon[(k + 1) % count].p;
            if cross2(prev, q, next) >= 0.0 {
                continue;
            }
            let angle = (q[1] - m[1]).atan2(q[0] - m[0]).abs();
            if angle < best_angle {
                best_angle = angle;
                target = k;
            }
        }
    }
    let mut result = Vec::with_capacity(count + hole.len() + 2);
    result.extend_from_slice(&polygon[..=target]);
    for k in 0..=hole.len() {
        result.push(hole[(m_index + k) % hole.len()]);
    }
    result.push(polygon[target]);
    result.extend_from_slice(&polygon[target + 1..]);
    result
}

/// Ear clipping of a simple (or bridged) counterclockwise polygon. When no clean ear is left
/// (nearly collinear or touching corners) it cuts the flattest corner, so it always finishes.
/// Quadratic or worse in the corners, so it asks `stop` as it goes.
pub(crate) fn ear_clip(polygon: &[Corner], stop: Stop<'_>) -> Result<Vec<[usize; 3]>, Cancelled> {
    let mut ring: Vec<usize> = (0..polygon.len()).collect();
    let mut triangles = Vec::with_capacity(polygon.len().saturating_sub(2));
    let mut i = 0usize;
    let mut stalled = 0usize;
    let mut steps = 0usize;
    while ring.len() > 3 {
        steps += 1;
        if steps.is_multiple_of(STOP_EVERY) && stop() {
            return Err(Cancelled);
        }
        let n = ring.len();
        let (ia, ib, ic) = (ring[(i + n - 1) % n], ring[i % n], ring[(i + 1) % n]);
        let (a, b, c) = (polygon[ia].p, polygon[ib].p, polygon[ic].p);
        let mut is_ear = cross2(a, b, c) > 0.0;
        if is_ear {
            for &k in &ring {
                if k == ia || k == ib || k == ic {
                    continue;
                }
                let q = polygon[k].p;
                if q == a || q == b || q == c {
                    continue;
                }
                if point_in_triangle(q, a, b, c) {
                    is_ear = false;
                    break;
                }
            }
        }
        if is_ear || stalled >= n {
            if is_ear {
                triangles.push([polygon[ia].id, polygon[ib].id, polygon[ic].id]);
            } else {
                // No ear anywhere: cut the corner closest to straight.
                let turn = |x: usize| {
                    cross2(
                        polygon[ring[(x + n - 1) % n]].p,
                        polygon[ring[x]].p,
                        polygon[ring[(x + 1) % n]].p,
                    )
                    .abs()
                };
                let k = (0..n)
                    .reduce(|b, x| if turn(x) < turn(b) { x } else { b })
                    .expect("more than three corners");
                i = k;
                let (pa, pb, pc) = (ring[(k + n - 1) % n], ring[k], ring[(k + 1) % n]);
                triangles.push([polygon[pa].id, polygon[pb].id, polygon[pc].id]);
            }
            ring.remove(i % n);
            i = (i % n).saturating_sub(1);
            stalled = 0;
        } else {
            i = (i + 1) % n;
            stalled += 1;
        }
    }
    if ring.len() == 3 {
        triangles.push([
            polygon[ring[0]].id,
            polygon[ring[1]].id,
            polygon[ring[2]].id,
        ]);
    }
    triangles.retain(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2]);
    Ok(triangles)
}

/// Whether no two edges of the polygon that don't share a corner cross. Quadratic; a loop of
/// more than 2,000 corners is called not simple, which sends it to a fan.
pub(crate) fn is_simple(poly: &[P]) -> bool {
    let n = poly.len();
    if n > 2_000 {
        return false;
    }
    let crosses = |a: P, b: P, c: P, d: P| {
        let (d1, d2) = (cross2(c, d, a), cross2(c, d, b));
        let (d3, d4) = (cross2(a, b, c), cross2(a, b, d));
        ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0))
            && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
    };
    for i in 0..n {
        for j in (i + 2)..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            if crosses(poly[i], poly[(i + 1) % n], poly[j], poly[(j + 1) % n]) {
                return false;
            }
        }
    }
    true
}
