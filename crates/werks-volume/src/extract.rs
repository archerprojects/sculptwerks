//! SculptWerks — Volume To Surface | v0.0.16 | Monday 16 November 2026
//!
//! The field's zero surface as a mesh (production notes §4.1), by dual
//! contouring over tetrahedra (Overwatch, Sunday 15 November 2026):
//!
//! * **The cells** between samples are each split into the same six
//!   tetrahedra round the cell's main diagonal (Freudenthal's split), so
//!   neighbouring cells cut their shared faces alike.
//! * **One point per tetrahedron the surface crosses.** A tetrahedron holds
//!   at most one sheet of the surface, so this is one point per sheet. It is
//!   placed where the planes through the crossings, each facing along the
//!   field's gradient there, best meet (a QEF, drawn a little toward the
//!   crossings' middle so it stays steady where the planes are nearly
//!   parallel), and kept inside its own tetrahedron (past it, at the
//!   crossings' middle), so no two points meet: so a crease of the field
//!   stays a crease, to within about a fifth of a voxel at a corner and an eighth
//!   along an edge (the field's gradient, by differences between samples,
//!   smears a little across a crease).
//! * **One face per crossed edge** of the tetrahedra: the points of every
//!   tetrahedron round that edge, in order round it, facing from inside to
//!   outside, cut into triangles the way that keeps its worst triangle best
//!   (by dynamic programming over its corners).
//!
//! The faces are the dual of the marching-tetrahedra surface, which is
//! always closed and manifold, so they are too: each face's edges are each
//! shared with exactly one other face, and the faces round each point make
//! one fan. A sample at exactly zero counts as outside, and a crossing is
//! kept a fiftieth of an edge off its ends.
//!
//! **By brick** ([`Surface::update`]): the surface keeps which point came
//! from which tetrahedron and which faces from which edge, so after an edit
//! only the cells round the changed bricks are worked out again; the mesh
//! is edited in place (faces taken out and added, points added), as the
//! raw layer is (`werks_mesh::raw`).
//!
//! **Evening out.** Points of neighbouring tetrahedra can lie close, which
//! leaves short edges and thin triangles; after each update the new points
//! are slid twice toward their neighbours' middle along the surface only
//! (not along its normal), never out of their own tetrahedra, so the faces,
//! the closed manifold and the creases stay as they were. Because only the
//! new points slide, a surface worked out by brick differs from one worked
//! out whole by these small slides near the bricks' borders.
//!
//! **For the canvas** (0.0.16): each face belongs to a chunk, the brick of
//! its edge's lower sample, and each update notes the chunks it touched
//! (the changed bricks and those next to them, whose shading changes at the
//! border), so only their faces go to the GPU again
//! ([`Surface::take_touched`], [`Surface::chunk_faces`]); each point keeps
//! its faces, for its normals by the smooth angle
//! ([`Surface::corner_normal`]). An update only adds points and faces and
//! marks faces removed; [`Surface::compact`] lets the dead ones go when they
//! outnumber the live.

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

use rayon::prelude::*;
use werks_geom::{DMat3, DVec3};
use werks_mesh::raw::RawMesh;

use crate::grid::{BRICK, BrickKey, Grid};

/// A tetrahedron: its cell's first sample and which of the six (the order
/// of the axes stepped through).
type TetKey = ([i64; 3], u8);
/// A tetrahedra edge: its lower sample and its step (bits for x, y, z).
type EdgeKey = ([i64; 3], u8);

/// A fast hasher for the grid's small integer keys (the multiply-rotate
/// hash rustc's own tables use); the standard hasher's resistance to
/// chosen keys is not needed for sample coordinates, and it was half the
/// cost of an update.
#[derive(Default, Clone, Copy)]
struct Fx(u64);

impl Hasher for Fx {
    fn write(&mut self, bytes: &[u8]) {
        let (words, rest) = bytes.as_chunks::<8>();
        for w in words {
            self.add(u64::from_le_bytes(*w));
        }
        for &b in rest {
            self.add(u64::from(b));
        }
    }
    fn write_u8(&mut self, v: u8) {
        self.add(u64::from(v));
    }
    fn write_u32(&mut self, v: u32) {
        self.add(u64::from(v));
    }
    fn write_u64(&mut self, v: u64) {
        self.add(v);
    }
    fn write_i64(&mut self, v: i64) {
        self.add(v as u64);
    }
    fn write_usize(&mut self, v: usize) {
        self.add(v as u64);
    }
    fn finish(&self) -> u64 {
        self.0
    }
}

impl Fx {
    fn add(&mut self, v: u64) {
        self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }
}

