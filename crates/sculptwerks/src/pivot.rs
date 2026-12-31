//! SculptWerks — Pivot Point, 3D cursor snaps and Set Origin | v0.0.30 | Tuesday 24 November 2026
//!
//! The point Rotate, Scale and Mirror turn and scale about (Blender's
//! `transform_pivot_point`; `UI_STANDARD.md` §2.1; SD-SW-010). One setting
//! for the app, saved. Blender's five choices (no Point Clicked),
//! **Median Point** the default. Shown on the top bar after the display
//! styles, and as a pie on `.`, in Blender's layout: W Bounding Box Center,
//! E 3D Cursor, S Individual Origins, N Median Point, NW Active Element.
//! Transform and the Construct gizmo read it.
//!
//! The 3D cursor's snap pie ([`Snap`], Shift+S, Blender's
//! `VIEW3D_MT_snap_pie` less its grid items) and Set Origin ([`SetOrigin`],
//! Blender's five). In edit work Selection to Cursor and Selection to
//! Active put every selected point on the target. The object origin is a
//! point in the scene's space, millimetres, kept with the object in the
//! native file (schema 5) and written to a `.blend` as the object's place.

use serde::{Deserialize, Serialize};
use werks_mesh::raw::RawMesh;

/// The Pivot Point choices, as saved.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PivotPoint {
    /// The centre of the selection's bounding box.
    BoundingBoxCenter,
    /// The 3D cursor.
    Cursor,
    /// Each piece's own origin (each face's centre in edit work).
    IndividualOrigins,
    /// The average of the selected points.
    #[default]
    MedianPoint,
    /// The active element's centre; Median Point when there is none.
    ActiveElement,
}

impl PivotPoint {
    /// Every choice, in the dropdown's order (Blender's).
    pub const ALL: [PivotPoint; 5] = [
        PivotPoint::BoundingBoxCenter,
        PivotPoint::Cursor,
        PivotPoint::IndividualOrigins,
        PivotPoint::MedianPoint,
        PivotPoint::ActiveElement,
    ];

    /// Its name, which is also its icon's name.
    pub fn label(self) -> &'static str {
        match self {
            PivotPoint::BoundingBoxCenter => "Bounding Box Center",
            PivotPoint::Cursor => "3D Cursor",
            PivotPoint::IndividualOrigins => "Individual Origins",
            PivotPoint::MedianPoint => "Median Point",
            PivotPoint::ActiveElement => "Active Element",
        }
    }

    /// Its place in the pie: the eight sectors counted counter-clockwise
    /// from east (0 E, 2 N, 3 NW, 4 W, 6 S).
    pub fn sector(self) -> usize {
        match self {
            PivotPoint::Cursor => 0,
            PivotPoint::MedianPoint => 2,
            PivotPoint::ActiveElement => 3,
            PivotPoint::BoundingBoxCenter => 4,
            PivotPoint::IndividualOrigins => 6,
        }
    }

    /// The choice in pie sector `sector`, if any.
    pub fn at_sector(sector: usize) -> Option<PivotPoint> {
        Self::ALL.into_iter().find(|p| p.sector() == sector)
    }
}

/// The 3D cursor's snap pie items, in Blender's layout (W and E, the grid
/// items, left empty).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Snap {
    /// Every selected point onto the cursor.
    SelectionToCursor,
    /// The selection moved whole, its median point onto the cursor.
    SelectionToCursorKeep,
    /// Every selected point onto the active element's centre.
    SelectionToActive,
    /// The cursor to the selection's median point (its box centre with
    /// Bounding Box Center).
    CursorToSelected,
    /// The cursor to (0, 0, 0).
    CursorToWorldOrigin,
    /// The cursor to the active element's centre.
    CursorToActive,
}

impl Snap {
    /// Every item.
    pub const ALL: [Snap; 6] = [
        Snap::SelectionToCursor,
        Snap::SelectionToCursorKeep,
        Snap::SelectionToActive,
        Snap::CursorToSelected,
        Snap::CursorToWorldOrigin,
        Snap::CursorToActive,
    ];

