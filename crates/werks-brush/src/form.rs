//! SculptWerks — the form brushes | v0.0.11 | Saturday 14 November 2026
//!
//! Brushes that take the points where the stroke starts and move them with
//! the pointer (production notes §4.2, Form and move), each at every
//! symmetric place. A point's mask holds it, as for every brush.
//!
//! * **Grab**: the points within the radius move with the pointer, each by
//!   its falloff.
//! * **Elastic Grab**: regularized Kelvinlets (de Goes and James, 2017),
//!   the elastic response of an infinite body to a force at the brush's
//!   centre, so the pull spreads smoothly with no edge; ε is the radius and
//!   the volume kept is Poisson's ratio. Grab pulls (the centre moves with
//!   the pointer exactly); Bi-Scale and Tri-Scale take the difference of
//!   pulls at two and three ε (1.1 apart) so it falls off faster; Scale
//!   swells (Ctrl shrinks) and Twist turns about the view's axis (Ctrl the
//!   other way), by the pointer's distance over the radius. Points within
//!   three radii are moved.
//! * **Rotate**: the points within the radius turn about the area normal
//!   through the start by the angle the pointer has gone round the start
//!   since it first moved away.
//! * **Pose**: joints are found along the surface from the start, as
//!   Blender's Pose brush finds them: distances are measured over the edges
//!   (Dijkstra) and each joint is the middle of the points one radius
//!   further on (plus the offset), as many joints as segments. The limb
//!   then turns about them to follow the pointer, the chain solved by FABRIK
//!   (Aristidou and Lasenby, 2011) with the last joint fixed; each point
//!   follows the segments nearer the start than it, blended over a band.
//! * **Boundary**: acts on the open edge nearest the start: the whole edge
//!   loop, and the surface within one radius of it measured over the
//!   edges, each point by the falloff of its distance. Bend rolls each point
//!   about the line one radius in from its edge point along the edge; Expand
//!   pushes outward across the surface; Inflate along the normals; Grab
//!   with the pointer; Twist about the loop's axis; Smooth evens it. All but
//!   Grab go by the pointer's distance over the radius (Ctrl the other
//!   way).

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

use werks_geom::{DMat3, DQuat, DVec3};
use werks_surface::mesh::SculptMesh;

use crate::settings::{BoundaryMode, BrushKind, BrushSettings, ElasticMode};

/// What a capture brush took at one symmetric place.
#[derive(Debug, Clone)]
pub enum Capture {
    /// Grab: points, where they were, their share.
    Grab {
        /// The start.
        start: DVec3,
        /// Points, places and shares.
        points: Vec<(u32, DVec3, f64)>,
    },
    /// Elastic Grab.
    Elastic {
        /// The start.
        start: DVec3,
        /// ε, mm.
        r: f64,
        /// Points, places and shares (mask only).
        points: Vec<(u32, DVec3, f64)>,
    },
    /// Rotate.
    Rotate {
        /// The start.
        start: DVec3,
        /// The axis.
        axis: DVec3,
        /// Points, places and shares.
        points: Vec<(u32, DVec3, f64)>,
        /// The pointer's first way out from the start.
        from: Option<DVec3>,
    },
    /// Pose.
    Pose {
        /// The joints: the start (the limb's tip), then each segment's
        /// joint, the last fixed.
        joints: Vec<DVec3>,
        /// Points, places, mask shares, and each segment's weight.
        points: Vec<(u32, DVec3, f64, Vec<f64>)>,
    },
    /// Boundary.
    Boundary(Box<BoundaryCapture>),
}

/// What Boundary took.
#[derive(Debug, Clone)]
pub struct BoundaryCapture {
    /// Points, places, falloff share, the edge point each came from, and
    /// its normal.
    points: Vec<(u32, DVec3, f64, usize, DVec3)>,
    /// Each edge point: outward across the surface, along the edge, and the
    /// bend's pivot.
    edge: Vec<(DVec3, DVec3, DVec3)>,
    /// The loop's middle and axis.
    centre: DVec3,
    axis: DVec3,
}

/// The pointer's pull on a capture: its move across the plane facing the
/// camera, the camera's direction, and the stroke's settings.
pub struct Pull<'a> {
    /// The move, mm.
    pub delta: DVec3,
    /// The camera's forward direction.
    pub forward: DVec3,
    /// The brush's settings.
    pub settings: &'a BrushSettings,
    /// Ctrl held.
    pub invert: bool,
}

/// One less a point's mask: its share under every brush.
fn free(mesh: &SculptMesh, v: u32) -> f64 {
    1.0 - f64::from(mesh.mask(v))
}

