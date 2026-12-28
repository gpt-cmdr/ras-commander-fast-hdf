#![cfg(feature = "hdf")]
//! HDF5 external links (link type 64) are followed, as h5py follows them:
//! relative file names resolve against the directory of the file that holds
//! the link, absolute names are used as stored, and chained links resolve
//! transitively. A missing target file is `FileNotFound`, a missing target
//! object is `NotFound`, and a link cycle is `Unsupported` rather than a
//! hang. Fixture: `generate_external_links_fixture.py`.
use ras_commander_fast_hdf::{ErrorKind, hdf::ReadOnlyHdfSession};
use std::path::{Path, PathBuf};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/external_links")
        .join(name)
}

const MESH: &str = "Geometry/2D Flow Areas/Mesh1";
const ELEV: &str = "Geometry/2D Flow Areas/Mesh1/Cells Minimum Elevation";

fn assert_same_geometry(linked: &ReadOnlyHdfSession, embedded: &ReadOnlyHdfSession) {
    for path in [
        "Geometry/2D Flow Areas/Mesh1/Cells Center Coordinate",
        ELEV,
        "Geometry/2D Flow Areas/Mesh1/Cells FacePoint Indexes",
        "Geometry/2D Flow Areas/Mesh1/FacePoints Coordinate",
        "Results/Maximum Water Surface",
    ] {
        assert_eq!(
            linked.read_numeric(path, None).unwrap(),
            embedded.read_numeric(path, None).unwrap(),
            "{path}"
        );
        assert_eq!(
            linked.numeric_capability(path).unwrap().shape,
            embedded.numeric_capability(path).unwrap().shape,
            "{path}"
        );
    }
    assert_eq!(
        linked.read_strings("Geometry/Labels").unwrap(),
        embedded.read_strings("Geometry/Labels").unwrap()
    );
    assert_eq!(
        linked.dataset_attributes(ELEV).unwrap(),
        embedded.dataset_attributes(ELEV).unwrap()
    );
    assert_eq!(
        linked.group_attributes("Geometry").unwrap(),
        embedded.group_attributes("Geometry").unwrap()
    );
    let root = linked.group_members("/").unwrap();
    assert!(root.groups.iter().any(|n| n == "Geometry"), "{root:?}");
    let mesh = linked.group_members(MESH).unwrap();
    assert_eq!(mesh.datasets.len(), 4, "{mesh:?}");
    let typed = linked.typed_dataset_attributes(ELEV, 1 << 20).unwrap();
    assert!(typed.is_supported());
    assert_eq!(typed.value().unwrap()[0].name, "Units");
}

#[test]
fn external_geometry_reads_identically_to_embedded() {
    let embedded = ReadOnlyHdfSession::open(fixture("embedded.h5")).unwrap();
    for name in [
        "linked_relative.h5",
        "linked_subdir.h5",
        "shared/linked_up.h5",
        "linked_chain.h5",
    ] {
        let linked = ReadOnlyHdfSession::open(fixture(name)).unwrap();
        assert_same_geometry(&linked, &embedded);
    }
}

#[test]
fn external_link_to_a_dataset_reads_the_target_dataset() {
    let linked = ReadOnlyHdfSession::open(fixture("linked_dataset.h5")).unwrap();
    let embedded = ReadOnlyHdfSession::open(fixture("embedded.h5")).unwrap();
    assert_eq!(
        linked.read_numeric("ext_elev", None).unwrap(),
        embedded.read_numeric(ELEV, None).unwrap()
    );
    assert_eq!(
        linked.dataset_attributes("ext_elev").unwrap(),
        embedded.dataset_attributes(ELEV).unwrap()
    );
}

#[test]
fn missing_external_file_is_file_not_found_not_absent() {
    let s = ReadOnlyHdfSession::open(fixture("linked_missing_file.h5")).unwrap();
    // Local data still reads; only the external branch fails.
    assert!(
        s.read_numeric("Results/Maximum Water Surface", None)
            .is_ok()
    );
    let err = s.read_numeric(ELEV, None).unwrap_err();
    assert_eq!(err.kind, ErrorKind::FileNotFound, "{err:?}");
    assert!(err.message.contains("absent_geometry.h5"), "{err:?}");
    let err = s.group_members("/").unwrap_err();
    assert_eq!(err.kind, ErrorKind::FileNotFound, "{err:?}");
    let err = s.typed_dataset_attributes(ELEV, 1 << 20).unwrap_err();
    assert_eq!(err.kind, ErrorKind::FileNotFound, "{err:?}");
}

#[test]
fn missing_external_object_is_not_found() {
    let s = ReadOnlyHdfSession::open(fixture("linked_missing_obj.h5")).unwrap();
    let err = s.read_numeric(ELEV, None).unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound, "{err:?}");
}

#[test]
fn external_link_cycle_is_refused_not_followed_forever() {
    let s = ReadOnlyHdfSession::open(fixture("cycle_a.h5")).unwrap();
    let err = s.read_numeric(ELEV, None).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Unsupported, "{err:?}");
}

#[test]
fn in_memory_sessions_refuse_external_links() {
    let bytes = std::fs::read(fixture("linked_relative.h5")).unwrap();
    let s = ReadOnlyHdfSession::from_bytes(bytes, PathBuf::from("linked_relative.h5"), 1, true)
        .unwrap();
    assert!(
        s.read_numeric("Results/Maximum Water Surface", None)
            .is_ok()
    );
    let err = s.read_numeric(ELEV, None).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Unsupported, "{err:?}");
}
