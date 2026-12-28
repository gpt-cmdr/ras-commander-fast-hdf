#![cfg(feature = "hdf")]
//! `fast-unsteady-campaign-pack/v1` files: storm metadata and the
//! `[N_storms, N_cells]` float32 matrices read the same whether the shared
//! geometry is embedded or reached through an external link, and a file
//! without the pack schema reports `Unavailable`. Fixture:
//! `generate_external_links_fixture.py`.
use ras_commander_fast_hdf::{
    ErrorKind, UnsupportedCode,
    hdf::{DEFAULT_MAX_BYTES, NumericValues, ReadOnlyHdfSession},
};
use std::path::{Path, PathBuf};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/external_links")
        .join(name)
}

#[test]
fn campaign_pack_info_and_matrices_match_between_embedded_and_external() {
    let embedded = ReadOnlyHdfSession::open(fixture("campaign_emb.h5")).unwrap();
    let external = ReadOnlyHdfSession::open(fixture("campaign_ext.h5")).unwrap();

    let emb = embedded.campaign_pack_info(DEFAULT_MAX_BYTES).unwrap();
    let ext = external.campaign_pack_info(DEFAULT_MAX_BYTES).unwrap();
    assert!(emb.is_supported() && ext.is_supported());
    let (emb, ext) = (emb.value().unwrap(), ext.value().unwrap());
    assert_eq!(emb.schema, "fast-unsteady-campaign-pack/v1");
    assert_eq!(emb.storm_count, 3);
    assert_eq!(ext.storm_count, 3);
    assert_eq!(emb.producer.as_deref(), Some("fixture"));
    assert_eq!(emb.geometry_mode.as_deref(), Some("minimal-embedded"));
    assert_eq!(ext.geometry_mode.as_deref(), Some("external-link"));
    assert_eq!(
        ext.shared_geometry_path.as_deref(),
        Some("geometry_target.h5")
    );
    assert_eq!(emb.areas.len(), 1);
    assert_eq!(emb.areas[0].name, "Mesh1");
    assert_eq!(emb.areas[0].n_cells, 5);
    assert_eq!(ext.areas, emb.areas);
    assert_eq!(emb.storms.len(), 3);
    assert_eq!(emb.storms[1].storm_index, 1);
    assert_eq!(emb.storms[1].plan, "storm-1.hdf");
    assert_eq!(emb.storms[2].exit_code, 1);
    assert_eq!(ext.storms, emb.storms);

    for variable in [
        "Maximum Water Surface",
        "Maximum Water Surface Time",
        "Maximum Depth",
    ] {
        assert_eq!(
            external
                .read_campaign_matrix("Mesh1", variable, DEFAULT_MAX_BYTES)
                .unwrap(),
            embedded
                .read_campaign_matrix("Mesh1", variable, DEFAULT_MAX_BYTES)
                .unwrap(),
            "{variable}"
        );
    }
    let wse = external
        .read_campaign_max_wse("Mesh1", DEFAULT_MAX_BYTES)
        .unwrap();
    assert_eq!(wse.shape, vec![3, 5]);
    let NumericValues::F32(values) = wse.values else {
        panic!("campaign matrix is not f32");
    };
    // Row 0 is the base envelope; each later storm adds its row index.
    assert_eq!(&values[..5], &[110.0, 111.0, 112.5, 113.0, 114.25]);
    assert_eq!(values[5], 111.0);
    assert_eq!(values[14], 116.25);

    // The external pack's geometry comes through the link, identically.
    assert_eq!(
        external
            .read_numeric("Geometry/2D Flow Areas/Mesh1/Cells Minimum Elevation", None)
            .unwrap(),
        embedded
            .read_numeric("Geometry/2D Flow Areas/Mesh1/Cells Minimum Elevation", None)
            .unwrap()
    );
}

#[test]
fn a_file_without_the_pack_schema_is_unavailable() {
    let s = ReadOnlyHdfSession::open(fixture("embedded.h5")).unwrap();
    let info = s.campaign_pack_info(DEFAULT_MAX_BYTES).unwrap();
    assert!(info.is_unavailable());
    let err = s
        .read_campaign_matrix("bad/area", "Maximum Water Surface", DEFAULT_MAX_BYTES)
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidRequest);
}

/// The largest thing `campaign_pack_info` reads decides whether it fits.
#[test]
fn every_consulted_payload_counts_towards_max_bytes() {
    for name in ["campaign_emb.h5", "campaign_ext.h5"] {
        let s = ReadOnlyHdfSession::open(fixture(name)).unwrap();
        let bytes = |path: &str| -> usize {
            let attrs = s.typed_group_attributes(path).unwrap();
            attrs.iter().map(|a| a.raw_bytes.len()).sum()
        };
        let fits = |max_bytes| {
            let info = s.campaign_pack_info(max_bytes).unwrap();
            if !info.is_supported() {
                assert_eq!(
                    info.capability().code(),
                    Some(UnsupportedCode::ResourceLimit),
                    "{name}"
                );
            }
            info.is_supported()
        };
        // Three float64 or `S22` values; the string column is the larger one.
        let plan = 3 * 22;
        let largest = bytes("/").max(bytes("Campaign")).max(plan);
        assert!(fits(largest), "{name}: {largest}");
        assert!(!fits(largest - 1), "{name}: {largest}");
        assert!(!fits(0), "{name}");
    }
}
