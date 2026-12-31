//! SculptWerks — selection | v0.0.30 | Tuesday 24 November 2026
//!
//! Selection as Blender makes it: a tool finds the points, edges or faces
//! under a click, box, lasso or circle (the canvas does that), and a
//! [`Mode`] says how they join those already selected. Blender 4.0.2's
//! modes, read from its `view3d.select_box` operator:
//!
//! | Mode | Found | Not found |
//! |---|---|---|
//! | Set | selected | deselected |
//! | Extend | selected | unchanged |
//! | Subtract | deselected | unchanged |
//! | Difference | flipped | unchanged |
//! | Intersect | unchanged | deselected |
//!
//! **Select modes**: Vertices, Edges
//! or Faces ([`Kind`]), as Blender's edit mode has. What the mode picks is
//! selected; the other two follow it, as Blender flushes them:
//!
//! * **Vertices:** an edge is selected when both its points are, a face
//!   when all its points are;
//! * **Edges:** a point is selected when an edge of it is, a face when all
//!   its edges are;
//! * **Faces:** the points and edges of the selected faces are selected.
//!
//! Changing mode keeps what the new mode's own elements had and flushes
//! from them ([`switch`]), so going from Faces to Vertices keeps the faces'
//! points and selects any face they close.
//!
//! Every change comes back as [`Flips`]: the faces, points and edges whose
//! selection flips, ready for an [`Edit`](crate::history::Edit), so a
//! selection change is one undo step costing in proportion to what changed.
//! Removed faces are never selected or deselected, and only points and
//! edges of live faces are selected.

use std::collections::{HashMap, HashSet};

use crate::history::Edit;
use crate::raw::{RawMesh, edge_key};

/// What a select tool picks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Kind {
    /// Points.
    Vertices,
    /// Edges.
    Edges,
    /// Faces.
    #[default]
    Faces,
}

/// Elements a tool found, of one kind.
#[derive(Debug, Clone, PartialEq)]
pub enum Found {
    /// Points, by index.
    Points(Vec<u32>),
    /// Edges, by their points.
    Edges(Vec<[u32; 2]>),
    /// Faces, by index.
    Faces(Vec<u32>),
}

impl Found {
    /// Nothing, of `kind`.
    pub fn none(kind: Kind) -> Self {
        match kind {
            Kind::Vertices => Self::Points(Vec::new()),
            Kind::Edges => Self::Edges(Vec::new()),
            Kind::Faces => Self::Faces(Vec::new()),
        }
    }

    /// Every live element of `kind` in `mesh`.
    pub fn every(mesh: &RawMesh, kind: Kind) -> Self {
        match kind {
            Kind::Vertices => Self::Points(mesh.packed_points()),
            Kind::Edges => Self::Edges(live_edges(mesh).into_iter().collect()),
            Kind::Faces => Self::Faces(live(mesh).collect()),
        }
    }

    /// The kind found.
    pub fn kind(&self) -> Kind {
        match self {
            Self::Points(_) => Kind::Vertices,
            Self::Edges(_) => Kind::Edges,
            Self::Faces(_) => Kind::Faces,
        }
    }

    /// Adds `more`, of the same kind; another kind is ignored.
    pub fn extend(&mut self, more: Found) {
        match (self, more) {
            (Self::Points(a), Self::Points(b)) | (Self::Faces(a), Self::Faces(b)) => a.extend(b),
            (Self::Edges(a), Self::Edges(b)) => a.extend(b),
            _ => {}
        }
    }
}

/// The faces, points and edges whose selection flips.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Flips {
    /// Faces, sorted.
    pub faces: Vec<u32>,
    /// Points, sorted.
    pub points: Vec<u32>,
    /// Edges, sorted.
    pub edges: Vec<[u32; 2]>,
}

impl Flips {
    /// Whether nothing flips.
    pub fn is_empty(&self) -> bool {
        self.faces.is_empty() && self.points.is_empty() && self.edges.is_empty()
    }

    /// The flips as an edit.
    pub fn into_edit(self) -> Edit {
        Edit {
            toggled: self.faces,
            toggled_points: self.points,
            toggled_edges: self.edges,
            ..Edit::default()
        }
    }
}

/// A selection as it stands: faces, points and edges.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    faces: Vec<bool>,
    points: Vec<bool>,
    edges: HashSet<[u32; 2]>,
}

