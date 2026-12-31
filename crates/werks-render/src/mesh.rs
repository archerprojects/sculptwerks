//! SculptWerks — meshes on the GPU | v0.0.43 | Monday 7 December 2026
//!
//! A mesh resident on the GPU: its points and display triangles are
//! uploaded once and drawn every frame without being rebuilt. Points are made relative to the render origin in `f64`
//! before they become `f32`, as the axes are.
//!
//! For the shader-drawn display (edges, smooth shading, X-Ray, selection,
//! groups) four more arrays go up with it, read by the vertex shader from
//! storage buffers:
//!
//! * **Smooth normals**, one per display-triangle corner ([`corner_normals`]):
//!   at each corner, the area-weighted sum, in `f64`, of the faces around
//!   its point whose normals lie within the **smooth angle** of the corner's
//!   own face, so an edge sharper than it shades sharp and a curved surface
//!   shades smooth (production notes §4.8; Blender's default, 30°). Points
//!   at exactly the same place count as one ([`RawMesh::coincident_groups`]).
//!   Each is packed into one `u32`, two signed 16-bit numbers on an
//!   octahedron. Display only: the mesh is not changed.
//! * **Real edges**, three bits per display triangle: which of its edges
//!   are edges of the face it came from, so the diagonals that fan a quad or
//!   n-gon into triangles are never drawn. Ten triangles per `u32`.
//! * **Selection**, one bit per display triangle
//!   (`werks_mesh::selection::triangle_bits`), and **weights**, one per
//!   point, of the vertex group shown (−1 where a point is not in it),
//!   written again whenever either changes ([`GpuMesh::write_marks`])
//!   without uploading the rest. With the selection go the selected points,
//!   one bit per point, and the selected edges, three bits per display
//!   triangle as the real edges are (`werks_mesh::selection`).
//!
//! **While sculpting** ([`GpuMesh::writable`], production notes §4.1) the
//! mesh goes up with room to grow and is written again only in parts: the
//! points a stroke moved ([`GpuMesh::write_points`]) and, node by node, the
//! triangles whose shading or corners changed
//! ([`GpuMesh::write_triangles`]). The canvas lays the triangles out in
//! slots, one run per spatial node with room to spare, each starting at a
//! multiple of [`EDGE_BITS_PER_WORD`] so a node's edge bits fill whole
//! words; an empty place in a slot is a triangle with no area, which draws
//! nothing. Selection shows nothing while sculpting; the weights buffer
//! holds the sculpt mask ([`GpuMesh::write_mask`]).

use werks_geom::DVec3;
use werks_mesh::raw::RawMesh;
use werks_mesh::selection::{triangle_bits, triangle_edge_bits};
use wgpu::util::DeviceExt;

/// Display triangles whose edge bits share one `u32`.
pub const EDGE_BITS_PER_WORD: usize = 10;

/// A mesh uploaded for drawing.
pub struct GpuMesh {
    /// Points, three `f32` each, relative to the render origin; a vertex and
    /// a storage buffer.
    pub(crate) vertices: wgpu::Buffer,
    /// Display triangles, three `u32` indices each; an index and a storage
    /// buffer.
    pub(crate) indices: wgpu::Buffer,
    /// Number of indices.
    pub(crate) index_count: u32,
    /// The shader-drawn display's extra arrays, when uploaded.
    pub(crate) full: Option<FullDisplay>,
    /// Each uploaded point's index in the mesh it came from, when the mesh
    /// was packed before uploading (`RawMesh::packed_points`).
    pub(crate) from: Option<Vec<u32>>,
    /// The other way: each mesh point's uploaded index, `u32::MAX` for a
    /// point not uploaded; when packed.
    pub(crate) to: Option<Vec<u32>>,
}

/// The arrays only the shader-drawn display reads.
pub(crate) struct FullDisplay {
    /// Smooth normals, one packed `u32` per display-triangle corner.
    pub(crate) normals: wgpu::Buffer,
    /// Real-edge bits per display triangle.
    pub(crate) edges: wgpu::Buffer,
    /// Selection bits per display triangle.
    pub(crate) select: wgpu::Buffer,
    /// The shown vertex group's weight per point, −1 for none.
    pub(crate) weights: wgpu::Buffer,
    /// Selected points, one bit per point.
    pub(crate) points: wgpu::Buffer,
    /// Selected edges, three bits per display triangle.
    pub(crate) edge_select: wgpu::Buffer,
}