/// Takes what brush `kind` moves from a stroke starting at `c` with radius
/// `r`; `share` gives each point's share by falloff, mask and auto-masking
/// (Grab and Rotate).
pub fn capture(
    kind: BrushKind,
    mesh: &mut SculptMesh,
    c: DVec3,
    r: f64,
    forward: DVec3,
    s: &BrushSettings,
    shares: &[(u32, f64)],
) -> Capture {
    let near = |shares: &[(u32, f64)]| -> Vec<(u32, DVec3, f64)> {
        shares
            .iter()
            .filter(|&&(_, w)| w > 0.0)
            .map(|&(v, w)| (v, mesh.at(v), w))
            .collect()
    };
    match kind {
        BrushKind::ElasticGrab => {
            let points = mesh
                .points_near(c, r * 3.0)
                .into_iter()
                .map(|v| (v, mesh.at(v), free(mesh, v)))
                .filter(|p| p.2 > 0.0)
                .collect();
            Capture::Elastic {
                start: c,
                r,
                points,
            }
        }
        BrushKind::Rotate => {
            let n: DVec3 = shares
                .iter()
                .map(|&(v, _)| mesh.point_normal(v))
                .sum::<DVec3>()
                .normalize_or_zero();
            let axis = if n == DVec3::ZERO { -forward } else { n };
            Capture::Rotate {
                start: c,
                axis,
                points: near(shares),
                from: None,
            }
        }
        BrushKind::Pose => pose(mesh, c, r, s),
        BrushKind::Boundary => boundary(mesh, c, r, s),
        _ => Capture::Grab {
            start: c,
            points: near(shares),
        },
    }
}

/// The new places of a capture's points under `pull`.
pub fn follow(cap: &mut Capture, mesh: &SculptMesh, pull: &Pull) -> Vec<(u32, DVec3)> {
    let strength = f64::from(pull.settings.strength);
    let sign = if pull.invert { -1.0 } else { 1.0 };
    match cap {
        Capture::Grab { points, .. } => points
            .iter()
            .map(|&(v, p, w)| (v, p + pull.delta * (w * strength)))
            .collect(),
        Capture::Elastic { start, r, points } => {
            let nu = f64::from(pull.settings.volume.clamp(0.0, 0.49));
            let amount = pull.delta.length() / *r * sign * strength;
            let mode = pull.settings.elastic;
            points
                .iter()
                .map(|&(v, p, w)| {
                    let u = kelvinlet(
                        mode,
                        p - *start,
                        *r,
                        nu,
                        pull.delta * strength,
                        amount,
                        pull.forward,
                    );
                    (v, p + u * w)
                })
                .collect()
        }
        Capture::Rotate {
            start,
            axis,
            points,
            from,
        } => {
            let flat = |d: DVec3| d - *axis * d.dot(*axis);
            let way = flat(pull.delta);
            let reach = points
                .iter()
                .map(|&(_, p, _)| p.distance(*start))
                .fold(0.0, f64::max)
                .max(1e-9);
            if from.is_none() && way.length() > reach * 0.05 {
                *from = Some(way.normalize());
            }
            let Some(f) = *from else {
                return Vec::new();
            };
            let to = way.normalize_or_zero();
            if to == DVec3::ZERO {
                return Vec::new();
            }
            let angle = f.cross(to).dot(*axis).atan2(f.dot(to)) * strength;
            points
                .iter()
                .map(|&(v, p, w)| {
                    let q = DQuat::from_axis_angle(*axis, angle * w);
                    (v, *start + q * (p - *start))
                })
                .collect()
        }
        Capture::Pose { joints, points } => {
            let target = joints[0] + pull.delta * strength;
            let moved = fabrik(joints, target);
            let n = joints.len() - 1;
            let segment: Vec<(DVec3, DQuat, DVec3)> = (0..n)
                .map(|k| {
                    let (child, pivot) = (joints[k], joints[k + 1]);
                    let (child2, pivot2) = (moved[k], moved[k + 1]);
                    let q = DQuat::from_rotation_arc(
                        (child - pivot).normalize_or_zero(),
                        (child2 - pivot2).normalize_or_zero(),
                    );
                    (pivot, q, pivot2)
                })
                .collect();
            points
                .iter()
                .map(|(v, p, m, wts)| {
                    let mut q = *p;
                    for k in (0..n).rev() {
                        let (pivot, rot, pivot2) = segment[k];
                        let rigid = pivot2 + rot * (*p - pivot);
                        q = q.lerp(rigid, wts[k]);
                    }
                    (*v, *p + (q - *p) * *m)
                })
                .collect()
        }
        Capture::Boundary(b) => boundary_follow(b, mesh, pull, strength, sign),
    }
}