impl Snapshot {
    /// `mesh`'s selection.
    pub fn of(mesh: &RawMesh) -> Self {
        Self {
            faces: (0..mesh.face_count())
                .map(|f| mesh.is_selected(f))
                .collect(),
            points: (0..mesh.vertex_count())
                .map(|p| mesh.is_point_selected(p))
                .collect(),
            edges: mesh.selected_edges().clone(),
        }
    }

    /// Puts `mesh`'s selection back as it was.
    pub fn restore(&self, mesh: &mut RawMesh) {
        for (f, &on) in self.faces.iter().enumerate().take(mesh.face_count()) {
            mesh.set_selected(f, on);
        }
        for (p, &on) in self.points.iter().enumerate().take(mesh.vertex_count()) {
            mesh.set_point_selected(p, on);
        }
        let now: Vec<[u32; 2]> = mesh.selected_edges().iter().copied().collect();
        for [a, b] in now {
            mesh.set_edge_selected(a, b, false);
        }
        for &[a, b] in &self.edges {
            mesh.set_edge_selected(a, b, true);
        }
    }
}

/// Whether an element is selected after joining by `mode`, given whether
/// it was (`on`) and whether it was found.
fn joined(on: bool, found: bool, mode: Mode) -> bool {
    match mode {
        Mode::Set => found,
        Mode::Extend => on || found,
        Mode::Subtract => on && !found,
        Mode::Difference => on != found,
        Mode::Intersect => on && found,
    }
}

/// The flips that join `found` to `mesh`'s selection by `mode`, the other
/// two kinds following as the module notes say. `found` may hold repeats,
/// removed faces and points or edges no live face has.
pub fn change(mesh: &RawMesh, found: &Found, mode: Mode) -> Flips {
    let primary = match found {
        Found::Points(found) => {
            let mut hit = vec![false; mesh.vertex_count()];
            for &p in found {
                if let Some(h) = hit.get_mut(p as usize) {
                    *h = true;
                }
            }
            Primary::Points(
                (0..mesh.vertex_count())
                    .map(|p| joined(mesh.is_point_selected(p), hit[p], mode))
                    .collect(),
            )
        }
        Found::Edges(found) => {
            let hit: HashSet<[u32; 2]> = found.iter().map(|e| edge_key(e[0], e[1])).collect();
            let on = mesh.selected_edges();
            let edges = on
                .union(&hit)
                .filter(|e| joined(on.contains(*e), hit.contains(*e), mode))
                .copied()
                .collect();
            Primary::Edges(edges)
        }
        Found::Faces(found) => {
            let mut hit = vec![false; mesh.face_count()];
            for &f in found {
                if let Some(h) = hit.get_mut(f as usize) {
                    *h = true;
                }
            }
            Primary::Faces(
                (0..mesh.face_count())
                    .map(|f| joined(mesh.is_selected(f), hit[f], mode))
                    .collect(),
            )
        }
    };
    flips(mesh, primary)
}

/// The flips that change select mode to `kind`: the new mode's own
/// elements keep their selection and the rest follow them.
pub fn switch(mesh: &RawMesh, kind: Kind) -> Flips {
    let primary = match kind {
        Kind::Vertices => Primary::Points(
            (0..mesh.vertex_count())
                .map(|p| mesh.is_point_selected(p))
                .collect(),
        ),
        Kind::Edges => Primary::Edges(mesh.selected_edges().clone()),
        Kind::Faces => Primary::Faces(
            (0..mesh.face_count())
                .map(|f| mesh.is_selected(f))
                .collect(),
        ),
    };
    flips(mesh, primary)
}

/// The flips that select every live element of `kind`.
pub fn all(mesh: &RawMesh, kind: Kind) -> Flips {
    change(mesh, &Found::every(mesh, kind), Mode::Set)
}

/// The flips that deselect everything.
pub fn none(mesh: &RawMesh, kind: Kind) -> Flips {
    change(mesh, &Found::none(kind), Mode::Set)
}

/// The flips that invert the selection of `kind`'s elements.
pub fn invert(mesh: &RawMesh, kind: Kind) -> Flips {
    change(mesh, &Found::every(mesh, kind), Mode::Difference)
}

/// The flips that flip the faces `faces`, the points and edges following
/// the faces.
pub fn flip_faces(mesh: &RawMesh, faces: &[u32]) -> Flips {
    let mut on: Vec<bool> = (0..mesh.face_count())
        .map(|f| mesh.is_selected(f))
        .collect();
    for &f in faces {
        if let Some(s) = on.get_mut(f as usize) {
            *s = !*s;
        }
    }
    flips(mesh, Primary::Faces(on))
}