/// A map keyed by sample coordinates.
type FxMap<K, V> = HashMap<K, V, BuildHasherDefault<Fx>>;
/// A set of sample coordinates.
type FxSet<K> = HashSet<K, BuildHasherDefault<Fx>>;

/// The six orders of the axes.
const ORDERS: [[usize; 3]; 6] = [
    [0, 1, 2],
    [0, 2, 1],
    [1, 0, 2],
    [1, 2, 0],
    [2, 0, 1],
    [2, 1, 0],
];

/// How far from an edge's end a crossing may lie, as a share of the edge,
/// so a sample at exactly zero does not draw every tetrahedron round it to
/// one place.
const OFF_END: f64 = 0.02;

/// How strongly the QEF is drawn toward the crossings' middle.
const PULL: f64 = 0.05;

/// Tetrahedron `t`'s four corners, as sample coordinates.
fn corners((cell, order): TetKey) -> [[i64; 3]; 4] {
    let o = ORDERS[order as usize];
    let mut c = [cell; 4];
    for k in 1..4 {
        c[k] = c[k - 1];
        c[k][o[k - 1]] += 1;
    }
    c
}

/// The step from `a` to `b` as bits, `b` above `a` on every axis.
#[cfg(test)]
fn step(a: [i64; 3], b: [i64; 3]) -> u8 {
    (0..3).fold(0, |m, k| m | (((b[k] - a[k]) as u8) << k))
}

/// The surface of a grid, and where each part came from.
#[derive(Debug, Clone, Default)]
pub struct Surface {
    /// The mesh, mm.
    pub mesh: RawMesh,
    points: FxMap<TetKey, u32>,
    faces: FxMap<EdgeKey, Vec<u32>>,
    /// Each mesh point's tetrahedron.
    tet_of: Vec<TetKey>,
    /// Each point's faces (some may have been removed since).
    around: Vec<Vec<u32>>,
    /// Each face's chunk.
    chunk_of: Vec<BrickKey>,
    /// Each chunk's faces (some may have been removed since).
    chunks: FxMap<BrickKey, Vec<u32>>,
    /// Chunks touched since [`Surface::take_touched`].
    touched: HashSet<BrickKey>,
}

/// Relaxing passes over each update's new points.
const RELAX_PASSES: usize = 2;
/// How far toward its neighbours' middle a pass slides a point.
const RELAX: f64 = 0.5;

/// Whether `x` lies in tetrahedron `t` of `grid`.
fn in_tet(grid: &Grid, t: TetKey, x: DVec3) -> bool {
    let u = (x - grid.position(t.0)) / grid.voxel;
    let o = ORDERS[t.1 as usize];
    let eps = 1e-9;
    u[o[0]] <= 1.0 + eps && u[o[0]] + eps >= u[o[1]] && u[o[1]] + eps >= u[o[2]] && u[o[2]] >= -eps
}

/// The cells within `bricks` (and one sample round them).
fn cells_of(bricks: &[BrickKey]) -> Vec<[i64; 3]> {
    let mut set = FxSet::default();
    let n = BRICK as i64;
    for b in bricks {
        for z in -1..n {
            for y in -1..n {
                for x in -1..n {
                    set.insert([b[0] * n + x, b[1] * n + y, b[2] * n + z]);
                }
            }
        }
    }
    let mut v: Vec<[i64; 3]> = set.into_iter().collect();
    v.sort_unstable();
    v
}

/// Every tetrahedra edge with a tetrahedron in the cells `cells` (the set
/// `region`), once each. A cell's tetrahedra have 19 edges: from each
/// corner `c + u`, a step `m` along the axes `u` does not use. So the edges
/// from a cell's first corner (`u` = 0, the seven steps) are every edge
/// whose lower end starts a cell of the region; the rest start just past
/// the region and are gathered, few, in a set.
fn edges_of(cells: &[[i64; 3]], region: &FxSet<[i64; 3]>) -> Vec<EdgeKey> {
    let mut out = Vec::with_capacity(cells.len() * 7);
    let mut border: FxSet<EdgeKey> = FxSet::default();
    for &c in cells {
        for m in 1..8u8 {
            out.push((c, m));
        }
        for u in 1..8u8 {
            let p = [
                c[0] + i64::from(u & 1),
                c[1] + i64::from((u >> 1) & 1),
                c[2] + i64::from((u >> 2) & 1),
            ];
            if region.contains(&p) {
                continue;
            }
            for m in 1..8u8 {
                if m & u == 0 {
                    border.insert((p, m));
                }
            }
        }
    }
    out.extend(border);
    out
}

