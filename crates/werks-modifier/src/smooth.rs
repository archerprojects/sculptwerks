//! SculptWerks — Smooth and Denoise | v0.0.39 | Tuesday 1 December 2026
//!
//! Smoothing and denoising the suite shares, taken for the Smooth,
//! Laplacian Smooth and Corrective Smooth modifiers (production notes §4.4,
//! SD-SW-005). Free of UI: a mesh and its values in, the points moved out
//! as one [`Edit`].
//!
//! Every formula is MeshLab's, read from vcglib's
//! `vcg/complex/algorithms/smooth.h` (devel), with MeshLab's defaults from
//! `filter_unsharp.cpp` (Monday 23 November 2026):
//!
//! * **Laplacian:** each point to the average of its neighbours, uniform
//!   or cotangent-weighted; 3 steps.
//! * **Taubin** (`VertexCoordTaubin`): each step a Laplacian move by `λ`,
//!   then another by `μ`, recomputed between; λ 0.5, μ −0.53, 10 steps
//!   (`kpb = 1/λ + 1/μ`, 0.01 to 0.1 good, after Taubin's paper): smooths
//!   without shrinking.
//! * **HC** (`VertexCoordLaplacianHC`; Vollmer, Mencl, Müller, "Improved
//!   Laplacian Smoothing of Noisy Surface Meshes", Eurographics 1999): with
//!   `s` the neighbours' average and `d` the neighbours' average of their
//!   own `s − p`, the point goes to `s − (s − p) β + d (1 − β)`; β 0.5.
//! * **Two-Step Denoise** (`VertexCoordPasoDoble`; Overwatch, Monday 23
//!   November 2026: MeshLab's, verified, in place of Sun et al. 2007,
//!   whose text could not be reached): face normals averaged over the
//!   faces sharing a point with each, weight `(cos − σ)²` where `cos ≥ σ`
//!   (σ the cosine of the Feature Angle; sharper edges keep apart), then
//!   points fitted to them (`FastFitMesh`): each moves by the mean over its
//!   faces of `n (n · (c − p))`, `c` the face's centre. MeshLab's 60°, 3
//!   rounds of 20 normal steps and 20 fitting steps.
//!
//! **What moves.** Points at one place move as one, so an STL's seams do
//! not open. Open-boundary points stay put with Keep Boundary; with a
//! selection only its points move; the points of a locked vertex group
//! never move (Blender's lock).
//!
//! **Taubin's cotangent switch** (0.0.39): Taubin takes a
//! `cotangent` switch, its steps toward the cotangent-weighted average, for
//! Laplacian Smooth (Overwatch, Tuesday 1 December 2026).

use werks_geom::DVec3;
use werks_mesh::history::Edit;
use werks_mesh::raw::RawMesh;

/// Smooth's method.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Method {
    /// The neighbours' average, cotangent-weighted if `cotangent`.
    Laplacian {
        /// Cotangent weights, else uniform.
        cotangent: bool,
    },
    /// A move by `lambda`, then by `mu` (negative), each step, toward the
    /// cotangent-weighted average if `cotangent` (Laplacian Smooth).
    Taubin {
        /// The forward factor.
        lambda: f64,
        /// The backward factor, below −λ.
        mu: f64,
        /// Cotangent weights, else uniform.
        cotangent: bool,
    },
    /// Laplacian with the HC push back, by `beta`.
    Hc {
        /// The push back's share.
        beta: f64,
    },
}

/// Smooth's values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SmoothValues {
    /// The method.
    pub method: Method,
    /// Steps.
    pub steps: usize,
    /// Open-boundary points stay put.
    pub keep_boundary: bool,
}

/// Denoise's values (MeshLab's defaults in [`DenoiseValues::default`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DenoiseValues {
    /// Faces whose normals differ by more than this keep apart, degrees.
    pub feature_angle: f64,
    /// Rounds of normal steps then fitting steps.
    pub rounds: usize,
    /// Normal-averaging steps a round.
    pub normal_steps: usize,
    /// Point-fitting steps a round.
    pub fit_steps: usize,
    /// Open-boundary points stay put.
    pub keep_boundary: bool,
}