/// The displacement of a regularized Kelvinlet at offset `x` from the
/// centre, scale `eps`, Poisson's ratio `nu`: Grab pulls by `force` (the
/// centre moves by it); Scale and Twist by `amount`.
fn kelvinlet(
    mode: ElasticMode,
    x: DVec3,
    eps: f64,
    nu: f64,
    force: DVec3,
    amount: f64,
    axis: DVec3,
) -> DVec3 {
    let a = 1.0 / (4.0 * std::f64::consts::PI);
    let b = a / (4.0 * (1.0 - nu));
    // The pull's matrix at x for scale e, times f; and its value at 0.
    let grab = |e: f64, f: DVec3| {
        let re = (x.length_squared() + e * e).sqrt();
        let re3 = re * re * re;
        f * ((a - b) / re + a * e * e / (2.0 * re3)) + x * (b / re3 * x.dot(f))
    };
    let at0 = |e: f64| (a - b) / e + a / (2.0 * e);
    // The radial factor of Scale and Twist at x for scale e.
    let radial = |e: f64, r2: f64| {
        let re = (r2 + e * e).sqrt();
        1.0 / re.powi(3) + 3.0 * e * e / (2.0 * re.powi(5))
    };
    match mode {
        ElasticMode::Grab => grab(eps, force / at0(eps)),
        ElasticMode::BiScale => {
            let (e1, e2) = (eps, eps * 1.1);
            let k = at0(e1) - at0(e2);
            grab(e1, force / k) - grab(e2, force / k)
        }
        ElasticMode::TriScale => {
            let (e1, e2, e3) = (eps, eps * 1.1, eps * 1.21);
            let k = at0(e1) - 2.0 * at0(e2) + at0(e3);
            grab(e1, force / k) - grab(e2, force / k) * 2.0 + grab(e3, force / k)
        }
        ElasticMode::Scale => {
            // Swells by `amount` of the offset at one ε out.
            let k = radial(eps, eps * eps);
            x * (amount * radial(eps, x.length_squared()) / k)
        }
        ElasticMode::Twist => {
            let k = radial(eps, eps * eps);
            let angle = amount * radial(eps, x.length_squared()) / k;
            DQuat::from_axis_angle(axis.normalize_or_zero(), angle) * x - x
        }
    }
}

/// Distances over the edges from `from` (each with a weight of 0), out to
/// `limit`; each reached point with its distance and the source it came
/// from (by place in `from`).
pub fn geodesic(mesh: &SculptMesh, from: &[u32], limit: f64) -> HashMap<u32, (f64, usize)> {
    let mut dist: HashMap<u32, (f64, usize)> = HashMap::new();
    let mut heap = BinaryHeap::new();
    for (i, &v) in from.iter().enumerate() {
        dist.insert(v, (0.0, i));
        heap.push(Reverse((0f64.to_bits(), v, i)));
    }
    let mut near = Vec::new();
    while let Some(Reverse((bits, v, src))) = heap.pop() {
        let d = f64::from_bits(bits);
        if dist.get(&v).is_some_and(|&(e, _)| e < d) {
            continue;
        }
        mesh.neighbours(v, &mut near);
        let p = mesh.at(v);
        for &w in &near {
            let e = d + p.distance(mesh.at(w));
            if e <= limit && dist.get(&w).is_none_or(|&(f, _)| e < f) {
                dist.insert(w, (e, src));
                heap.push(Reverse((e.to_bits(), w, src)));
            }
        }
    }
    dist
}

