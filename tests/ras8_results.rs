#![cfg(all(feature = "mesh", feature = "results"))]

use ras_commander_fast_hdf::{
    hdf::{families::ReadFamily, stored::StoredValues, ReadOnlyHdfSession, DEFAULT_MAX_BYTES},
    results::ReductionRequest,
    ErrorKind, UnsupportedCode,
};
use std::path::{Path, PathBuf};

const BARRELS: &str = "Geometry/Culverts/Barrels/Attributes";
const AREAS: &str = "Geometry/2D Flow Areas/Attributes";
const VELOCITY: &str = "Results/Output Blocks/Base Output/2D Flow Areas/Mesh/Face Velocity";

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ras8/result.h5")
}

#[test]
fn stored_tables_retain_the_compound_layout_and_bytes() {
    let session = ReadOnlyHdfSession::open(fixture()).unwrap();
    let inventory = session
        .read_family_inventory(ReadFamily::Ras8Results, DEFAULT_MAX_BYTES)
        .unwrap();
    assert!(inventory.capability.is_supported());
    assert_eq!(
        inventory
            .datasets
            .iter()
            .map(|d| d.stored.path.as_str())
            .collect::<Vec<_>>(),
        [AREAS, BARRELS]
    );
    let StoredValues::Compound(compound) = session
        .read_family_dataset(
            ReadFamily::Ras8Results,
            BARRELS,
            None,
            DEFAULT_MAX_BYTES,
            DEFAULT_MAX_BYTES,
        )
        .unwrap()
    else {
        panic!("expected stored compound");
    };
    assert_eq!(compound.table.shape, [2]);
    assert_eq!(
        compound
            .table
            .columns
            .iter()
            .map(|m| (m.name.as_str(), m.byte_offset))
            .collect::<Vec<_>>(),
        [
            ("Name", 0),
            ("Barrel Properties", 22),
            ("Upstream Invert", 43),
            ("Upstream Opening", 51),
            ("Downstream Invert", 78),
            ("Downstream Opening", 86),
        ]
    );
    assert_eq!(compound.raw_bytes.len(), 2 * 113);
    assert_eq!(&compound.raw_bytes[113 + 51..113 + 61], b"Up\0discard");

    let error = session
        .read_family_dataset(
            ReadFamily::Ras8Results,
            BARRELS,
            None,
            DEFAULT_MAX_BYTES,
            225,
        )
        .unwrap_err();
    assert_eq!(error.code, Some(UnsupportedCode::ResourceLimit));
}

#[test]
fn schema_marker_is_required_for_both_routes() {
    let mut bytes = std::fs::read(fixture()).unwrap();
    let offset = bytes
        .windows(14)
        .position(|s| s == b"0.1.0.5048-dev")
        .unwrap();
    bytes[offset + 6] = b'2';
    let session = ReadOnlyHdfSession::from_bytes(bytes, "different-build.h5", 1, false).unwrap();
    let inventory = session
        .read_family_inventory(ReadFamily::Ras8Results, DEFAULT_MAX_BYTES)
        .unwrap();
    assert!(inventory.datasets.is_empty());
    assert_eq!(inventory.capability.code(), Some(UnsupportedCode::Schema));
    assert_eq!(
        session
            .read_ras8_face_lines("Mesh", DEFAULT_MAX_BYTES)
            .unwrap_err()
            .code,
        Some(UnsupportedCode::Schema)
    );
}

#[test]
fn face_lines_keep_row_order_endpoints_and_interior_vertices() {
    let session = ReadOnlyHdfSession::open(fixture()).unwrap();
    let lines = session.read_ras8_face_lines("Mesh", 232).unwrap();
    assert_eq!(lines.face_ids, [0, 1, 2, 3]);
    assert_eq!(lines.offsets, [0, 2, 6, 8, 10]);
    assert_eq!(lines.coordinates[0][0].to_bits(), (-0.0f64).to_bits());
    assert_eq!(
        lines.coordinates,
        [
            [-0.0, 0.0],
            [1.0, 0.0],
            [1.0, 0.0],
            [1.1, 0.3],
            [1.2, 0.8],
            [1.0, 1.0],
            [1.0, 1.0],
            [2.0, 1.0],
            [2.0, 1.0],
            [1.0, 0.0],
        ]
    );
    assert_eq!(
        session.read_ras8_face_lines("Mesh", 231).unwrap_err().code,
        Some(UnsupportedCode::ResourceLimit)
    );
    assert_eq!(
        session
            .read_ras8_face_lines("Mesh/Other", DEFAULT_MAX_BYTES)
            .unwrap_err()
            .kind,
        ErrorKind::InvalidRequest
    );
}

#[test]
fn magnitude_keeps_first_ties_and_excludes_nonfinite_values() {
    let session = ReadOnlyHdfSession::open(fixture()).unwrap();
    let request = ReductionRequest::new()
        .with_threshold(Some(3.0))
        .with_max_block_bytes(16);
    let signed = session.reduce_temporal(VELOCITY, request.clone()).unwrap();
    assert_eq!(signed.values.peak_index, [1, -1, 0, 2]);
    let absolute = session
        .reduce_temporal(VELOCITY, request.with_magnitude(true))
        .unwrap();
    assert_eq!((absolute.block_rows, absolute.blocks), (1, 4));
    let reduction = absolute.values;
    assert_eq!(reduction.maximum[0], 3.0);
    assert!(reduction.maximum[1].is_nan());
    assert_eq!(reduction.maximum[2].to_bits(), 0);
    assert_eq!(reduction.maximum[3], 4.0);
    assert_eq!(reduction.peak_index, [0, -1, 0, 1]);
    assert_eq!(reduction.finite_count, [4, 0, 3, 4]);
    assert_eq!(reduction.exceed_count.unwrap(), [2, 0, 0, 2]);
    assert_eq!(reduction.first_exceed_index.unwrap(), [0, -1, -1, 1]);
}