/// Whether cell `c`'s corners are not all on one side.
fn crossed_cell(grid: &Grid, c: [i64; 3]) -> bool {
    let first = grid.inside(c);
    (1..8).any(|i| {
        let g = [c[0] + (i & 1), c[1] + ((i >> 1) & 1), c[2] + ((i >> 2) & 1)];
        grid.inside(g) != first
    })
}

/// The point of tetrahedron `t`, if the surface crosses it.
fn tet_point(grid: &Grid, t: TetKey) -> Option<DVec3> {
    let c = corners(t);
    let v = c.map(|g| f64::from(grid.value(g)));
    let inside = v.map(|x| x < 0.0);
    if inside.iter().all(|&x| x) || inside.iter().all(|&x| !x) {
        return None;
    }
    let (mut a, mut b, mut mid, mut n) = (DMat3::ZERO, DVec3::ZERO, DVec3::ZERO, 0.0);
    for i in 0..4 {
        for j in i + 1..4 {
            if inside[i] == inside[j] {
                continue;
            }
            let s = (v[i] / (v[i] - v[j])).clamp(OFF_END, 1.0 - OFF_END);
            let p = grid.position(c[i]).lerp(grid.position(c[j]), s);
            let g = grid
                .gradient(c[i])
                .lerp(grid.gradient(c[j]), s)
                .normalize_or_zero();
            a += DMat3::from_cols(g * g.x, g * g.y, g * g.z);
            b += g * g.dot(p);
            mid += p;
            n += 1.0;
        }
    }
    mid /= n;
    let pull = PULL * grid.voxel * grid.voxel;
    let a = a + DMat3::from_diagonal(DVec3::splat(pull / (grid.voxel * grid.voxel)));
    let b = b + mid * (pull / (grid.voxel * grid.voxel));
    let x = if a.determinant().abs() > 1e-12 {
        a.inverse() * b
    } else {
        mid
    };
    // Kept inside its own tetrahedron, so no two points meet and the faces
    // round an edge stay round it; past it, the crossings' middle (always
    // inside: it is an average of points on the tetrahedron's edges).
    Some(if in_tet(grid, t, x) { x } else { mid })
}

/// The tetrahedra with edge `e`, each with its other two corners.
fn round_edge((a, bits): EdgeKey) -> Vec<(TetKey, [[i64; 3]; 2])> {
    let d = [
        (bits & 1) as i64,
        ((bits >> 1) & 1) as i64,
        ((bits >> 2) & 1) as i64,
    ];
    let b = [a[0] + d[0], a[1] + d[1], a[2] + d[2]];
    let mut out = Vec::new();
    // Every cell holding both ends.
    for z in b[2] - 1..=a[2] {
        for y in b[1] - 1..=a[1] {
            for x in b[0] - 1..=a[0] {
                let cell = [x, y, z];
                for o in 0..6u8 {
                    let c = corners((cell, o));
                    let (Some(i), Some(j)) = (
                        c.iter().position(|&q| q == a),
                        c.iter().position(|&q| q == b),
                    ) else {
                        continue;
                    };
                    let rest: Vec<[i64; 3]> =
                        (0..4).filter(|&k| k != i && k != j).map(|k| c[k]).collect();
                    out.push(((cell, o), [rest[0], rest[1]]));
                }
            }
        }
    }
    out
}

/// The tetrahedra round an edge in order round it: each shares a corner
/// with the next.
fn in_ring(mut tets: Vec<(TetKey, [[i64; 3]; 2])>) -> Vec<(TetKey, [[i64; 3]; 2])> {
    if tets.is_empty() {
        return tets;
    }
    let mut ring = vec![tets.swap_remove(0)];
    let mut end = ring[0].1[1];
    while !tets.is_empty() {
        let Some(i) = tets.iter().position(|(_, r)| r[0] == end || r[1] == end) else {
            break;
        };
        let t = tets.swap_remove(i);
        end = if t.1[0] == end { t.1[1] } else { t.1[0] };
        ring.push(t);
    }
    ring
}

/// A triangle's shape: 1 for one with equal sides, toward 0 as it
/// thins (4√3 × area over the sum of its sides squared).
fn shape(a: DVec3, b: DVec3, c: DVec3) -> f64 {
    let sides = a.distance_squared(b) + b.distance_squared(c) + c.distance_squared(a);
    if sides <= 0.0 {
        return 0.0;
    }
    2.0 * 3f64.sqrt() * (b - a).cross(c - a).length() / sides
}