impl GpuMesh {
    /// Uploads `mesh`, its points relative to `origin`. With `full`, the
    /// smooth normals (by `smooth_angle`, degrees) and edge bits go up too,
    /// unless a buffer would pass `max_binding` bytes. Returns `None` for a
    /// mesh with nothing to draw.
    pub fn upload(
        device: &wgpu::Device,
        mesh: &RawMesh,
        origin: DVec3,
        full: bool,
        max_binding: u64,
        smooth_angle: f32,
    ) -> Option<Self> {
        let triangles = mesh.triangles();
        if triangles.is_empty() {
            return None;
        }
        let points: Vec<[f32; 3]> = mesh
            .positions()
            .iter()
            .map(|p| {
                let p = DVec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]));
                (p - origin).as_vec3().to_array()
            })
            .collect();
        let fits = |bytes: usize| bytes as u64 <= max_binding;
        let full = full && fits(points.len() * 12) && fits(triangles.len() * 4);
        let storage = if full {
            wgpu::BufferUsages::STORAGE
        } else {
            wgpu::BufferUsages::empty()
        };
        let vertices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("mesh points"),
            contents: bytemuck::cast_slice(&points),
            usage: wgpu::BufferUsages::VERTEX | storage,
        });
        let indices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("mesh triangles"),
            contents: bytemuck::cast_slice(&triangles),
            usage: wgpu::BufferUsages::INDEX | storage,
        });
        let full = full.then(|| {
            let make = |label, words: &[u32]| {
                device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some(label),
                    contents: bytemuck::cast_slice(words),
                    usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                })
            };
            let normals = corner_normals(mesh, smooth_angle);
            FullDisplay {
                normals: make("mesh normals", &normals),
                edges: make("mesh edges", &edge_bits(mesh)),
                select: make("mesh selection", &triangle_bits(mesh)),
                weights: make(
                    "mesh weights",
                    &vec![(-1.0f32).to_bits(); mesh.vertex_count()],
                ),
                points: make("mesh point selection", &point_bits(mesh, None)),
                edge_select: make("mesh edge selection", &triangle_edge_bits(mesh)),
            }
        });
        Some(Self {
            vertices,
            indices,
            index_count: triangles.len() as u32,
            full,
            from: None,
            to: None,
        })
    }

    /// Writes `mesh`'s selection, and the weights of its vertex group
    /// `group` (none with `None`), over the uploaded ones. `mesh` must have
    /// the same live faces and points as the mesh uploaded came from; does
    /// nothing for the plain display, which shows neither.
    pub fn write_marks(
        &self,
        queue: &wgpu::Queue,
        mesh: &RawMesh,
        group: Option<usize>,
        zero: ZeroWeights,
    ) {
        let Some(f) = &self.full else { return };
        queue.write_buffer(&f.select, 0, bytemuck::cast_slice(&triangle_bits(mesh)));
        let g = group.and_then(|g| mesh.vertex_groups().get(g));
        // A point with no weight: −1 is drawn black (Blender's Zero
        // Weights), 0 blue.
        let weight = |p: u32| match g.and_then(|g| g.weight(p as usize)) {
            Some(w) => w,
            None => match zero {
                ZeroWeights::None => 0.0,
                ZeroWeights::Active => -1.0,
                ZeroWeights::All => {
                    if mesh
                        .vertex_groups()
                        .iter()
                        .any(|o| o.weight(p as usize).is_some())
                    {
                        0.0
                    } else {
                        -1.0
                    }
                }
            },
        };
        let weights: Vec<f32> = match &self.from {
            Some(from) => from.iter().map(|&p| weight(p)).collect(),
            None => (0..mesh.vertex_count() as u32).map(weight).collect(),
        };
        queue.write_buffer(&f.weights, 0, bytemuck::cast_slice(&weights));
        let points = point_bits(mesh, self.from.as_deref());
        queue.write_buffer(&f.points, 0, bytemuck::cast_slice(&points));
        let edges = triangle_edge_bits(mesh);
        queue.write_buffer(&f.edge_select, 0, bytemuck::cast_slice(&edges));
    }

    /// Mesh point `p`'s uploaded index, if it was uploaded.
    pub(crate) fn uploaded(&self, p: u32) -> Option<u32> {
        match &self.to {
            Some(to) => to.get(p as usize).copied().filter(|&i| i != u32::MAX),
            None => Some(p),
        }
    }
}

