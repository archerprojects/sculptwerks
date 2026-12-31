//! SculptWerks — suite file tests | v0.0.1 | Friday 13 November 2026
//!
//! A real SketchSmith file (a 10 mm cube saved by SketchSmith 1.0.0) is
//! known as SketchSmith's, and its viewer layer imports as a mesh at true
//! size.

use std::path::Path;

use werks_io::owner::{Owner, owner};

fn fixture() -> &'static Path {
    Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/sketchsmith_cube_10mm.glb"
    ))
}

#[test]
fn a_sketchsmith_file_is_known_as_sketchsmiths() {
    assert_eq!(owner(fixture()).unwrap(), Owner::SketchSmith);
}

#[test]
fn a_sketchsmith_file_imports_at_true_size() {
    let opened = werks_io::gltf::read_gltf(fixture()).unwrap();
    let (lo, hi) = opened.mesh.bounds().unwrap();
    for k in 0..3 {
        assert!((hi[k] - lo[k] - 10.0).abs() < 1e-3, "{lo:?} {hi:?}");
    }
    assert!(opened.mesh.face_count() >= 12);
    assert!(werks_io::native::read_native(&std::fs::read(fixture()).unwrap()).is_err());
}