/// 0 at `x` ≤ 0, 1 at `x` ≥ 1, smooth between.
fn smoothstep(x: f64) -> f64 {
    let t = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Pose: joints along the surface from the point nearest `c`.
fn pose(mesh: &mut SculptMesh, c: DVec3, r: f64, s: &BrushSettings) -> Capture {
    let segments = s.segments.clamp(1, 16) as usize;
    let near = mesh.points_near(c, r);
    let Some(&start) = near
        .iter()
        .min_by(|&&a, &&b| mesh.at(a).distance(c).total_cmp(&mesh.at(b).distance(c)))
    else {
        return Capture::Pose {
            joints: vec![c, c],
            points: Vec::new(),
        };
    };
    let offset = f64::from(s.pose_offset.max(0.0));
    let band = r * 0.15;
    let at = |k: usize| r * (k as f64 + 1.0 + offset);
    let reach = at(segments - 1) + band;
    let dist = geodesic(mesh, &[start], reach);
    let mut joints = vec![c];
    for k in 0..segments {
        let d = at(k);
        let ring: Vec<DVec3> = dist
            .iter()
            .filter(|(_, (e, _))| (e - d).abs() <= band)
            .map(|(&v, _)| mesh.at(v))
            .collect();
        let joint = if ring.is_empty() {
            // The surface ends sooner: its farthest points.
            let far = dist.values().map(|&(e, _)| e).fold(0.0, f64::max);
            let ends: Vec<DVec3> = dist
                .iter()
                .filter(|(_, (e, _))| *e >= far - band)
                .map(|(&v, _)| mesh.at(v))
                .collect();
            ends.iter().sum::<DVec3>() / ends.len().max(1) as f64
        } else {
            ring.iter().sum::<DVec3>() / ring.len() as f64
        };
        joints.push(joint);
    }
    let points = dist
        .iter()
        .map(|(&v, &(d, _))| {
            let wts: Vec<f64> = (0..segments)
                .map(|k| smoothstep((at(k) - d) / (r * 0.3) + 0.5))
                .collect();
            (v, mesh.at(v), free(mesh, v), wts)
        })
        .filter(|p| p.3[segments - 1] > 0.0)
        .collect();
    Capture::Pose { joints, points }
}

/// FABRIK: the chain `joints` (tip first, the last fixed) reaching for
/// `target`, lengths kept.
fn fabrik(joints: &[DVec3], target: DVec3) -> Vec<DVec3> {
    let n = joints.len();
    let lengths: Vec<f64> = (0..n - 1)
        .map(|k| joints[k].distance(joints[k + 1]))
        .collect();
    let mut x = joints.to_vec();
    let base = joints[n - 1];
    for _ in 0..20 {
        x[0] = target;
        for k in 1..n {
            let d = (x[k] - x[k - 1]).normalize_or_zero();
            x[k] = x[k - 1] + d * lengths[k - 1];
        }
        x[n - 1] = base;
        for k in (0..n - 1).rev() {
            let d = (x[k] - x[k + 1]).normalize_or_zero();
            x[k] = x[k + 1] + d * lengths[k];
        }
        if x[0].distance(target) < 1e-9 {
            break;
        }
    }
    x
}

/// Boundary: the open edge nearest `c` and the surface within `r` of it.
fn boundary(mesh: &mut SculptMesh, c: DVec3, r: f64, s: &BrushSettings) -> Capture {
    let empty = Capture::Boundary(Box::new(BoundaryCapture {
        points: Vec::new(),
        edge: Vec::new(),
        centre: c,
        axis: DVec3::Z,
    }));
    let near = mesh.points_near(c, r);
    let Some(first) = near
        .into_iter()
        .filter(|&v| mesh.is_boundary(v))
        .min_by(|&a, &b| mesh.at(a).distance(c).total_cmp(&mesh.at(b).distance(c)))
    else {
        return empty;
    };
    // Walk the loop in order.
    let mut lp = vec![first];
    let mut nb = Vec::new();
    let mut seen = std::collections::HashSet::from([first]);
    loop {
        let v = *lp.last().unwrap_or(&first);
        mesh.neighbours(v, &mut nb);
        let next = nb
            .iter()
            .copied()
            .find(|&w| !seen.contains(&w) && mesh.edge_triangles(v, w) == 1);
        match next {
            Some(w) if lp.len() < 200_000 => {
                seen.insert(w);
                lp.push(w);
            }
            _ => break,
        }
    }
    let centre = lp.iter().map(|&v| mesh.at(v)).sum::<DVec3>() / lp.len() as f64;
    // Newell's normal of the loop.
    let mut axis = DVec3::ZERO;
    for i in 0..lp.len() {
        let (a, b) = (mesh.at(lp[i]), mesh.at(lp[(i + 1) % lp.len()]));
        axis += DVec3::new(
            (a.y - b.y) * (a.z + b.z),
            (a.z - b.z) * (a.x + b.x),
            (a.x - b.x) * (a.y + b.y),
        );
    }
    let axis = axis.normalize_or(DVec3::Z);
    let edge: Vec<(DVec3, DVec3, DVec3)> = (0..lp.len())
        .map(|i| {
            let v = lp[i];
            let p = mesh.at(v);
            let n = mesh.point_normal(v);
            mesh.neighbours(v, &mut nb);
            let mid = nb.iter().map(|&w| mesh.at(w)).sum::<DVec3>() / nb.len().max(1) as f64;
            let o = p - mid;
            let out = (o - n * o.dot(n)).normalize_or_zero();
            let prev = mesh.at(lp[(i + lp.len() - 1) % lp.len()]);
            let next = mesh.at(lp[(i + 1) % lp.len()]);
            let along = (next - prev).normalize_or_zero();
            (out, along, p - out * r)
        })
        .collect();
    let dist = geodesic(mesh, &lp, r);
    let points = dist
        .iter()
        .map(|(&v, &(d, src))| {
            let w = s.fade(d / r) * free(mesh, v);
            (v, mesh.at(v), w, src, mesh.point_normal(v))
        })
        .filter(|p| p.2 > 0.0)
        .collect();
    Capture::Boundary(Box::new(BoundaryCapture {
        points,
        edge,
        centre,
        axis,
    }))
}

fn boundary_follow(
    b: &BoundaryCapture,
    mesh: &SculptMesh,
    pull: &Pull,
    strength: f64,
    sign: f64,
) -> Vec<(u32, DVec3)> {
    // How far: the pointer's move over the loop's reach from its middle.
    let reach = b
        .edge
        .iter()
        .map(|e| e.2.distance(b.centre))
        .fold(0.0, f64::max)
        .max(1e-6);
    let amount = pull.delta.length() / reach * sign * strength;
    let mut near = Vec::new();
    b.points
        .iter()
        .map(|&(v, p, w, src, n)| {
            let (out, along, pivot) = b.edge[src];
            let q = match pull.settings.boundary {
                BoundaryMode::Grab => p + pull.delta * (w * strength),
                BoundaryMode::Expand => p + out * (amount * reach * w),
                BoundaryMode::Inflate => p + n * (amount * reach * w),
                BoundaryMode::Bend => {
                    pivot + DMat3::from_axis_angle(along, amount * w) * (p - pivot)
                }
                BoundaryMode::Twist => {
                    b.centre + DMat3::from_axis_angle(b.axis, amount * w) * (p - b.centre)
                }
                BoundaryMode::Smooth => {
                    let now = mesh.at(v);
                    mesh.neighbours(v, &mut near);
                    let mid =
                        near.iter().map(|&u| mesh.at(u)).sum::<DVec3>() / near.len().max(1) as f64;
                    now + (mid - now) * (amount.abs().min(1.0) * w)
                }
            };
            (v, q)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kelvinlet_pull_moves_its_centre_exactly_and_fades() {
        let f = DVec3::new(0.0, 0.0, 2.0);
        for mode in [
            ElasticMode::Grab,
            ElasticMode::BiScale,
            ElasticMode::TriScale,
        ] {
            let u0 = kelvinlet(mode, DVec3::ZERO, 5.0, 0.4, f, 0.0, DVec3::Z);
            assert!((u0 - f).length() < 1e-9, "{mode:?} {u0}");
            let far = kelvinlet(mode, DVec3::new(15.0, 0.0, 0.0), 5.0, 0.4, f, 0.0, DVec3::Z);
            assert!(far.z.abs() < f.z * 0.5, "{mode:?} {far}");
        }
        // Bi- and tri-scale fall off faster than one scale.
        let at = |m| kelvinlet(m, DVec3::new(8.0, 0.0, 0.0), 5.0, 0.4, f, 0.0, DVec3::Z).z;
        assert!(at(ElasticMode::BiScale) < at(ElasticMode::Grab));
        assert!(at(ElasticMode::TriScale) < at(ElasticMode::BiScale));
        // Scale swells along the offset; twist turns about the axis.
        let x = DVec3::new(3.0, 0.0, 0.0);
        let s = kelvinlet(ElasticMode::Scale, x, 5.0, 0.4, f, 0.2, DVec3::Z);
        assert!(s.x > 0.0 && s.y.abs() < 1e-12);
        let t = kelvinlet(ElasticMode::Twist, x, 5.0, 0.4, f, 0.2, DVec3::Z);
        assert!(t.y > 0.0 && t.z.abs() < 1e-12);
    }

    #[test]
    fn fabrik_reaches_and_keeps_lengths() {
        let joints = [
            DVec3::new(0.0, 0.0, 2.0),
            DVec3::new(0.0, 0.0, 1.0),
            DVec3::ZERO,
        ];
        let target = DVec3::new(1.0, 0.0, 1.5);
        let x = fabrik(&joints, target);
        assert!(x[0].distance(target) < 1e-6);
        assert_eq!(x[2], DVec3::ZERO);
        assert!((x[0].distance(x[1]) - 1.0).abs() < 1e-9);
        assert!((x[1].distance(x[2]) - 1.0).abs() < 1e-9);
    }
}