impl Default for DenoiseValues {
    fn default() -> Self {
        Self {
            feature_angle: 60.0,
            rounds: 3,
            normal_steps: 20,
            fit_steps: 20,
            keep_boundary: true,
        }
    }
}

/// The mesh as places (points at one place as one), its live faces over
/// places, the neighbours of each place, and which places may move.
struct Work {
    /// Each raw point's place.
    place: Vec<u32>,
    /// Each place's position.
    at: Vec<DVec3>,
    /// Live faces, by place.
    faces: Vec<Vec<u32>>,
    /// Each place's neighbours, by place, each once.
    near: Vec<Vec<u32>>,
    /// Each place's faces, by number in `faces`.
    of: Vec<Vec<u32>>,
    /// May move.
    free: Vec<bool>,
}

impl Work {
    fn new(mesh: &RawMesh, keep_boundary: bool) -> Work {
        let (place, places) = mesh.coincident_groups();
        let mut at = vec![DVec3::ZERO; places];
        for (v, &g) in place.iter().enumerate() {
            at[g as usize] = DVec3::from(mesh.positions()[v].map(f64::from));
        }
        let faces: Vec<Vec<u32>> = (0..mesh.face_count())
            .filter(|&f| mesh.is_live(f))
            .map(|f| mesh.face(f).iter().map(|&v| place[v as usize]).collect())
            .collect();
        let mut near: Vec<Vec<u32>> = vec![Vec::new(); places];
        let mut of: Vec<Vec<u32>> = vec![Vec::new(); places];
        let mut sides: Vec<(u32, u32)> = Vec::new();
        for (i, f) in faces.iter().enumerate() {
            for k in 0..f.len() {
                let (a, b) = (f[k], f[(k + 1) % f.len()]);
                if a == b {
                    continue;
                }
                near[a as usize].push(b);
                near[b as usize].push(a);
                of[a as usize].push(i as u32);
                sides.push((a.min(b), a.max(b)));
            }
        }
        for n in &mut near {
            n.sort_unstable();
            n.dedup();
        }
        for o in &mut of {
            o.sort_unstable();
            o.dedup();
        }
        // Which places move: used by a face; not on an open boundary with
        // Keep Boundary; in the selection, if there is one; in no locked
        // group.
        let mut free: Vec<bool> = of.iter().map(|o| !o.is_empty()).collect();
        if keep_boundary {
            sides.sort_unstable();
            let mut i = 0;
            while i < sides.len() {
                let mut j = i;
                while j < sides.len() && sides[j] == sides[i] {
                    j += 1;
                }
                if j - i == 1 {
                    free[sides[i].0 as usize] = false;
                    free[sides[i].1 as usize] = false;
                }
                i = j;
            }
        }
        let scope = werks_mesh::selection::moving_points(mesh);
        if !scope.is_empty() {
            let mut chosen = vec![false; places];
            for v in scope {
                chosen[place[v as usize] as usize] = true;
            }
            for (f, c) in free.iter_mut().zip(chosen) {
                *f &= c;
            }
        }
        for g in mesh.vertex_groups().iter().filter(|g| g.locked) {
            for v in 0..mesh.vertex_count() {
                if g.weight(v).is_some() {
                    free[place[v] as usize] = false;
                }
            }
        }
        Work {
            place,
            at,
            faces,
            near,
            of,
            free,
        }
    }

    /// Each place's neighbours' average (uniform), itself where it has
    /// none.
    fn average(&self) -> Vec<DVec3> {
        (0..self.at.len())
            .map(|i| {
                let n = &self.near[i];
                if n.is_empty() {
                    self.at[i]
                } else {
                    n.iter().map(|&j| self.at[j as usize]).sum::<DVec3>() / n.len() as f64
                }
            })
            .collect()
    }