/// The selection of one kind, from which the others follow.
enum Primary {
    Points(Vec<bool>),
    Edges(HashSet<[u32; 2]>),
    Faces(Vec<bool>),
}

/// The flips from `mesh`'s selection to `primary` and what follows it.
fn flips(mesh: &RawMesh, primary: Primary) -> Flips {
    let (n_points, n_faces) = (mesh.vertex_count(), mesh.face_count());
    let mut used = vec![false; n_points];
    for f in live(mesh) {
        for &v in mesh.face(f as usize) {
            used[v as usize] = true;
        }
    }
    let mut points = vec![false; n_points];
    let mut edges = HashSet::new();
    let mut faces = vec![false; n_faces];
    match primary {
        Primary::Points(on) => {
            for p in 0..n_points {
                points[p] = on[p] && used[p];
            }
            for f in live(mesh) {
                let c = mesh.face(f as usize);
                let mut all = true;
                for i in 0..c.len() {
                    let (a, b) = (c[i], c[(i + 1) % c.len()]);
                    let (sa, sb) = (points[a as usize], points[b as usize]);
                    all &= sa;
                    if sa && sb {
                        edges.insert(edge_key(a, b));
                    }
                }
                faces[f as usize] = all;
            }
        }
        Primary::Edges(on) => {
            for f in live(mesh) {
                let c = mesh.face(f as usize);
                let mut all = true;
                for i in 0..c.len() {
                    let e = edge_key(c[i], c[(i + 1) % c.len()]);
                    if on.contains(&e) {
                        edges.insert(e);
                        points[e[0] as usize] = true;
                        points[e[1] as usize] = true;
                    } else {
                        all = false;
                    }
                }
                faces[f as usize] = all;
            }
        }
        Primary::Faces(on) => {
            for f in live(mesh).filter(|&f| on[f as usize]) {
                let c = mesh.face(f as usize);
                faces[f as usize] = true;
                for i in 0..c.len() {
                    points[c[i] as usize] = true;
                    edges.insert(edge_key(c[i], c[(i + 1) % c.len()]));
                }
            }
        }
    }
    let mut out = Flips {
        faces: live(mesh)
            .filter(|&f| mesh.is_selected(f as usize) != faces[f as usize])
            .collect(),
        points: (0..n_points as u32)
            .filter(|&p| mesh.is_point_selected(p as usize) != points[p as usize])
            .collect(),
        edges: mesh
            .selected_edges()
            .symmetric_difference(&edges)
            .copied()
            .collect(),
    };
    out.edges.sort_unstable();
    out
}

/// Every edge of a live face, by its points.
pub fn live_edges(mesh: &RawMesh) -> HashSet<[u32; 2]> {
    let mut out = HashSet::new();
    for f in live(mesh) {
        out.extend(face_edges(mesh.face(f as usize)));
    }
    out
}

/// A face's edges, by their points, from its corners in order.
pub fn face_edges(corners: &[u32]) -> impl Iterator<Item = [u32; 2]> + '_ {
    (0..corners.len()).map(move |i| edge_key(corners[i], corners[(i + 1) % corners.len()]))
}

/// The selected edges as bits per display triangle, for the GPU, in the
/// order of [`RawMesh::triangles`]: bit `k` of triangle `t`'s three (bits
/// `3 (t % 10)` on in word `t / 10`) says the edge opposite its corner `k`
/// is a selected edge of its face. Fan diagonals are never set.
pub fn triangle_edge_bits(mesh: &RawMesh) -> Vec<u32> {
    let mut words = vec![0u32; mesh.triangle_count().div_ceil(10)];
    let mut t = 0;
    for f in live(mesh) {
        let c = mesh.face(f as usize);
        let n = c.len();
        for i in 1..n - 1 {
            let mut bits = 0;
            if mesh.is_edge_selected(c[i], c[i + 1]) {
                bits |= 1;
            }
            if i == n - 2 && mesh.is_edge_selected(c[i + 1], c[0]) {
                bits |= 2;
            }
            if i == 1 && mesh.is_edge_selected(c[0], c[i]) {
                bits |= 4;
            }
            words[t / 10] |= bits << (3 * (t % 10));
            t += 1;
        }
    }
    words
}

/// How the faces a tool finds join the selection.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Mode {
    /// The faces found become the selection.
    #[default]
    Set,
    /// The faces found are added (+).
    Extend,
    /// The faces found are taken away (−).
    Subtract,
    /// The faces found flip.
    Difference,
    /// Only faces both selected and found stay.
    Intersect,
}