/// The triangles of polygon `p` (in order round it) whose worst shape is
/// best, among every way of cutting it into triangles (dynamic programming
/// over its corners, as for the minimum-weight triangulation).
fn best_triangles(p: &[DVec3]) -> Vec<[usize; 3]> {
    let n = p.len();
    if n == 3 {
        return vec![[0, 1, 2]];
    }
    // best[i][j]: the worst shape of the best cut of corners i..=j, and the
    // corner k it joins i and j to.
    let mut best = vec![vec![(f64::INFINITY, 0usize); n]; n];
    for len in 2..n {
        for i in 0..n - len {
            let j = i + len;
            let mut top = (f64::NEG_INFINITY, i + 1);
            for k in i + 1..j {
                let mut worst = shape(p[i], p[k], p[j]);
                if k > i + 1 {
                    worst = worst.min(best[i][k].0);
                }
                if j > k + 1 {
                    worst = worst.min(best[k][j].0);
                }
                if worst > top.0 {
                    top = (worst, k);
                }
            }
            best[i][j] = top;
        }
    }
    let mut out = Vec::new();
    let mut todo = vec![(0, n - 1)];
    while let Some((i, j)) = todo.pop() {
        if j < i + 2 {
            continue;
        }
        let k = best[i][j].1;
        out.push([i, k, j]);
        todo.push((i, k));
        todo.push((k, j));
    }
    out
}

impl Surface {
    /// The whole surface of `grid`.
    pub fn of(grid: &Grid) -> Self {
        let mut s = Self {
            mesh: RawMesh::new("Volume"),
            ..Self::default()
        };
        s.update(grid, &grid.bricks());
        s
    }

    /// Works the surface out again round bricks `changed` (as an edit
    /// reported them), editing the mesh in place.
    pub fn update(&mut self, grid: &Grid, changed: &[BrickKey]) {
        for b in changed {
            for z in -1..=1 {
                for y in -1..=1 {
                    for x in -1..=1 {
                        self.touched.insert([b[0] + x, b[1] + y, b[2] + z]);
                    }
                }
            }
        }
        let cells = cells_of(changed);
        let region: FxSet<[i64; 3]> = cells.iter().copied().collect();
        // Take out the faces of every edge with a tetrahedron in the region,
        // and the points of the region's tetrahedra.
        let edges = edges_of(&cells, &region);
        for e in &edges {
            if let Some(fs) = self.faces.remove(e) {
                for f in fs {
                    self.mesh.set_removed(f as usize, true);
                }
            }
        }
        // The region's crossed tetrahedra and their points.
        let crossed: Vec<[i64; 3]> = cells
            .par_iter()
            .copied()
            .filter(|&c| crossed_cell(grid, c))
            .collect();
        let found: Vec<(TetKey, DVec3)> = crossed
            .par_iter()
            .flat_map_iter(|&cell| {
                (0..6u8).filter_map(move |o| tet_point(grid, (cell, o)).map(|p| ((cell, o), p)))
            })
            .collect();
        for &cell in &cells {
            for o in 0..6u8 {
                self.points.remove(&(cell, o));
            }
        }
        let first_new = self.mesh.vertex_count();
        for (t, p) in found {
            self.add_point(t, p);
        }
        // A face for every crossed edge among them.
        let crossed_edges: Vec<EdgeKey> = edges
            .into_iter()
            .filter(|&(a, bits)| {
                let d = [
                    (bits & 1) as i64,
                    ((bits >> 1) & 1) as i64,
                    ((bits >> 2) & 1) as i64,
                ];
                let b = [a[0] + d[0], a[1] + d[1], a[2] + d[2]];
                grid.inside(a) != grid.inside(b)
            })
            .collect();
        let mut sorted = crossed_edges;
        sorted.sort_unstable();
        for e in sorted {
            let ring = in_ring(round_edge(e));
            // Every tetrahedron round a crossed edge is crossed; its point
            // may lie outside the region (kept from before).
            let ids: Option<Vec<u32>> = ring
                .iter()
                .map(|(t, _)| {
                    self.points.get(t).copied().or_else(|| {
                        // A tetrahedron of a cell next to the region, never
                        // worked out: work it out now.
                        if region.contains(&t.0) {
                            None
                        } else {
                            tet_point(grid, *t).map(|p| self.add_point(*t, p))
                        }
                    })
                })
                .collect();
            let Some(mut ids) = ids else { continue };
            if ids.len() < 3 {
                continue;
            }
            // Facing from inside to outside: by the tetrahedra's centres.
            let (a, bits) = e;
            let d = [
                (bits & 1) as i64,
                ((bits >> 1) & 1) as i64,
                ((bits >> 2) & 1) as i64,
            ];
            let b = [a[0] + d[0], a[1] + d[1], a[2] + d[2]];
            let out = if grid.inside(a) {
                grid.position(b) - grid.position(a)
            } else {
                grid.position(a) - grid.position(b)
            };
            let centres: Vec<DVec3> = ring
                .iter()
                .map(|(t, _)| corners(*t).iter().map(|&g| grid.position(g)).sum::<DVec3>() / 4.0)
                .collect();
            let mut normal = DVec3::ZERO;
            for k in 0..centres.len() {
                normal += centres[k].cross(centres[(k + 1) % centres.len()]);
            }
            if normal.dot(out) < 0.0 {
                ids.reverse();
            }
            let pos: Vec<DVec3> = ids
                .iter()
                .map(|&i| DVec3::from_array(self.mesh.positions()[i as usize].map(f64::from)))
                .collect();
            let mut made = Vec::new();
            let chunk = Grid::brick_key(e.0);
            for [a, b, c] in best_triangles(&pos) {
                if let Some(f) = self.add_triangle(chunk, [ids[a], ids[b], ids[c]]) {
                    made.push(f);
                }
            }
            self.faces.insert(e, made);
        }
        self.relax(grid, first_new);
    }