    /// Each place's cotangent-weighted neighbours' average (weights below 0
    /// taken as 0; uniform where they sum to nothing).
    fn cotangent_average(&self) -> Vec<DVec3> {
        let mut sum = vec![DVec3::ZERO; self.at.len()];
        let mut weight = vec![0.0f64; self.at.len()];
        for f in &self.faces {
            for i in 1..f.len().saturating_sub(1) {
                let t = [f[0], f[i], f[i + 1]];
                for k in 0..3 {
                    let (o, a, b) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
                    let (u, v) = (
                        self.at[a as usize] - self.at[o as usize],
                        self.at[b as usize] - self.at[o as usize],
                    );
                    let cross = u.cross(v).length();
                    if cross < 1e-18 {
                        continue;
                    }
                    let cot = (u.dot(v) / cross).max(0.0) / 2.0;
                    sum[a as usize] += self.at[b as usize] * cot;
                    weight[a as usize] += cot;
                    sum[b as usize] += self.at[a as usize] * cot;
                    weight[b as usize] += cot;
                }
            }
        }
        let uniform = self.average();
        (0..self.at.len())
            .map(|i| {
                if weight[i] > 1e-18 {
                    sum[i] / weight[i]
                } else {
                    uniform[i]
                }
            })
            .collect()
    }

    /// Moves every free place to `to`.
    fn set(&mut self, to: &[DVec3]) {
        for ((at, &free), &to) in self.at.iter_mut().zip(&self.free).zip(to) {
            if free {
                *at = to;
            }
        }
    }

    /// The edit moving `mesh`'s points to their places' positions.
    fn edit(&self, mesh: &RawMesh) -> Edit {
        let moved = (0..mesh.vertex_count())
            .filter_map(|v| {
                let before = mesh.positions()[v];
                let p = self.at[self.place[v] as usize];
                let after = [p.x as f32, p.y as f32, p.z as f32];
                (after != before).then_some((v as u32, before, after))
            })
            .collect();
        Edit {
            moved,
            ..Edit::default()
        }
    }
}

/// Smooths `mesh` by `values`: the points moved, one edit.
pub fn smooth(mesh: &RawMesh, values: &SmoothValues) -> Edit {
    let mut w = Work::new(mesh, values.keep_boundary);
    for _ in 0..values.steps {
        match values.method {
            Method::Laplacian { cotangent } => {
                let to = if cotangent {
                    w.cotangent_average()
                } else {
                    w.average()
                };
                w.set(&to);
            }
            Method::Taubin {
                lambda,
                mu,
                cotangent,
            } => {
                for factor in [lambda, mu] {
                    let avg = if cotangent {
                        w.cotangent_average()
                    } else {
                        w.average()
                    };
                    let to: Vec<DVec3> = (0..w.at.len())
                        .map(|i| w.at[i] + (avg[i] - w.at[i]) * factor)
                        .collect();
                    w.set(&to);
                }
            }
            Method::Hc { beta } => {
                let s = w.average();
                let b: Vec<DVec3> = (0..w.at.len()).map(|i| s[i] - w.at[i]).collect();
                let to: Vec<DVec3> = (0..w.at.len())
                    .map(|i| {
                        let n = &w.near[i];
                        if n.is_empty() {
                            return w.at[i];
                        }
                        let d = n.iter().map(|&j| b[j as usize]).sum::<DVec3>() / n.len() as f64;
                        s[i] - (s[i] - w.at[i]) * beta + d * (1.0 - beta)
                    })
                    .collect();
                w.set(&to);
            }
        }
    }
    w.edit(mesh)
}