/// A mesh's arrays as the canvas uploads them while sculpting.
pub struct SculptArrays<'a> {
    /// Points, mm.
    pub points: &'a [[f32; 3]],
    /// Room for this many points.
    pub point_room: usize,
    /// Triangle slots, three corners each; a multiple of
    /// [`EDGE_BITS_PER_WORD`] slots.
    pub triangles: &'a [u32],
    /// Smooth normals, one packed per corner of every slot.
    pub normals: &'a [u32],
    /// Real-edge bits per slot ([`edge_bits`]'s layout).
    pub edges: &'a [u32],
    /// The sculpt mask, one per point.
    pub mask: &'a [f32],
}

impl GpuMesh {
    /// Uploads a mesh for sculpting, every buffer writable in parts. With
    /// `full` and every buffer within `max_binding` bytes, the shader-drawn
    /// display's arrays go up too. Returns `None` for a mesh with no
    /// slots.
    pub fn writable(
        device: &wgpu::Device,
        a: &SculptArrays,
        origin: DVec3,
        full: bool,
        max_binding: u64,
    ) -> Option<Self> {
        if a.triangles.is_empty() {
            return None;
        }
        let room = a.point_room.max(a.points.len()).max(1);
        let mut points: Vec<[f32; 3]> = relative(a.points, origin);
        points.resize(room, [0.0; 3]);
        let fits = |bytes: usize| bytes as u64 <= max_binding;
        let full = full && fits(room * 12) && fits(a.triangles.len() * 4);
        let storage = if full {
            wgpu::BufferUsages::STORAGE
        } else {
            wgpu::BufferUsages::empty()
        };
        let write = wgpu::BufferUsages::COPY_DST;
        let vertices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("sculpt points"),
            contents: bytemuck::cast_slice(&points),
            usage: wgpu::BufferUsages::VERTEX | storage | write,
        });
        let indices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("sculpt triangles"),
            contents: bytemuck::cast_slice(a.triangles),
            usage: wgpu::BufferUsages::INDEX | storage | write,
        });
        let slots = a.triangles.len() / 3;
        let full = full.then(|| {
            let make = |label, words: &[u32]| {
                device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some(label),
                    contents: bytemuck::cast_slice(words),
                    usage: wgpu::BufferUsages::STORAGE | write,
                })
            };
            FullDisplay {
                normals: make("sculpt normals", a.normals),
                edges: make("sculpt edges", a.edges),
                select: make("sculpt selection", &vec![0; slots.div_ceil(32).max(1)]),
                weights: make("sculpt mask", &{
                    let mut w: Vec<u32> = a.mask.iter().map(|m| m.to_bits()).collect();
                    w.resize(room, 0f32.to_bits());
                    w
                }),
                points: make("sculpt point selection", &vec![0; room.div_ceil(32).max(1)]),
                edge_select: make(
                    "sculpt edge selection",
                    &vec![0; slots.div_ceil(EDGE_BITS_PER_WORD).max(1)],
                ),
            }
        });
        Some(Self {
            vertices,
            indices,
            index_count: a.triangles.len() as u32,
            full,
            from: None,
            to: None,
        })
    }

    /// Writes `points` (mm) over the uploaded points from `first` on.
    pub fn write_points(
        &self,
        queue: &wgpu::Queue,
        first: usize,
        points: &[[f32; 3]],
        origin: DVec3,
    ) {
        let rel = relative(points, origin);
        queue.write_buffer(
            &self.vertices,
            (first * 12) as u64,
            bytemuck::cast_slice(&rel),
        );
    }

    /// Writes mask values over the weights from point `first` on.
    pub fn write_mask(&self, queue: &wgpu::Queue, first: usize, mask: &[f32]) {
        if let Some(f) = &self.full {
            queue.write_buffer(&f.weights, (first * 4) as u64, bytemuck::cast_slice(mask));
        }
    }

    /// Writes slots from `first` (a multiple of [`EDGE_BITS_PER_WORD`]) on:
    /// their corners and edge bits when given, and their normals.
    pub fn write_triangles(
        &self,
        queue: &wgpu::Queue,
        first: usize,
        corners: Option<(&[u32], &[u32])>,
        normals: &[u32],
    ) {
        if let Some((triangles, edges)) = corners {
            queue.write_buffer(
                &self.indices,
                (first * 12) as u64,
                bytemuck::cast_slice(triangles),
            );
            if let Some(f) = &self.full {
                let word = first / EDGE_BITS_PER_WORD;
                queue.write_buffer(&f.edges, (word * 4) as u64, bytemuck::cast_slice(edges));
            }
        }
        if let Some(f) = &self.full {
            queue.write_buffer(
                &f.normals,
                (first * 12) as u64,
                bytemuck::cast_slice(normals),
            );
        }
    }
}

