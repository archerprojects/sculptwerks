//! SculptWerks — the Boolean's test checks | v0.0.36 | Monday 30 November 2026
//!
//! For the tests only: whether a mesh is whole, counted as the faults a
//! closed solid must not have. Points at one place count as one, as the
//! cut takes them.

use std::collections::HashMap;
use werks_geom::DVec3;
use werks_mesh::raw::RawMesh;

/// The faults of `m`: crossing pairs, open edges, over-shared edges,
/// non-manifold points, edges whose two faces run the same way.
pub fn faults(m: &RawMesh) -> [u64; 5] {
    let crossings = match crate::cut::cut(m, None) {
        Ok(c) => c.pairs as u64,
        Err(_) => 0,
    };
    let (place, _) = m.coincident_groups();
    let live: Vec<usize> = (0..m.face_count()).filter(|&f| m.is_live(f)).collect();
    // Each edge's uses, by direction.
    let mut edges: HashMap<(u32, u32), (u32, u32)> = HashMap::new();
    for &f in &live {
        let c: Vec<u32> = m.face(f).iter().map(|&v| place[v as usize]).collect();
        for k in 0..c.len() {
            let (a, b) = (c[k], c[(k + 1) % c.len()]);
            if a == b {
                continue;
            }
            let e = edges.entry((a.min(b), a.max(b))).or_default();
            if a < b {
                e.0 += 1;
            } else {
                e.1 += 1;
            }
        }
    }
    let mut open = 0;
    let mut over = 0;
    let mut flipped = 0;
    for &(f, b) in edges.values() {
        match f + b {
            1 => open += 1,
            2 if f != 1 => flipped += 1,
            2 => {}
            _ => over += 1,
        }
    }
    // A point is manifold when its faces form one fan: count the fans by
    // joining faces round it that share an edge from it.
    let mut round: HashMap<u32, Vec<(u32, u32)>> = HashMap::new();
    for &f in &live {
        let c: Vec<u32> = m.face(f).iter().map(|&v| place[v as usize]).collect();
        let n = c.len();
        for k in 0..n {
            let (prev, here, next) = (c[(k + n - 1) % n], c[k], c[(k + 1) % n]);
            round.entry(here).or_default().push((prev, next));
        }
    }
    let mut nonmanifold = 0;
    for corners in round.values() {
        // Union the corners sharing a spoke (a neighbour point).
        let mut parent: Vec<usize> = (0..corners.len()).collect();
        fn find(p: &mut [usize], mut i: usize) -> usize {
            while p[i] != i {
                p[i] = p[p[i]];
                i = p[i];
            }
            i
        }
        let mut by_spoke: HashMap<u32, usize> = HashMap::new();
        for (i, &(a, b)) in corners.iter().enumerate() {
            for s in [a, b] {
                if let Some(&j) = by_spoke.get(&s) {
                    let (x, y) = (find(&mut parent, i), find(&mut parent, j));
                    parent[x] = y;
                } else {
                    by_spoke.insert(s, i);
                }
            }
        }
        let fans = (0..corners.len())
            .filter(|&i| find(&mut parent, i) == i)
            .count();
        if fans > 1 {
            nonmanifold += 1;
        }
    }
    [crossings, open, over, nonmanifold, flipped]
}

/// The signed volume of the live faces.
pub fn volume(m: &RawMesh) -> f64 {
    let p = |v: u32| DVec3::from_array(m.positions()[v as usize].map(f64::from));
    (0..m.face_count())
        .filter(|&f| m.is_live(f))
        .map(|f| {
            let c = m.face(f);
            (1..c.len() - 1)
                .map(|i| p(c[0]).dot(p(c[i]).cross(p(c[i + 1]))) / 6.0)
                .sum::<f64>()
        })
        .sum()
}

/// Faces under 1e-8 mm²: of no area.
pub fn zero_area(m: &RawMesh) -> usize {
    let p = |v: u32| DVec3::from_array(m.positions()[v as usize].map(f64::from));
    (0..m.face_count())
        .filter(|&f| m.is_live(f))
        .filter(|&f| {
            let c = m.face(f);
            (1..c.len() - 1)
                .map(|i| (p(c[i]) - p(c[0])).cross(p(c[i + 1]) - p(c[0])).length())
                .sum::<f64>()
                * 0.5
                < 1e-8
        })
        .count()
}