/// Denoises `mesh` by `values` (Two-Step): the points moved, one edit.
pub fn denoise(mesh: &RawMesh, values: &DenoiseValues) -> Edit {
    let mut w = Work::new(mesh, values.keep_boundary);
    let sigma = values.feature_angle.to_radians().cos().max(0.0);
    // Each face's faces sharing a point with it.
    let around: Vec<Vec<u32>> = w
        .faces
        .iter()
        .map(|f| {
            let mut a: Vec<u32> = f
                .iter()
                .flat_map(|&p| w.of[p as usize].iter().copied())
                .collect();
            a.sort_unstable();
            a.dedup();
            a
        })
        .collect();
    let normal = |at: &[DVec3], f: &[u32]| {
        (1..f.len().saturating_sub(1))
            .map(|i| {
                let (a, b, c) = (at[f[0] as usize], at[f[i] as usize], at[f[i + 1] as usize]);
                (b - a).cross(c - a)
            })
            .sum::<DVec3>()
            .normalize_or_zero()
    };
    for _ in 0..values.rounds {
        let mut n: Vec<DVec3> = w.faces.iter().map(|f| normal(&w.at, f)).collect();
        for _ in 0..values.normal_steps {
            n = (0..n.len())
                .map(|f| {
                    let mut sum = DVec3::ZERO;
                    for &g in &around[f] {
                        let cos = n[g as usize].dot(n[f]).clamp(0.0001, 1.0);
                        if cos >= sigma {
                            let wgt = cos - sigma;
                            sum += n[g as usize] * (wgt * wgt);
                        }
                    }
                    sum.try_normalize().unwrap_or(n[f])
                })
                .collect();
        }
        for _ in 0..values.fit_steps {
            let centre: Vec<DVec3> = w
                .faces
                .iter()
                .map(|f| f.iter().map(|&p| w.at[p as usize]).sum::<DVec3>() / f.len() as f64)
                .collect();
            let to: Vec<DVec3> = (0..w.at.len())
                .map(|p| {
                    let faces = &w.of[p];
                    if faces.is_empty() {
                        return w.at[p];
                    }
                    let sum: DVec3 = faces
                        .iter()
                        .map(|&f| {
                            let nf = n[f as usize];
                            nf * nf.dot(centre[f as usize] - w.at[p])
                        })
                        .sum();
                    w.at[p] + sum / faces.len() as f64
                })
                .collect();
            w.set(&to);
        }
    }
    w.edit(mesh)
}

#[cfg(test)]
mod tests {
    use super::*;
    use werks_mesh::history::History;