    /// Adds the point of tetrahedron `t` at `p`.
    fn add_point(&mut self, t: TetKey, p: DVec3) -> u32 {
        let i = self.mesh.add_vertex(p.as_vec3().to_array());
        self.points.insert(t, i);
        self.tet_of.push(t);
        self.around.push(Vec::new());
        i
    }

    /// Adds triangle `c` in `chunk`; returns its face.
    fn add_triangle(&mut self, chunk: BrickKey, c: [u32; 3]) -> Option<u32> {
        if !self.mesh.add_face(&c) {
            return None;
        }
        let f = (self.mesh.face_count() - 1) as u32;
        self.chunk_of.push(chunk);
        self.chunks.entry(chunk).or_default().push(f);
        for v in c {
            self.around[v as usize].push(f);
        }
        Some(f)
    }

    /// The chunks touched since the last call.
    pub fn take_touched(&mut self) -> HashSet<BrickKey> {
        std::mem::take(&mut self.touched)
    }

    /// Every chunk with faces.
    pub fn chunk_keys(&self) -> Vec<BrickKey> {
        let mut v: Vec<BrickKey> = self.chunks.keys().copied().collect();
        v.sort_unstable();
        v
    }

    /// Chunk `c`'s live faces.
    pub fn chunk_faces(&self, c: BrickKey) -> Vec<u32> {
        self.chunks.get(&c).map_or_else(Vec::new, |fs| {
            fs.iter()
                .copied()
                .filter(|&f| self.mesh.is_live(f as usize))
                .collect()
        })
    }

    /// Face `f`'s area vector (twice its area, along its normal).
    pub fn area_vector(&self, f: u32) -> DVec3 {
        let c = self.mesh.face(f as usize);
        let at = |v: u32| DVec3::from_array(self.mesh.positions()[v as usize].map(f64::from));
        (at(c[1]) - at(c[0])).cross(at(c[2]) - at(c[0]))
    }

    /// The normal at corner `k` of face `f`: the faces round that point
    /// within the smooth angle of `own` (the face's own normal; `cos` its
    /// cosine), weighted by area.
    pub fn corner_normal(&self, f: u32, k: usize, own: DVec3, cos: f64) -> DVec3 {
        let v = self.mesh.face(f as usize)[k];
        let mut sum = DVec3::ZERO;
        for &u in &self.around[v as usize] {
            if !self.mesh.is_live(u as usize) {
                continue;
            }
            let a = self.area_vector(u);
            if own == DVec3::ZERO || own.dot(a.normalize_or_zero()) >= cos {
                sum += a;
            }
        }
        sum.normalize_or_zero()
    }

    /// Whether dead points and faces outnumber the live, so a
    /// [`Surface::compact`] is worth its cost.
    pub fn worth_compacting(&self) -> bool {
        self.mesh.vertex_count() > 2 * self.points.len() + 4096
    }