/// Every live face, in order.
fn live(mesh: &RawMesh) -> impl Iterator<Item = u32> + '_ {
    (0..mesh.face_count())
        .filter(|&f| mesh.is_live(f))
        .map(|f| f as u32)
}

/// The face each display triangle of [`RawMesh::triangles`] comes from, in
/// the same order.
pub fn triangle_faces(mesh: &RawMesh) -> Vec<u32> {
    let mut out = Vec::with_capacity(mesh.triangle_count());
    for f in (0..mesh.face_count()).filter(|&f| mesh.is_live(f)) {
        out.extend(std::iter::repeat_n(f as u32, mesh.face(f).len() - 2));
    }
    out
}

/// The selection as bits per display triangle, for the GPU: triangle `t`
/// is bit `t % 32` of word `t / 32`.
pub fn triangle_bits(mesh: &RawMesh) -> Vec<u32> {
    let mut words = vec![0u32; mesh.triangle_count().div_ceil(32)];
    let mut t = 0;
    for f in (0..mesh.face_count()).filter(|&f| mesh.is_live(f)) {
        let n = mesh.face(f).len() - 2;
        if mesh.is_selected(f) {
            for k in t..t + n {
                words[k / 32] |= 1 << (k % 32);
            }
        }
        t += n;
    }
    words
}

/// One element of the select history: a point, an edge or a face.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Element {
    /// A point.
    Point(u32),
    /// An edge, by its points.
    Edge([u32; 2]),
    /// A face.
    Face(u32),
}

impl Element {
    /// The element as a one-item [`Found`].
    pub fn found(self) -> Found {
        match self {
            Element::Point(v) => Found::Points(vec![v]),
            Element::Edge(e) => Found::Edges(vec![e]),
            Element::Face(f) => Found::Faces(vec![f]),
        }
    }

    /// Its centre (`UI_STANDARD.md` §2.2, Blender's): a point's position, an
    /// edge's midpoint, a face's corner average.
    pub fn centre(self, mesh: &RawMesh) -> Option<[f64; 3]> {
        let at = |v: u32| mesh.positions().get(v as usize).map(|p| p.map(f64::from));
        let mean = |vs: &[u32]| {
            let mut m = [0.0f64; 3];
            for &v in vs {
                let p = at(v)?;
                for k in 0..3 {
                    m[k] += p[k] / vs.len() as f64;
                }
            }
            Some(m)
        };
        match self {
            Element::Point(v) => at(v),
            Element::Edge(e) => mean(&e),
            Element::Face(f) => { (f as usize) < mesh.face_count() && mesh.is_live(f as usize) }
                .then(|| mean(mesh.face(f as usize)))
                .flatten(),
        }
    }
}

/// The select history (Blender's, `UI_STANDARD.md` §2.2; SD-SW-010): the
/// elements picked, in order; the **active element** is the last one still
/// selected. A plain click starts it afresh ([`Self::set`]); Ctrl+click
/// adds an element and makes it active even when already selected
/// ([`Self::add`]); Shift+click takes one out ([`Self::remove`]), the one
/// picked before becoming active. Box, Lasso and Circle leave it alone, so
/// the active element stays while it is still selected.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SelectHistory {
    items: Vec<Element>,
}

impl SelectHistory {
    /// A plain click: only `e`, or nothing.
    pub fn set(&mut self, e: Option<Element>) {
        self.items.clear();
        self.items.extend(e);
    }

    /// Ctrl+click (and the path pick's end): `e` made active, taken out of
    /// the history first if it was already there.
    pub fn add(&mut self, e: Element) {
        self.items.retain(|x| *x != e);
        self.items.push(e);
    }

    /// Shift+click: `e` taken out.
    pub fn remove(&mut self, e: Element) {
        self.items.retain(|x| *x != e);
    }

    /// Forgets every element (a new mesh).
    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// The active element: the last one picked that is still selected.
    pub fn active(&self, mesh: &RawMesh) -> Option<Element> {
        self.items
            .iter()
            .rev()
            .copied()
            .find(|e| is_selected(mesh, &e.found()))
    }
}

/// Whether the one item in `found` is selected: where a Tweak drag that
/// starts on it moves the selection rather than boxing.
pub fn is_selected(mesh: &RawMesh, found: &Found) -> bool {
    match found {
        Found::Points(v) => v
            .first()
            .is_some_and(|&p| mesh.is_point_selected(p as usize)),
        Found::Edges(v) => v.first().is_some_and(|&[a, b]| mesh.is_edge_selected(a, b)),
        Found::Faces(v) => v.first().is_some_and(|&f| mesh.is_selected(f as usize)),
    }
}