    /// Its name.
    pub fn label(self) -> &'static str {
        match self {
            Snap::SelectionToCursor => "Selection to Cursor",
            Snap::SelectionToCursorKeep => "Selection to Cursor (Keep Offset)",
            Snap::SelectionToActive => "Selection to Active",
            Snap::CursorToSelected => "Cursor to Selected",
            Snap::CursorToWorldOrigin => "Cursor to World Origin",
            Snap::CursorToActive => "Cursor to Active",
        }
    }

    /// Its pie sector, counted as [`PivotPoint::sector`]: N, NW, NE, S,
    /// SW, SE.
    pub fn sector(self) -> usize {
        match self {
            Snap::SelectionToCursor => 2,
            Snap::SelectionToCursorKeep => 3,
            Snap::SelectionToActive => 1,
            Snap::CursorToSelected => 6,
            Snap::CursorToWorldOrigin => 5,
            Snap::CursorToActive => 7,
        }
    }

    /// The item in pie sector `sector`, if any.
    pub fn at_sector(sector: usize) -> Option<Snap> {
        Self::ALL.into_iter().find(|s| s.sector() == sector)
    }
}

/// Set Origin's choices (Blender's `object.origin_set`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetOrigin {
    /// The points moved so their median point sits on the origin.
    GeometryToOrigin,
    /// The origin to the points' median point.
    OriginToGeometry,
    /// The origin to the 3D cursor.
    OriginToCursor,
    /// The origin to the surface's centre of mass.
    OriginToSurfaceMass,
    /// The origin to the enclosed volume's centre of mass (closed meshes).
    OriginToVolumeMass,
}

impl SetOrigin {
    /// Every choice, in Blender's order.
    pub const ALL: [SetOrigin; 5] = [
        SetOrigin::GeometryToOrigin,
        SetOrigin::OriginToGeometry,
        SetOrigin::OriginToCursor,
        SetOrigin::OriginToSurfaceMass,
        SetOrigin::OriginToVolumeMass,
    ];

    /// Its name.
    pub fn label(self) -> &'static str {
        match self {
            SetOrigin::GeometryToOrigin => "Geometry to Origin",
            SetOrigin::OriginToGeometry => "Origin to Geometry",
            SetOrigin::OriginToCursor => "Origin to 3D Cursor",
            SetOrigin::OriginToSurfaceMass => "Origin to Center of Mass (Surface)",
            SetOrigin::OriginToVolumeMass => "Origin to Center of Mass (Volume)",
        }
    }
}