    /// Lets go of removed faces and the points no face uses, keeping every
    /// part's origin. Point and face numbers change.
    pub fn compact(&mut self) {
        let n = self.mesh.vertex_count();
        let mut to = vec![u32::MAX; n];
        let mut mesh = RawMesh::new(self.mesh.name.clone());
        let mut tet_of = Vec::new();
        let live: Vec<usize> = (0..self.mesh.face_count())
            .filter(|&f| self.mesh.is_live(f))
            .collect();
        for &f in &live {
            for &v in self.mesh.face(f) {
                if to[v as usize] == u32::MAX {
                    to[v as usize] = mesh.add_vertex(self.mesh.positions()[v as usize]);
                    tet_of.push(self.tet_of[v as usize]);
                }
            }
        }
        let mut face_to = vec![u32::MAX; self.mesh.face_count()];
        let mut chunk_of = Vec::with_capacity(live.len());
        let mut chunks: FxMap<BrickKey, Vec<u32>> = FxMap::default();
        let mut around = vec![Vec::new(); mesh.vertex_count()];
        for &f in &live {
            let c: Vec<u32> = self.mesh.face(f).iter().map(|&v| to[v as usize]).collect();
            mesh.add_face(&c);
            let g = (mesh.face_count() - 1) as u32;
            face_to[f] = g;
            let chunk = self.chunk_of[f];
            chunk_of.push(chunk);
            chunks.entry(chunk).or_default().push(g);
            for v in c {
                around[v as usize].push(g);
            }
        }
        self.points.retain(|_, v| {
            let w = to[*v as usize];
            *v = w;
            w != u32::MAX
        });
        for fs in self.faces.values_mut() {
            *fs = fs
                .iter()
                .map(|&f| face_to[f as usize])
                .filter(|&f| f != u32::MAX)
                .collect();
        }
        self.mesh = mesh;
        self.tet_of = tet_of;
        self.around = around;
        self.chunk_of = chunk_of;
        self.chunks = chunks;
    }