/// The points a move of the selection takes: the selected points, the ends
/// of the selected edges and the corners of the selected faces, each once,
/// sorted.
pub fn moving_points(mesh: &RawMesh) -> Vec<u32> {
    let mut out = crate::groups::selected_points(mesh);
    for &[a, b] in mesh.selected_edges() {
        out.push(a);
        out.push(b);
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// The average of `points` (mm); `None` for none.
pub fn median(mesh: &RawMesh, points: &[u32]) -> Option<[f64; 3]> {
    let mut sum = [0.0f64; 3];
    let mut n = 0usize;
    for p in points
        .iter()
        .filter_map(|&p| mesh.positions().get(p as usize))
    {
        for k in 0..3 {
            sum[k] += f64::from(p[k]);
        }
        n += 1;
    }
    (n > 0).then(|| sum.map(|v| v / n as f64))
}

/// The centre of the box round `points` (mm); `None` for none.
pub fn box_centre(mesh: &RawMesh, points: &[u32]) -> Option<[f64; 3]> {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in points
        .iter()
        .filter_map(|&p| mesh.positions().get(p as usize))
    {
        for k in 0..3 {
            lo[k] = lo[k].min(f64::from(p[k]));
            hi[k] = hi[k].max(f64::from(p[k]));
        }
    }
    (lo[0] <= hi[0]).then(|| [0, 1, 2].map(|k| (lo[k] + hi[k]) / 2.0))
}

/// The edit putting every one of `points` on `target` (mm), as Blender's
/// edit-mode Selection to Cursor and Selection to Active: one undo step.
pub fn gather_edit(mesh: &RawMesh, points: &[u32], target: [f64; 3]) -> crate::history::Edit {
    let after = target.map(|v| v as f32);
    let moved = points
        .iter()
        .filter_map(|&p| {
            let before = *mesh.positions().get(p as usize)?;
            (after != before).then_some((p, before, after))
        })
        .collect();
    crate::history::Edit {
        moved,
        ..crate::history::Edit::default()
    }
}

/// The edit moving `points` by `delta` (mm): one undo step.
pub fn move_edit(mesh: &RawMesh, points: &[u32], delta: [f64; 3]) -> crate::history::Edit {
    let moved = points
        .iter()
        .filter_map(|&p| {
            let before = *mesh.positions().get(p as usize)?;
            let after = [0, 1, 2].map(|k| (f64::from(before[k]) + delta[k]) as f32);
            (after != before).then_some((p, before, after))
        })
        .collect();
    crate::history::Edit {
        moved,
        ..crate::history::Edit::default()
    }
}

/// The path pick (Ctrl + Shift + click): the
/// points from `from` to `to` along the shortest way over live edges, in
/// order, both ends included; `None` when no way joins them.
pub fn point_path(mesh: &RawMesh, from: u32, to: u32) -> Option<Vec<u32>> {
    let n = mesh.vertex_count() as u32;
    if from >= n || to >= n {
        return None;
    }
    let mut adj: HashMap<u32, Vec<u32>> = HashMap::new();
    for [a, b] in live_edges(mesh) {
        adj.entry(a).or_default().push(b);
        adj.entry(b).or_default().push(a);
    }
    let at = |v: u32| {
        let p = mesh.positions()[v as usize];
        [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])]
    };
    let dist = |a: u32, b: u32| {
        let (p, q) = (at(a), at(b));
        ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt()
    };
    shortest(from, to, |v| {
        adj.get(&v)
            .map(|l| l.iter().map(|&w| (w, dist(v, w))).collect())
            .unwrap_or_default()
    })
}

/// The edges along the shortest way between edges `from` and `to`, in
/// order, both included: the point path between their nearest ends.
pub fn edge_path(mesh: &RawMesh, from: [u32; 2], to: [u32; 2]) -> Option<Vec<[u32; 2]>> {
    let mut best: Option<Vec<u32>> = None;
    for a in from {
        for b in to {
            if let Some(p) = point_path(mesh, a, b)
                && best.as_ref().is_none_or(|q| p.len() < q.len())
            {
                best = Some(p);
            }
        }
    }
    let points = best?;
    let mut out = vec![edge_key(from[0], from[1])];
    for w in points.windows(2) {
        let e = edge_key(w[0], w[1]);
        if !out.contains(&e) {
            out.push(e);
        }
    }
    let last = edge_key(to[0], to[1]);
    if !out.contains(&last) {
        out.push(last);
    }
    Some(out)
}