/// The points of the mesh's live faces.
pub fn used_points(mesh: &RawMesh) -> Vec<u32> {
    let mut out: Vec<u32> = (0..mesh.face_count())
        .filter(|&f| mesh.is_live(f))
        .flat_map(|f| mesh.face(f).iter().copied())
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// The live surface's centre of mass, by triangle area; `None` with no
/// area.
pub fn surface_mass_centre(mesh: &RawMesh) -> Option<[f64; 3]> {
    let p = |v: u32| werks_geom::DVec3::from(mesh.positions()[v as usize].map(f64::from));
    let (mut sum, mut total) = (werks_geom::DVec3::ZERO, 0.0);
    for t in mesh.triangles().as_chunks::<3>().0 {
        let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
        let area = (b - a).cross(c - a).length() / 2.0;
        sum += (a + b + c) / 3.0 * area;
        total += area;
    }
    (total > 1e-12).then(|| (sum / total).to_array())
}

/// The enclosed volume's centre of mass (signed tetrahedra from the world
/// origin, as Statistics' volume); `None` unless the mesh is closed with a
/// volume.
pub fn volume_mass_centre(mesh: &RawMesh) -> Option<[f64; 3]> {
    werks_mesh::statistics::statistics(mesh).volume?;
    let p = |v: u32| werks_geom::DVec3::from(mesh.positions()[v as usize].map(f64::from));
    let (mut sum, mut total) = (werks_geom::DVec3::ZERO, 0.0);
    for t in mesh.triangles().as_chunks::<3>().0 {
        let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
        let v = a.dot(b.cross(c)) / 6.0;
        sum += (a + b + c) / 4.0 * v;
        total += v;
    }
    (total.abs() > 1e-12).then(|| (sum / total).to_array())
}

/// Where `choice` puts the origin, or for Geometry to Origin how far the
/// points move (mm); `None` when it cannot (no faces; Volume on an open
/// mesh).
pub fn set_origin(
    mesh: &RawMesh,
    choice: SetOrigin,
    origin: [f64; 3],
    cursor: [f64; 3],
) -> Option<[f64; 3]> {
    let points = used_points(mesh);
    match choice {
        SetOrigin::GeometryToOrigin => {
            let m = werks_mesh::selection::median(mesh, &points)?;
            Some([0, 1, 2].map(|k| origin[k] - m[k]))
        }
        SetOrigin::OriginToGeometry => werks_mesh::selection::median(mesh, &points),
        SetOrigin::OriginToCursor => (!points.is_empty()).then_some(cursor),
        SetOrigin::OriginToSurfaceMass => surface_mass_centre(mesh),
        SetOrigin::OriginToVolumeMass => volume_mass_centre(mesh),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn five_choices_in_blenders_pie() {
        assert_eq!(PivotPoint::default(), PivotPoint::MedianPoint);
        let by_sector: Vec<_> = (0..8).map(PivotPoint::at_sector).collect();
        assert_eq!(
            by_sector,
            [
                Some(PivotPoint::Cursor),
                None,
                Some(PivotPoint::MedianPoint),
                Some(PivotPoint::ActiveElement),
                Some(PivotPoint::BoundingBoxCenter),
                None,
                Some(PivotPoint::IndividualOrigins),
                None,
            ]
        );
        let labels: Vec<_> = PivotPoint::ALL.iter().map(|p| p.label()).collect();
        assert!(!labels.contains(&"Point Clicked"));
    }

    #[test]
    fn the_snap_pie_is_blenders_less_its_grid_items() {
        let by_sector: Vec<_> = (0..8).map(Snap::at_sector).collect();
        assert_eq!(
            by_sector,
            [
                None,
                Some(Snap::SelectionToActive),
                Some(Snap::SelectionToCursor),
                Some(Snap::SelectionToCursorKeep),
                None,
                Some(Snap::CursorToWorldOrigin),
                Some(Snap::CursorToSelected),
                Some(Snap::CursorToActive),
            ]
        );
    }

    /// A closed 10 mm cube from (0, 0, 0) to (10, 10, 10), quads.
    fn cube() -> RawMesh {
        let mut m = RawMesh::new("cube");
        for i in 0..8u32 {
            let b = |k: u32| if i & (1 << k) != 0 { 10.0 } else { 0.0 };
            m.add_vertex([b(0), b(1), b(2)]);
        }
        for f in [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ] {
            m.add_face(&f);
        }
        m
    }

    #[test]
    fn set_origins_five_choices() {
        let m = cube();
        let close = |a: Option<[f64; 3]>, b: [f64; 3]| {
            a.is_some_and(|a| (0..3).all(|k| (a[k] - b[k]).abs() < 1e-9))
        };
        let (origin, cursor) = ([1.0, 1.0, 1.0], [7.0, -2.0, 3.0]);
        let at = |c| set_origin(&m, c, origin, cursor);
        assert!(close(at(SetOrigin::GeometryToOrigin), [-4.0, -4.0, -4.0]));
        assert!(close(at(SetOrigin::OriginToGeometry), [5.0, 5.0, 5.0]));
        assert!(close(at(SetOrigin::OriginToCursor), cursor));
        assert!(close(at(SetOrigin::OriginToSurfaceMass), [5.0, 5.0, 5.0]));
        assert!(close(at(SetOrigin::OriginToVolumeMass), [5.0, 5.0, 5.0]));
        // Open, the volume has no centre; the surface still has one.
        let mut open = cube();
        open.set_removed(0, true);
        assert_eq!(
            set_origin(&open, SetOrigin::OriginToVolumeMass, origin, cursor),
            None
        );
        assert!(set_origin(&open, SetOrigin::OriginToSurfaceMass, origin, cursor).is_some());
    }
}