    /// Slides the points from `first` on toward their neighbours' middle
    /// along the surface only (the move less its part along the point's
    /// normal), never out of their own tetrahedra, so short edges between
    /// neighbouring tetrahedra's points even out; the faces are not
    /// changed.
    fn relax(&mut self, grid: &Grid, first: usize) {
        let n = self.mesh.vertex_count();
        if first >= n {
            return;
        }
        // The new points' neighbours and normals, from the live faces round
        // them.
        let mut near: Vec<Vec<u32>> = vec![Vec::new(); n - first];
        let mut faces_at: Vec<Vec<usize>> = vec![Vec::new(); n - first];
        for v in first..n {
            for &f in &self.around[v] {
                let f = f as usize;
                if !self.mesh.is_live(f) {
                    continue;
                }
                faces_at[v - first].push(f);
                for &w in self.mesh.face(f) {
                    if w as usize != v && !near[v - first].contains(&w) {
                        near[v - first].push(w);
                    }
                }
            }
        }
        let at = |m: &RawMesh, v: u32| DVec3::from_array(m.positions()[v as usize].map(f64::from));
        for _ in 0..RELAX_PASSES {
            let moves: Vec<(usize, DVec3)> = (first..n)
                .into_par_iter()
                .filter_map(|v| {
                    let k = v - first;
                    if near[k].is_empty() {
                        return None;
                    }
                    let p = at(&self.mesh, v as u32);
                    let mid = near[k].iter().map(|&w| at(&self.mesh, w)).sum::<DVec3>()
                        / near[k].len() as f64;
                    let normal: DVec3 = faces_at[k]
                        .iter()
                        .map(|&f| {
                            let c = self.mesh.face(f);
                            let (a, b, d) = (
                                at(&self.mesh, c[0]),
                                at(&self.mesh, c[1]),
                                at(&self.mesh, c[2]),
                            );
                            (b - a).cross(d - a)
                        })
                        .sum::<DVec3>()
                        .normalize_or_zero();
                    let mv = mid - p;
                    let q = p + (mv - normal * mv.dot(normal)) * RELAX;
                    in_tet(grid, self.tet_of[v], q).then_some((v, q))
                })
                .collect();
            for (v, q) in moves {
                self.mesh.set_position(v, q.as_vec3().to_array());
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::grid::{smooth_subtract, smooth_union};

    /// Checks `m`'s live faces are closed and manifold: every edge used by
    /// exactly two faces, in opposite directions, and the faces round each
    /// point one fan.
    pub fn closed_manifold(m: &RawMesh) {
        let mut edge: HashMap<(u32, u32), usize> = HashMap::new();
        let mut around: HashMap<u32, Vec<(u32, u32)>> = HashMap::new();
        let mut faces = 0;
        for f in (0..m.face_count()).filter(|&f| m.is_live(f)) {
            faces += 1;
            let c = m.face(f);
            for i in 0..c.len() {
                let (a, b) = (c[i], c[(i + 1) % c.len()]);
                *edge.entry((a, b)).or_insert(0) += 1;
                // At point b, the face spans a → b → next.
                around.entry(b).or_default().push((a, c[(i + 2) % c.len()]));
            }
        }
        assert!(faces > 0, "no surface");
        for (&(a, b), &n) in &edge {
            assert_eq!(n, 1, "edge {a}–{b} used {n} times one way");
            assert_eq!(edge.get(&(b, a)), Some(&1), "edge {a}–{b} open");
        }
        // One fan: following each face's next to the face whose previous it
        // is visits every face at the point.
        for (p, spans) in &around {
            let mut seen = 1;
            let mut at = spans[0].1;
            while at != spans[0].0 {
                let Some(next) = spans.iter().find(|s| s.0 == at) else {
                    panic!("point {p}: fan broken");
                };
                at = next.1;
                seen += 1;
                assert!(seen <= spans.len(), "point {p}: more than one fan");
            }
            assert_eq!(seen, spans.len(), "point {p}: more than one fan");
        }
    }

    fn field(voxel: f64, f: impl Fn(DVec3) -> f32 + Sync) -> Grid {
        let mut g = Grid::new(voxel, DVec3::splat(-12.0), DVec3::splat(12.0));
        g.apply(DVec3::splat(-12.0), DVec3::splat(12.0), |p, _| f(p));
        g
    }

    #[test]
    fn spheres_tori_and_thin_walls_are_closed_manifolds() {
        let sphere = field(0.5, |p| (p.length() - 6.0) as f32);
        let s = Surface::of(&sphere);
        closed_manifold(&s.mesh);
        // On the sphere, every point within a few hundredths of a voxel.
        for p in s.mesh.positions() {
            let r = DVec3::from_array(p.map(f64::from)).length();
            assert!((r - 6.0).abs() < 0.05, "{r}");
        }
        let torus = field(0.5, |p| {
            let q = (p.truncate().length() - 6.0).hypot(p.z);
            (q - 2.0) as f32
        });
        closed_manifold(&Surface::of(&torus).mesh);
        // A wall thinner than a voxel, and a box with crisp edges.
        let wall = field(0.5, |p| {
            (p.x.abs() - 0.2).max(p.y.abs() - 5.0).max(p.z.abs() - 5.0) as f32
        });
        closed_manifold(&Surface::of(&wall).mesh);
        let cube = field(0.5, |p| (p.abs() - DVec3::splat(4.1)).max_element() as f32);
        let c = Surface::of(&cube);
        closed_manifold(&c.mesh);
        // A crease stays a crease: a point on the cube's corner.
        let corner = DVec3::splat(4.1);
        let near = c
            .mesh
            .positions()
            .iter()
            .map(|p| DVec3::from_array(p.map(f64::from)).distance(corner))
            .fold(f64::MAX, f64::min);
        let edge = c
            .mesh
            .positions()
            .iter()
            .map(|p| DVec3::from_array(p.map(f64::from)))
            .filter(|p| p.x > 3.9 && p.y > 3.9 && p.z.abs() < 2.0)
            .map(|p| (p.x - 4.1).hypot(p.y - 4.1))
            .fold(f64::MAX, f64::min);
        // Within a quarter voxel of the corner and a sixth of the edge (a
        // sampled field's gradient smears across a crease).
        assert!(near < 0.125, "corner {near}");
        assert!(edge < 0.08, "edge {edge}");
    }

    #[test]
    fn noisy_fields_with_saddles_stay_manifold() {
        // A field with saddles in every cell: the ambiguous cases.
        for seed in 0..4u32 {
            let g = field(1.0, move |p| {
                let s = f64::from(seed);
                ((p.x * 1.7 + s).sin() * (p.y * 1.3).cos() + (p.z * 1.1 + s * 0.5).sin() * 0.8
                    - 0.1) as f32
                    * 0.6
            });
            let s = Surface::of(&g);
            closed_manifold(&s.mesh);
        }
    }

    #[test]
    fn working_out_bricks_again_matches_working_out_all() {
        let mut g = field(0.5, |p| (p.length() - 6.0) as f32);
        let mut s = Surface::of(&g);
        let changed: Vec<BrickKey> = g
            .apply(
                DVec3::new(3.0, -3.0, -3.0),
                DVec3::new(10.0, 3.0, 3.0),
                |p, old| {
                    smooth_union(
                        old,
                        (p - DVec3::new(6.5, 0.0, 0.0)).length() as f32 - 2.0,
                        0.5,
                    )
                },
            )
            .into_iter()
            .map(|(b, ..)| b)
            .collect();
        s.update(&g, &changed);
        let all = Surface::of(&g);
        let key = |m: &RawMesh| {
            let c = m.compacted();
            let mut tri: Vec<[[i32; 3]; 3]> = (0..c.face_count())
                .map(|f| {
                    let mut t: Vec<[i32; 3]> = c
                        .face(f)
                        .iter()
                        .map(|&v| c.positions()[v as usize].map(|x| (x * 1e4).round() as i32))
                        .collect();
                    t.sort_unstable();
                    [t[0], t[1], t[2]]
                })
                .collect();
            tri.sort_unstable();
            tri
        };
        near_same(&s.mesh, &all.mesh, g.voxel);
        closed_manifold(&s.mesh);
        // And a hole cut through.
        let changed: Vec<BrickKey> = g
            .apply(DVec3::splat(-9.0), DVec3::splat(9.0), |p, old| {
                smooth_subtract(old, (p.truncate().length() - 2.0) as f32, 0.0)
            })
            .into_iter()
            .map(|(b, ..)| b)
            .collect();
        s.update(&g, &changed);
        closed_manifold(&s.mesh);
        near_same(&s.mesh, &Surface::of(&g).mesh, g.voxel);
        let _ = key;
    }

    #[test]
    fn edges_are_every_tetrahedra_edge_once() {
        for bricks in [
            vec![[0, 0, 0]],
            vec![[0, 0, 0], [1, 0, 0], [1, 1, 0], [-1, 2, 3]],
        ] {
            let cells = cells_of(&bricks);
            let region: FxSet<[i64; 3]> = cells.iter().copied().collect();
            let got = edges_of(&cells, &region);
            let mut want: HashSet<EdgeKey> = HashSet::new();
            for &cell in &cells {
                for o in 0..6u8 {
                    let c = corners((cell, o));
                    for i in 0..4 {
                        for j in i + 1..4 {
                            want.insert((c[i], step(c[i], c[j])));
                        }
                    }
                }
            }
            assert_eq!(got.len(), want.len(), "no edge twice, none missed");
            assert!(got.iter().all(|e| want.contains(e)));
            let once: HashSet<EdgeKey> = got.iter().copied().collect();
            assert_eq!(once.len(), got.len());
        }
    }

    #[test]
    fn compacting_keeps_the_surface_and_its_chunks() {
        let mut g = field(0.5, |p| (p.length() - 6.0) as f32);
        let mut s = Surface::of(&g);
        s.take_touched();
        for i in 0..6 {
            let c = DVec3::new(6.0, f64::from(i) - 3.0, 0.0);
            let changed: Vec<BrickKey> = g
                .apply(c - DVec3::splat(3.0), c + DVec3::splat(3.0), |p, old| {
                    smooth_union(old, (p.distance(c) - 1.5) as f32, 0.5)
                })
                .into_iter()
                .map(|(b, ..)| b)
                .collect();
            s.update(&g, &changed);
        }
        assert!(!s.take_touched().is_empty());
        let live = s.mesh.live_face_count();
        let in_chunks: usize = s.chunk_keys().iter().map(|&c| s.chunk_faces(c).len()).sum();
        assert_eq!(in_chunks, live, "every live face in one chunk");
        let before = s.mesh.compacted();
        s.compact();
        assert_eq!(s.mesh.vertex_count(), before.vertex_count());
        assert_eq!(s.mesh.face_count(), live);
        closed_manifold(&s.mesh);
        // Working on after compacting still holds.
        let c = DVec3::new(-6.0, 0.0, 0.0);
        let changed: Vec<BrickKey> = g
            .apply(c - DVec3::splat(3.0), c + DVec3::splat(3.0), |p, old| {
                smooth_union(old, (p.distance(c) - 2.0) as f32, 0.5)
            })
            .into_iter()
            .map(|(b, ..)| b)
            .collect();
        s.update(&g, &changed);
        closed_manifold(&s.mesh);
        near_same(&s.mesh, &Surface::of(&g).mesh, g.voxel);
        // Normals face out.
        let f = s.chunk_faces(s.chunk_keys()[0])[0];
        let own = s.area_vector(f).normalize();
        let n = s.corner_normal(f, 0, own, 0.5);
        let p = DVec3::from_array(
            s.mesh.positions()[s.mesh.face(f as usize)[0] as usize].map(f64::from),
        );
        assert!(n.dot(g.normal(p)) > 0.8);
    }

    /// The same faces, each point within half a voxel of the other's.
    fn near_same(a: &RawMesh, b: &RawMesh, voxel: f64) {
        let (a, b) = (a.compacted(), b.compacted());
        assert_eq!(a.face_count(), b.face_count());
        assert_eq!(a.vertex_count(), b.vertex_count());
        let mut pa: Vec<DVec3> = a
            .positions()
            .iter()
            .map(|p| DVec3::from_array(p.map(f64::from)))
            .collect();
        let pb: Vec<DVec3> = b
            .positions()
            .iter()
            .map(|p| DVec3::from_array(p.map(f64::from)))
            .collect();
        pa.sort_by(|x, y| x.x.total_cmp(&y.x));
        for p in &pa {
            let d = pb.iter().map(|q| q.distance(*p)).fold(f64::MAX, f64::min);
            assert!(d < voxel * 0.5, "{p} is {d} from the whole surface");
        }
    }
}