/// The faces along the shortest way between faces `from` and `to` across
/// shared edges (by the distance between their middles), in order.
pub fn face_path(mesh: &RawMesh, from: u32, to: u32) -> Option<Vec<u32>> {
    let n = mesh.face_count();
    if from as usize >= n
        || to as usize >= n
        || !mesh.is_live(from as usize)
        || !mesh.is_live(to as usize)
    {
        return None;
    }
    let mut by_edge: HashMap<[u32; 2], Vec<u32>> = HashMap::new();
    for f in live(mesh) {
        for e in face_edges(mesh.face(f as usize)) {
            by_edge.entry(e).or_default().push(f);
        }
    }
    let mid = |f: u32| {
        let c = mesh.face(f as usize);
        let mut m = [0.0f64; 3];
        for &v in c {
            let p = mesh.positions()[v as usize];
            for k in 0..3 {
                m[k] += f64::from(p[k]) / c.len() as f64;
            }
        }
        m
    };
    shortest(from, to, |f| {
        let a = mid(f);
        face_edges(mesh.face(f as usize))
            .flat_map(|e| by_edge.get(&e).into_iter().flatten().copied())
            .filter(|&g| g != f)
            .map(|g| {
                let b = mid(g);
                (
                    g,
                    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt(),
                )
            })
            .collect()
    })
}