    /// A UV sphere of radius 10 (`rings` × `segments`), each point pushed
    /// out or in by up to `noise` mm, deterministically.
    fn sphere(rings: usize, segments: usize, noise: f64) -> RawMesh {
        let mut m = RawMesh::new("sphere");
        let mut seed = 12345u64;
        let mut rnd = || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((seed >> 33) as f64 / (1u64 << 31) as f64) * 2.0 - 1.0
        };
        m.add_vertex([0.0, 0.0, 10.0]);
        for r in 1..rings {
            let th = std::f64::consts::PI * r as f64 / rings as f64;
            for s in 0..segments {
                let ph = std::f64::consts::TAU * s as f64 / segments as f64;
                let rad = 10.0 + noise * rnd();
                let p = DVec3::new(th.sin() * ph.cos(), th.sin() * ph.sin(), th.cos()) * rad;
                m.add_vertex([p.x as f32, p.y as f32, p.z as f32]);
            }
        }
        m.add_vertex([0.0, 0.0, -10.0]);
        let ring = |r: usize, s: usize| (1 + (r - 1) * segments + s % segments) as u32;
        let south = (1 + (rings - 1) * segments) as u32;
        for s in 0..segments {
            m.add_face(&[0, ring(1, s), ring(1, s + 1)]);
            m.add_face(&[south, ring(rings - 1, s + 1), ring(rings - 1, s)]);
        }
        for r in 1..rings - 1 {
            for s in 0..segments {
                m.add_face(&[
                    ring(r, s),
                    ring(r + 1, s),
                    ring(r + 1, s + 1),
                    ring(r, s + 1),
                ]);
            }
        }
        m
    }

    /// The spread of the points' distances from the centre, and their mean.
    fn radii(m: &RawMesh) -> (f64, f64) {
        let r: Vec<f64> = m
            .positions()
            .iter()
            .map(|p| DVec3::from(p.map(f64::from)).length())
            .collect();
        let mean = r.iter().sum::<f64>() / r.len() as f64;
        let var = r.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / r.len() as f64;
        (var.sqrt(), mean)
    }

    /// Roughness: the mean distance of each point from its neighbours'
    /// average.
    fn roughness(m: &RawMesh) -> f64 {
        let w = Work::new(m, false);
        let avg = w.average();
        (0..w.at.len())
            .map(|i| (avg[i] - w.at[i]).length())
            .sum::<f64>()
            / w.at.len() as f64
    }

    fn applied(m: &RawMesh, e: Edit) -> RawMesh {
        let mut out = m.clone();
        History::default().apply(&mut out, e);
        out
    }

    #[test]
    fn every_method_smooths_and_taubin_keeps_the_size() {
        let m = sphere(24, 48, 0.3);
        let rough = roughness(&m);
        let run = |method, steps| {
            applied(
                &m,
                smooth(
                    &m,
                    &SmoothValues {
                        method,
                        steps,
                        keep_boundary: true,
                    },
                ),
            )
        };
        let lap = run(Method::Laplacian { cotangent: false }, 10);
        let cot = run(Method::Laplacian { cotangent: true }, 10);
        let tau = run(
            Method::Taubin {
                lambda: 0.5,
                mu: -0.53,
                cotangent: false,
            },
            10,
        );
        let hc = run(Method::Hc { beta: 0.5 }, 10);
        for (name, out) in [
            ("laplacian", &lap),
            ("cotangent", &cot),
            ("taubin", &tau),
            ("hc", &hc),
        ] {
            assert!(
                roughness(out) < rough / 2.0,
                "{name}: {} from {rough}",
                roughness(out)
            );
        }
        let shrink = |out: &RawMesh| 10.0 - radii(out).1;
        assert!(
            shrink(&tau) < shrink(&lap) / 3.0,
            "taubin {} lap {}",
            shrink(&tau),
            shrink(&lap)
        );
        assert!(
            shrink(&hc) < shrink(&lap),
            "hc {} lap {}",
            shrink(&hc),
            shrink(&lap)
        );
    }

    #[test]
    fn denoise_keeps_a_boxs_edges_sharp() {
        // A 20 mm box of 8 × 8 quads a side, points nudged by 0.2 mm.
        let mut m = RawMesh::new("box");
        let n = 8usize;
        let mut seed = 99u64;
        let mut rnd = || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((seed >> 33) as f64 / (1u64 << 31) as f64) * 2.0 - 1.0
        };
        let mut index = std::collections::HashMap::new();
        let mut point = |m: &mut RawMesh, p: [i64; 3], rnd: &mut dyn FnMut() -> f64| {
            *index.entry(p).or_insert_with(|| {
                let on_edge = p.iter().filter(|&&c| c == 0 || c == n as i64).count() >= 2;
                let k = if on_edge { 0.0 } else { 0.2 };
                let q = p.map(|c| c as f64 * 20.0 / n as f64);
                m.add_vertex([
                    (q[0] + k * rnd()) as f32,
                    (q[1] + k * rnd()) as f32,
                    (q[2] + k * rnd()) as f32,
                ])
            })
        };
        let n_i = n as i64;
        for axis in 0..3 {
            for side in [0, n_i] {
                for i in 0..n_i {
                    for j in 0..n_i {
                        let corner = |a: i64, b: i64| {
                            let mut p = [0i64; 3];
                            p[axis] = side;
                            p[(axis + 1) % 3] = a;
                            p[(axis + 2) % 3] = b;
                            p
                        };
                        let mut q: Vec<u32> = [
                            corner(i, j),
                            corner(i + 1, j),
                            corner(i + 1, j + 1),
                            corner(i, j + 1),
                        ]
                        .into_iter()
                        .map(|p| point(&mut m, p, &mut rnd))
                        .collect();
                        if side == 0 {
                            q.reverse();
                        }
                        m.add_face(&q);
                    }
                }
            }
        }
        let flatness = |m: &RawMesh| {
            // How far the top face's inner points are from z = 20.
            m.positions()
                .iter()
                .filter(|p| p[2] > 15.0 && p[0] > 3.0 && p[0] < 17.0 && p[1] > 3.0 && p[1] < 17.0)
                .map(|p| (f64::from(p[2]) - 20.0).abs())
                .fold(0.0, f64::max)
        };
        let corner_before = m
            .positions()
            .iter()
            .find(|p| p[0] > 19.9 && p[1] > 19.9 && p[2] > 19.9)
            .copied()
            .unwrap();
        let out = applied(&m, denoise(&m, &DenoiseValues::default()));
        assert!(
            flatness(&out) < flatness(&m) / 3.0,
            "{} from {}",
            flatness(&out),
            flatness(&m)
        );
        // The corner stays at its corner: the edges stay sharp.
        let corner = out
            .positions()
            .iter()
            .min_by(|a, b| {
                let d =
                    |p: &&[f32; 3]| (DVec3::from(p.map(f64::from)) - DVec3::splat(20.0)).length();
                d(a).total_cmp(&d(b))
            })
            .unwrap();
        let moved = (DVec3::from(corner.map(f64::from))
            - DVec3::from(corner_before.map(f64::from)))
        .length();
        assert!(moved < 0.05, "corner moved {moved}");
    }

    #[test]
    fn seams_boundaries_locks_and_the_selection_hold() {
        // A 4 × 4 sheet of quads, the middle points raised; the left column
        // split (its own copies of each point), a locked group, a selection.
        let mut m = RawMesh::new("sheet");
        for y in 0..5 {
            for x in 0..5 {
                let z = if (1..4).contains(&x) && (1..4).contains(&y) {
                    1.0
                } else {
                    0.0
                };
                m.add_vertex([x as f32, y as f32, z]);
            }
        }
        let at = |x: u32, y: u32| y * 5 + x;
        for y in 0..4 {
            for x in 0..4 {
                m.add_face(&[at(x, y), at(x + 1, y), at(x + 1, y + 1), at(x, y + 1)]);
            }
        }
        // A copy of point (2, 2) used by one face: a seam.
        let copy = m.add_vertex(m.positions()[at(2, 2) as usize]);
        let f = (0..m.face_count())
            .find(|&f| m.face(f).contains(&at(2, 2)))
            .unwrap();
        let corners: Vec<u32> = m
            .face(f)
            .iter()
            .map(|&v| if v == at(2, 2) { copy } else { v })
            .collect();
        m.set_removed(f, true);
        m.add_face(&corners);
        let values = SmoothValues {
            method: Method::Laplacian { cotangent: false },
            steps: 3,
            keep_boundary: true,
        };
        let out = applied(&m, smooth(&m, &values));
        assert_eq!(
            out.positions()[copy as usize],
            out.positions()[at(2, 2) as usize],
            "seam"
        );
        assert!(
            out.positions()[at(2, 2) as usize][2] < 1.0,
            "the middle moved"
        );
        assert_eq!(
            out.positions()[at(0, 0) as usize],
            [0.0, 0.0, 0.0],
            "boundary"
        );
        // A locked group holds its point.
        let mut locked = m.clone();
        let g = locked.insert_vertex_group(0, "hold".into());
        locked.set_weight(g, at(2, 2) as usize, Some(1.0));
        locked.set_vertex_group_locked(g, true);
        let out = applied(&locked, smooth(&locked, &values));
        assert_eq!(out.positions()[at(2, 2) as usize][2], 1.0, "locked");
        // With a selection only its points move: (1, 1) selected, (3, 3) not.
        let mut chosen = m.clone();
        chosen.set_point_selected(at(1, 1) as usize, true);
        let out = applied(&chosen, smooth(&chosen, &values));
        assert!(
            out.positions()[at(1, 1) as usize][2] < 1.0,
            "selected moved"
        );
        assert_eq!(out.positions()[at(3, 3) as usize][2], 1.0, "not selected");
    }
}
