//! Tile orchestration over the pinned freestiler kernels, with the integer-grid
//! ring repair (`tile_repair`) applied to each encoded MVT tile before it is
//! compressed and spooled.
//!
//! The loop mirrors `freestiler_core::engine::generate_tiles` for the one
//! configuration this exporter uses (MVT, no simplification, dropping,
//! clustering or coalescing): the same zoom and layer filtering, tile
//! assignment, tile_id-ordered chunks, clipping, Morton feature order,
//! encoder, layer metadata and archive writer. With repair disabled the
//! archive is byte-identical to `generate_pmtiles` (pinned by a test), so the
//! only output change is the repair of tile rings that quantization left
//! non-simple.
use crate::freestiler_core::{
    clip,
    engine::compute_all_bounds,
    mvt,
    pmtiles_writer::{self, LayerMeta, TileFormat, TileSpool},
    tiler::{self, Feature, Geometry, LayerData, TileCoord},
};
use pmtiles2::util::tile_id;
use rayon::prelude::*;
use std::collections::HashSet;

/// A tile coordinate with its gzip-compressed MVT bytes.
type EncodedTile = (TileCoord, Vec<u8>);

pub(crate) fn write(
    layers: &[LayerData],
    output: &str,
    min_zoom: u8,
    max_zoom: u8,
) -> Result<(), String> {
    write_tiles(layers, output, min_zoom, max_zoom, true)
}

pub(crate) fn write_tiles(
    layers: &[LayerData],
    output: &str,
    min_zoom: u8,
    max_zoom: u8,
    repair: bool,
) -> Result<(), String> {
    let mut spool = TileSpool::new()?;
    for zoom in min_zoom..=max_zoom {
        let active: Vec<_> = layers
            .iter()
            .filter(|layer| layer.min_zoom <= zoom && zoom <= layer.max_zoom)
            .map(|layer| {
                let map =
                    tiler::assign_features_to_tiles_with_geoms(&layer.features, None, None, zoom);
                (layer, map)
            })
            .collect();
        let mut coords: Vec<TileCoord> = active
            .iter()
            .flat_map(|(_, map)| map.keys().copied())
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        coords.sort_by_key(|c| tile_id(c.z, u64::from(c.x), u64::from(c.y)));
        let chunk_size = rayon::current_num_threads().saturating_mul(4).max(16);
        for chunk in coords.chunks(chunk_size) {
            let tiles: Vec<Result<Option<EncodedTile>, String>> = chunk
                .par_iter()
                .map(|&coord| {
                    let bounds = tiler::tile_bounds(&coord);
                    let mut tile_layers: Vec<(&LayerData, Vec<Feature>)> = Vec::new();
                    for (layer, map) in &active {
                        let Some(indices) = map.get(&coord) else {
                            continue;
                        };
                        let mut features: Vec<Feature> = indices
                            .iter()
                            .filter_map(|&i| {
                                let f = &layer.features[i];
                                clip::clip_geometry_to_tile(&f.geometry, &coord).map(|geometry| {
                                    Feature {
                                        id: f.id,
                                        geometry,
                                        properties: f.properties.clone(),
                                    }
                                })
                            })
                            .collect();
                        if features.len() > 1 {
                            let (w, e) = (bounds.min().x, bounds.max().x);
                            let (s, n) = (bounds.min().y, bounds.max().y);
                            features.sort_by(|a, b| {
                                let ka = tiler::tile_morton_key(&a.geometry, w, e, s, n);
                                let kb = tiler::tile_morton_key(&b.geometry, w, e, s, n);
                                ka.cmp(&kb).then(a.id.cmp(&b.id))
                            });
                        }
                        if !features.is_empty() {
                            tile_layers.push((layer, features));
                        }
                    }
                    if tile_layers.is_empty() {
                        return Ok(None);
                    }
                    let refs: Vec<(&str, &[String], &[Feature])> = tile_layers
                        .iter()
                        .map(|(l, f)| (l.name.as_str(), l.prop_names.as_slice(), f.as_slice()))
                        .collect();
                    let encoded = mvt::encode_tile_multilayer(&coord, &refs);
                    if encoded.is_empty() {
                        return Ok(None);
                    }
                    let encoded = if repair {
                        crate::python::tile_repair::repair(encoded)
                            .map_err(|e| format!("tile {}/{}/{}: {e}", coord.z, coord.x, coord.y))?
                    } else {
                        encoded
                    };
                    Ok(Some((coord, pmtiles_writer::gzip_compress(&encoded)?)))
                })
                .collect();
            for tile in tiles {
                if let Some((coord, bytes)) = tile? {
                    spool.write_compressed_tile(coord, &bytes)?;
                }
            }
        }
    }
    let metadata: Vec<LayerMeta> = layers
        .iter()
        .map(|l| LayerMeta {
            name: l.name.clone(),
            property_names: l.prop_names.clone(),
            property_types: l.prop_types.clone(),
            min_zoom: l.min_zoom,
            max_zoom: l.max_zoom,
            geometry_type: l.features.first().map(|f| {
                match &f.geometry {
                    Geometry::Point(_) | Geometry::MultiPoint(_) => "Point",
                    Geometry::LineString(_) | Geometry::MultiLineString(_) => "Line",
                    Geometry::Polygon(_) | Geometry::MultiPolygon(_) => "Polygon",
                }
                .to_string()
            }),
        })
        .collect();
    pmtiles_writer::write_pmtiles_from_spool(
        output,
        &mut spool,
        TileFormat::Mvt,
        &metadata,
        min_zoom,
        max_zoom,
        compute_all_bounds(layers),
    )
}