/// Dijkstra from `from` to `to` over `next`'s neighbours and lengths.
fn shortest(from: u32, to: u32, next: impl Fn(u32) -> Vec<(u32, f64)>) -> Option<Vec<u32>> {
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;
    let mut best: HashMap<u32, (f64, u32)> = HashMap::new();
    best.insert(from, (0.0, from));
    let mut heap = BinaryHeap::new();
    heap.push(Reverse((0u64, from)));
    while let Some(Reverse((bits, v))) = heap.pop() {
        let d = f64::from_bits(bits);
        if v == to {
            break;
        }
        if best.get(&v).is_some_and(|b| b.0 < d) {
            continue;
        }
        for (w, l) in next(v) {
            let nd = d + l;
            if best.get(&w).is_none_or(|b| nd < b.0) {
                best.insert(w, (nd, v));
                heap.push(Reverse((nd.to_bits(), w)));
            }
        }
    }
    best.get(&to)?;
    let mut path = vec![to];
    let mut v = to;
    while v != from {
        v = best[&v].1;
        path.push(v);
    }
    path.reverse();
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::History;

    /// Six quads; faces 0 and 1 selected, face 5 removed.
    fn mesh() -> RawMesh {
        let mut m = crate::test_meshes::quad_box(10.0);
        m.set_removed(5, true);
        run(&mut m, |m| change(m, &Found::Faces(vec![0, 1]), Mode::Set));
        m
    }

    fn apply(m: &mut RawMesh, flips: Flips) {
        History::default().apply(m, flips.into_edit());
    }

    #[test]
    fn the_active_element_follows_the_select_history() {
        let mut m = crate::test_meshes::quad_box(10.0);
        let mut h = SelectHistory::default();
        // A plain click on face 0.
        run(&mut m, |m| change(m, &Found::Faces(vec![0]), Mode::Set));
        h.set(Some(Element::Face(0)));
        assert_eq!(h.active(&m), Some(Element::Face(0)));
        // Ctrl+click face 1, then Ctrl+click face 0 again: already
        // selected, it becomes active.
        run(&mut m, |m| change(m, &Found::Faces(vec![1]), Mode::Extend));
        h.add(Element::Face(1));
        assert_eq!(h.active(&m), Some(Element::Face(1)));
        h.add(Element::Face(0));
        assert_eq!(h.active(&m), Some(Element::Face(0)));
        // Shift+click face 0: the one picked before is active.
        run(&mut m, |m| {
            change(m, &Found::Faces(vec![0]), Mode::Subtract)
        });
        h.remove(Element::Face(0));
        assert_eq!(h.active(&m), Some(Element::Face(1)));
        // A box that deselects face 1 leaves no active element.
        run(&mut m, |m| {
            change(m, &Found::Faces(vec![1]), Mode::Subtract)
        });
        assert_eq!(h.active(&m), None);
        // Centres: a point, an edge's midpoint, a face's corner average.
        let p0 = m.positions()[0].map(f64::from);
        assert_eq!(Element::Point(0).centre(&m), Some(p0));
        let p1 = m.positions()[1].map(f64::from);
        let mid = Element::Edge([0, 1]).centre(&m).unwrap();
        for k in 0..3 {
            assert!((mid[k] - (p0[k] + p1[k]) / 2.0).abs() < 1e-9);
        }
        let c = Element::Face(0).centre(&m).unwrap();
        assert!(c[2].abs() < 1e-9, "the bottom face's middle: {c:?}");
    }

    #[test]
    fn a_move_of_the_selection_is_one_undo_step() {
        let mut m = crate::test_meshes::quad_box(10.0);
        let original = m.clone();
        run(&mut m, |m| change(m, &Found::Faces(vec![0]), Mode::Set));
        assert!(is_selected(&m, &Found::Faces(vec![0])));
        assert!(!is_selected(&m, &Found::Faces(vec![1])));
        let points = moving_points(&m);
        assert_eq!(points, [0, 1, 2, 3], "the bottom face's corners");
        let mut h = History::default();
        let e = move_edit(&m, &points, [0.0, 0.0, -2.0]);
        h.apply(&mut m, e);
        assert_eq!(m.positions()[0][2], -2.0);
        assert_eq!(m.positions()[4], original.positions()[4], "the top stays");
        h.undo(&mut m);
        assert_eq!(m.positions(), original.positions());
    }

    #[test]
    fn paths_follow_the_shortest_way() {
        let m = crate::test_meshes::quad_box(10.0);
        // The box's points: 0–3 the bottom, 4–7 the top.
        let p = point_path(&m, 0, 0).unwrap();
        assert_eq!(p, [0]);
        let p = point_path(&m, 0, 6).unwrap();
        assert_eq!(p.first(), Some(&0));
        assert_eq!(p.last(), Some(&6));
        assert_eq!(
            p.len(),
            4,
            "three edges between the cube's opposite corners"
        );
        for w in p.windows(2) {
            assert!(live_edges(&m).contains(&edge_key(w[0], w[1])));
        }
        let e = edge_path(&m, [0, 1], edge_key(6, 7)).unwrap();
        assert_eq!(e.first(), Some(&edge_key(0, 1)));
        assert_eq!(e.last(), Some(&edge_key(6, 7)));
        let f = face_path(&m, 0, 1).unwrap();
        assert_eq!(f.first(), Some(&0));
        assert_eq!(f.last(), Some(&1));
        assert!(f.len() >= 2);
    }

    fn run(m: &mut RawMesh, flips: impl FnOnce(&RawMesh) -> Flips) {
        let flips = flips(m);
        apply(m, flips);
    }

    fn faces(m: &RawMesh) -> Vec<usize> {
        (0..m.face_count()).filter(|&f| m.is_selected(f)).collect()
    }

    fn points(m: &RawMesh) -> Vec<usize> {
        (0..m.vertex_count())
            .filter(|&p| m.is_point_selected(p))
            .collect()
    }

    fn after(mode: Mode, found: &[u32]) -> Vec<usize> {
        let mut m = mesh();
        let flips = change(&m, &Found::Faces(found.to_vec()), mode);
        apply(&mut m, flips);
        faces(&m)
    }

    #[test]
    fn each_mode_joins_as_blenders_does() {
        // Found: 1 (selected), 2 (not), 5 (removed), and 2 again.
        let found = [1, 2, 5, 2];
        assert_eq!(after(Mode::Set, &found), [1, 2]);
        assert_eq!(after(Mode::Extend, &found), [0, 1, 2]);
        assert_eq!(after(Mode::Subtract, &found), [0]);
        assert_eq!(after(Mode::Difference, &found), [0, 2]);
        assert_eq!(after(Mode::Intersect, &found), [1]);
        assert_eq!(after(Mode::Set, &[]), Vec::<usize>::new(), "a miss clears");
    }

    #[test]
    fn all_none_and_invert_pass_removed_faces_by() {
        let m = mesh();
        assert_eq!(all(&m, Kind::Faces).faces, [2, 3, 4]);
        assert_eq!(none(&m, Kind::Faces).faces, [0, 1]);
        assert_eq!(invert(&m, Kind::Faces).faces, [0, 1, 2, 3, 4]);
    }

    #[test]
    fn faces_carry_their_points_and_edges() {
        let m = mesh();
        let mut on: Vec<usize> = m
            .face(0)
            .iter()
            .chain(m.face(1))
            .map(|&p| p as usize)
            .collect();
        on.sort_unstable();
        on.dedup();
        assert_eq!(points(&m), on);
        // The bottom and the top: eight edges.
        assert_eq!(m.selected_edges().len(), 8);
    }

    #[test]
    fn points_select_the_edges_and_faces_they_close() {
        let mut m = crate::test_meshes::quad_box(10.0);
        let f = m.face(0).to_vec();
        // Three corners: two edges, no face.
        run(&mut m, |m| {
            change(m, &Found::Points(f[..3].to_vec()), Mode::Set)
        });
        assert_eq!(m.selected_edges().len(), 2);
        assert!(faces(&m).is_empty());
        // The fourth closes the face.
        run(&mut m, |m| {
            change(m, &Found::Points(vec![f[3]]), Mode::Extend)
        });
        assert_eq!(faces(&m), [0]);
        assert_eq!(m.selected_edges().len(), 4);
        // Undo takes the whole change back.
        let mut h = History::default();
        let flips = none(&m, Kind::Vertices);
        h.apply(&mut m, flips.into_edit());
        assert!(points(&m).is_empty() && faces(&m).is_empty());
        assert!(m.selected_edges().is_empty());
        h.undo(&mut m);
        assert_eq!(faces(&m), [0]);
    }

    #[test]
    fn edges_select_their_points_and_the_faces_they_ring() {
        let mut m = crate::test_meshes::quad_box(10.0);
        let f = m.face(0).to_vec();
        let ring: Vec<[u32; 2]> = face_edges(&f).collect();
        run(&mut m, |m| {
            change(m, &Found::Edges(ring[..3].to_vec()), Mode::Set)
        });
        assert_eq!(points(&m).len(), 4);
        assert!(faces(&m).is_empty(), "three edges do not ring the face");
        assert_eq!(m.selected_edges().len(), 3);
        run(&mut m, |m| {
            change(m, &Found::Edges(vec![ring[3]]), Mode::Extend)
        });
        assert_eq!(faces(&m), [0]);
        // Edges back to points: the face's points stay, and in Vertices
        // mode every edge between them is selected.
        run(&mut m, |m| {
            change(m, &Found::Edges(vec![ring[3]]), Mode::Subtract)
        });
        assert_eq!(m.selected_edges().len(), 3);
        run(&mut m, |m| switch(m, Kind::Vertices));
        assert_eq!(m.selected_edges().len(), 4);
        assert_eq!(faces(&m), [0]);
    }

    #[test]
    fn switching_to_faces_drops_points_no_face_holds() {
        let mut m = crate::test_meshes::quad_box(10.0);
        let f = m.face(0).to_vec();
        run(&mut m, |m| {
            change(m, &Found::Points(f[..3].to_vec()), Mode::Set)
        });
        run(&mut m, |m| switch(m, Kind::Faces));
        assert!(points(&m).is_empty() && m.selected_edges().is_empty());
    }

    #[test]
    fn triangles_carry_their_faces_selection() {
        let m = mesh();
        assert_eq!(triangle_faces(&m), [0, 0, 1, 1, 2, 2, 3, 3, 4, 4]);
        assert_eq!(triangle_bits(&m), [0b1111]);
        // Face 0's two triangles: the first has its outer edge and the one
        // from corner 0, the second its outer edge and the one back.
        let bits = triangle_edge_bits(&m);
        assert_eq!(bits[0] & 0o77, 0o35);
    }

    #[test]
    fn gathering_puts_every_point_on_the_target() {
        let mut m = RawMesh::new("t");
        for p in [
            [0.0, 0.0, 0.0],
            [2.0, 0.0, 0.0],
            [2.0, 4.0, 0.0],
            [9.0, 9.0, 9.0],
        ] {
            m.add_vertex(p);
        }
        let pts = [0, 1, 2];
        let med = median(&m, &pts).unwrap();
        assert!((med[0] - 4.0 / 3.0).abs() < 1e-9 && (med[1] - 4.0 / 3.0).abs() < 1e-9);
        assert_eq!(box_centre(&m, &pts), Some([1.0, 2.0, 0.0]));
        assert_eq!(median(&m, &[]), None);
        let edit = gather_edit(&m, &pts, [5.0, 5.0, 5.0]);
        assert_eq!(edit.moved.len(), 3);
        assert!(edit.moved.iter().all(|&(_, _, a)| a == [5.0, 5.0, 5.0]));
        // A point already there is left out.
        assert_eq!(gather_edit(&m, &[3], [9.0, 9.0, 9.0]).moved.len(), 0);
    }
}