/// `points` (mm) relative to `origin`, as `f32`.
fn relative(points: &[[f32; 3]], origin: DVec3) -> Vec<[f32; 3]> {
    points
        .iter()
        .map(|p| {
            let p = DVec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]));
            (p - origin).as_vec3().to_array()
        })
        .collect()
}

/// Blender's Zero Weights for the weights overlay: which points with no
/// weight are drawn black.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ZeroWeights {
    /// None: every point coloured, no weight as 0 (blue).
    #[default]
    None,
    /// Points with no weight in the active group.
    Active,
    /// Points with no weight in any group.
    All,
}

/// The selected points as bits, one per uploaded point (point `i` is bit
/// `i % 32` of word `i / 32`); `from` gives each uploaded point's mesh
/// index when the mesh was packed. At least one word.
pub fn point_bits(mesh: &RawMesh, from: Option<&[u32]>) -> Vec<u32> {
    let count = from.map_or(mesh.vertex_count(), <[u32]>::len);
    let mut words = vec![0u32; count.div_ceil(32).max(1)];
    for i in 0..count {
        let p = from.map_or(i, |f| f[i] as usize);
        if mesh.is_point_selected(p) {
            words[i / 32] |= 1 << (i % 32);
        }
    }
    words
}

/// One smooth normal per corner of `mesh`'s display triangles
/// ([`RawMesh::triangles`], in its order), packed ([`pack_normal`]): each
/// face corner's normal by `werks_mesh::normals::corner_normals` (the
/// smooth angle, sharp edges and custom normals, 0.0.43), fanned as the
/// faces are.
pub fn corner_normals(mesh: &RawMesh, smooth_angle: f32) -> Vec<u32> {
    let normals = werks_mesh::normals::corner_normals(mesh, smooth_angle);
    let mut out = Vec::with_capacity(mesh.triangle_count() * 3);
    let mut at = 0;
    for f in (0..mesh.face_count()).filter(|&f| mesh.is_live(f)) {
        let n = mesh.face(f).len();
        let corner: Vec<u32> = normals[at..at + n]
            .iter()
            .map(|&v| pack_normal(v))
            .collect();
        at += n;
        for i in 1..n - 1 {
            out.extend_from_slice(&[corner[0], corner[i], corner[i + 1]]);
        }
    }
    out
}

/// A unit normal in one `u32`: its octahedral projection as two signed
/// 16-bit numbers, x low, as WGSL's `unpack2x16snorm` reads them. A zero
/// normal packs as +Z.
pub fn pack_normal(n: DVec3) -> u32 {
    let l1 = n.x.abs() + n.y.abs() + n.z.abs();
    if l1 == 0.0 {
        return 0;
    }
    let (mut x, mut y) = (n.x / l1, n.y / l1);
    if n.z < 0.0 {
        let (ox, oy) = (x, y);
        x = (1.0 - oy.abs()) * if ox >= 0.0 { 1.0 } else { -1.0 };
        y = (1.0 - ox.abs()) * if oy >= 0.0 { 1.0 } else { -1.0 };
    }
    let q = |v: f64| (v.clamp(-1.0, 1.0) * 32767.0).round() as i16 as u16 as u32;
    q(x) | (q(y) << 16)
}

/// [`pack_normal`] undone, as the shader does.
#[cfg(test)]
fn unpack_normal(w: u32) -> DVec3 {
    let s = |b: u32| f64::from((b as u16) as i16) / 32767.0;
    let (x, y) = (s(w & 0xffff), s(w >> 16));
    let mut n = DVec3::new(x, y, 1.0 - x.abs() - y.abs());
    let t = (-n.z).max(0.0);
    n.x += if n.x >= 0.0 { -t } else { t };
    n.y += if n.y >= 0.0 { -t } else { t };
    n.normalize()
}

/// The real-edge bits of `mesh`'s display triangles, in the order of
/// [`RawMesh::triangles`]: triangle `t` holds bits `3 (t % 10)` on in word
/// `t / 10`. Bit `k` says the edge opposite corner `k` is an edge of the
/// face. A face's fan triangle `i` (corners `c0, ci, ci+1`) always has its
/// outer edge; the edge back to `c0` only on the last triangle, and the
/// edge from `c0` only on the first.
pub fn edge_bits(mesh: &RawMesh) -> Vec<u32> {
    let mut words = vec![0u32; mesh.triangle_count().div_ceil(EDGE_BITS_PER_WORD)];
    let mut t = 0;
    for f in 0..mesh.face_count() {
        let n = mesh.face(f).len();
        for i in 1..n - 1 {
            let bits = 1 | if i == n - 2 { 2 } else { 0 } | if i == 1 { 4 } else { 0 };
            words[t / EDGE_BITS_PER_WORD] |= bits << (3 * (t % EDGE_BITS_PER_WORD));
            t += 1;
        }
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bits(words: &[u32], t: usize) -> u32 {
        (words[t / EDGE_BITS_PER_WORD] >> (3 * (t % EDGE_BITS_PER_WORD))) & 7
    }

    #[test]
    fn fans_hide_their_diagonals() {
        let mut m = RawMesh::new("fans");
        for i in 0..6 {
            let a = f32::from(i as u8);
            m.add_vertex([a.cos(), a.sin(), 0.0]);
        }
        m.add_face(&[0, 1, 2]); // a triangle: every edge real
        m.add_face(&[0, 1, 2, 3]); // a quad: one diagonal
        m.add_face(&[0, 1, 2, 3, 4, 5]); // a hexagon: three diagonals
        let w = edge_bits(&m);
        assert_eq!(bits(&w, 0), 7);
        assert_eq!((bits(&w, 1), bits(&w, 2)), (1 | 4, 1 | 2));
        let hex: Vec<u32> = (3..7).map(|t| bits(&w, t)).collect();
        assert_eq!(hex, [1 | 4, 1, 1, 1 | 2]);
        // Each face's real edges count its sides.
        assert_eq!(
            hex.iter().map(|b| b.count_ones()).sum::<u32>(),
            6,
            "a hexagon has six sides"
        );
    }

    #[test]
    fn words_hold_ten_triangles() {
        let m = werks_mesh::test_meshes::wavy_surface(25);
        let w = edge_bits(&m);
        assert_eq!(w.len(), m.triangle_count().div_ceil(10));
        assert!(w.iter().all(|&x| x < 1 << 30));
    }

    #[test]
    fn normals_pack_into_one_word() {
        for n in [
            DVec3::X,
            -DVec3::Y,
            DVec3::Z,
            -DVec3::Z,
            DVec3::new(1.0, -2.0, -3.0).normalize(),
            DVec3::new(-0.3, 0.2, 0.9).normalize(),
        ] {
            let back = unpack_normal(pack_normal(n));
            assert!((back - n).length() < 1e-4, "{n} {back}");
        }
    }

    #[test]
    fn edges_sharper_than_the_angle_stay_sharp() {
        // A box whose faces keep their own points, as an STL stores them:
        // its places are shared all the same.
        let solid = werks_mesh::test_meshes::quad_box(10.0);
        let mut m = RawMesh::new("box");
        for f in 0..solid.face_count() {
            let c: Vec<u32> = solid
                .face(f)
                .iter()
                .map(|&v| m.add_vertex(solid.positions()[v as usize]))
                .collect();
            m.add_face(&c);
        }
        let corners = m.triangles();
        let face_of = |t: usize| {
            let a = DVec3::from_array(m.positions()[corners[t * 3] as usize].map(f64::from));
            let b = DVec3::from_array(m.positions()[corners[t * 3 + 1] as usize].map(f64::from));
            let c = DVec3::from_array(m.positions()[corners[t * 3 + 2] as usize].map(f64::from));
            (b - a).cross(c - a).normalize()
        };
        // At 30°, every corner takes its own face's normal: 90° edges.
        let sharp = corner_normals(&m, 30.0);
        assert_eq!(sharp.len(), corners.len());
        for (i, &w) in sharp.iter().enumerate() {
            assert!((unpack_normal(w) - face_of(i / 3)).length() < 1e-4);
        }
        // At 180°, a corner of the box blends its three faces.
        let smooth = corner_normals(&m, 180.0);
        for &w in &smooth {
            let n = unpack_normal(w);
            for k in 0..3 {
                assert!((n[k].abs() - 1.0 / 3f64.sqrt()).abs() < 1e-4, "{n}");
            }
        }
    }

    #[test]
    fn a_curve_shades_smooth_at_30_degrees() {
        // The wavy surface's neighbouring faces lie within a few degrees, so
        // shared corners share one normal at 30°.
        let m = werks_mesh::test_meshes::wavy_surface(25);
        let n = corner_normals(&m, 30.0);
        let c = m.triangles();
        let mut by_point = std::collections::HashMap::new();
        for (i, &v) in c.iter().enumerate() {
            by_point.entry(v).or_insert_with(Vec::new).push(n[i]);
        }
        let blended = by_point
            .values()
            .filter(|ns| ns.iter().all(|&w| w == ns[0]))
            .count();
        assert_eq!(blended, by_point.len());
    }
}
