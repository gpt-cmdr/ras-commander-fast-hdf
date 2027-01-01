# Changelog

## Unreleased

- The extension module in the Windows wheel is signed by CLB Engineering
  Corporation.
- **HDF5 external links are followed.** A session opened by path now resolves
  external links (link type 64) as h5py does: a relative stored file name
  resolves against the directory of the file that holds the link, an absolute
  name is used as stored, and chained links resolve transitively (at most 8
  file hops; the reader's cycle and expansion limits also apply). Each target
  file opens once per session and inherits the session's chunk-cache and read
  limits and decode budget. This reads shared-geometry result files whose
  `Geometry` group lives in a separate file. Behavior changes only for files
  that contain external links: they previously read as absent (`NotFound`).
  A missing target file now fails as `FileNotFound` naming the resolved path,
  a missing target object as `NotFound`, and a link cycle as `Unsupported`;
  a group listing that contains a broken external link fails the same way
  instead of omitting the child. Sessions opened from memory (`from_bytes`)
  refuse external links as `Unsupported`, since they have no directory to
  resolve against. Filter verdicts and datatype proofs for a linked dataset
  now run against the file that holds it. `API_VERSION` stays 12 and the
  engine API stays 10: no signatures change.
- **Campaign packs.** `ReadOnlyHdfSession::campaign_pack_info`,
  `read_campaign_matrix` and `read_campaign_max_wse` (and the matching
  `HdfSession` methods) read `fast-unsteady-campaign-pack/v1` files: the
  storm table and the `[N_storms, N_cells]` float32 peak-envelope matrices,
  with embedded or externally linked geometry. Additive within API 10/12.
- The crate moves to Rust Edition 2024 and declares the lint settings shared by the
  RAS Commander engines. The minimum Rust version stays 1.88, and no public signature or
  result changes.

## 0.5.3 (2026-12-26)

Moves the HDF5 reader to `hdf5-reader`/`hdf5-core` 0.13.1, makes the fluvial-pluvial boundary
geometry exact on projected coordinates, and restores the tile-ring repair in the PMTiles export.
The extension `API_VERSION` stays 12 and the engine API stays 10, so ras-commander versions that
accept 0.5.x also accept 0.5.3. Rust consumers that also use `netcdf-reader` 0.13 (terrio, for
one) now build one copy of the HDF5 reader, and no longer pull in `lru` 0.16, which
RUSTSEC-2026-0253 flags.

- Documentation: [Source provenance](docs/reference/provenance.md) now credits
  Mallory Rodrigue as the original author of the extension's numeric reads,
  mesh cell assembly, PMTiles export and tile-ring repair
  ([ras-commander#549](https://github.com/gpt-cmdr/ras-commander/pull/549)).
  It also maps each capability to its current source file.
- **PMTiles output change:** `write_pmtiles` again repairs polygon rings that MVT
  quantization leaves self-intersecting, using the integer-grid tile-ring repair
  (`src/python/tile_repair.rs`) from #549. The tile loop in
  `src/python/tile_engine.rs` mirrors freestiler's `generate_tiles` and repairs each
  encoded tile before compression; with the repair off it writes the same bytes as
  `generate_pmtiles`. Only features with a non-simple ring, or rings that cross or
  touch each other, are rebuilt; all other tiles are unchanged. Real HEC-RAS example
  exports (BaldEagleCrkMulti2D, Muncie, Davis; zooms 6-16) had 430 self-intersecting
  tile features of 3,116,007 without the repair, an MVT 2.1 section 4.3.4.4 violation,
  and none with it. Feature counts, IDs and tags are unchanged, and geometry moves by
  at most 1 tile pixel apart from removed zero-width spurs. See
  [Tile-ring repair](docs/reference/extension-contract.md#tile-ring-repair). New tests
  pin the repaired export of the eight decoded BaldEagle failures and the byte
  equivalence with freestiler when the repair is off. `API_VERSION` stays 12: the
  binding signatures are unchanged.
- **HDF5 reader 0.13.1.** The engine now depends on `hdf5-reader`/`hdf5-core` =0.13.1 (0.5.2:
  =0.12.1), so a build with `netcdf-reader` 0.13 (terrio, for one) compiles one HDF5 reader.
  - 0.13.0 changes only the reader's dependencies: `lru` 0.19, which fixes RUSTSEC-2026-0253 (a
    possible use-after-free in `LruCache::pop`; 0.12.1 used `lru` 0.16.4), and `lz4_flex` 0.14.
    Its source differs from 0.12.1 only by `map_or(true, ..)` to `is_none_or(..)` rewrites, and the
    superblock code is unchanged.
  - 0.13.1 adds robustness checks and one read fix
    ([upstream changelog](https://github.com/roteiro-gis/netcdf-rust/blob/main/CHANGELOG.md)).
    The reader now refuses, as libhdf5 does, dataspaces with a dimension larger than its
    maximum, a rank above 32, or a scalar or null dataspace with a nonzero rank (#143); datasets
    whose contiguous or compact storage is smaller than the dataspace or runs past the end of
    the file (#143); and overlapping B-tree or symbol-table nodes and group nodes over the
    entry limits of a version 0 or 1 superblock (#146). It now reads fractal-heap objects in
    direct blocks under child indirect blocks, which failed before with an unexpected end of
    data (#145), and keeps no full-dataset copy when the chunk cache is 0 (#147). The engine
    reports the new refusals as `corrupt`, like other malformed files.
  - No engine code changes. On the 156 HEC-RAS files of the release-gate corpus every read
    returns the same values, refusals and errors as 0.5.2 (323,227 calls over 40,703
    datasets). Of the crate's 336 HDF5 fixtures, two malformed synthetic files are now refused
    earlier, still as `corrupt`: in `terrain_modifications/truncated.h5`, whose contiguous
    storage runs past the end of the file (h5py cannot open it), listing the group or the
    terrain-modification family is refused instead of only reading the dataset; and in
    `malformed/r3b_attr_str_size0_dims2p40.h5`, whose root attribute declares a dimension
    larger than its maximum, every read of the file is refused, because the reader checks
    attribute dataspaces when it parses an object header. h5py still reads that file's
    `/data` and fails only on the attributes, so this refusal is wider than h5py's. HEC-RAS
    does not write either form. The same storage check changes one case in ras-commander's
    bridge suite (`test_patched_contiguous_extent_never_aborts`): a contiguous dataset patched
    to declare 16 GiB in a 1 MB file, which h5py cannot open, is now refused as `corrupt` for
    every read, where 0.5.2 refused the whole read as `resource_limit` and returned a short
    prefix. In `auto` mode the result is unchanged (h5py fallback, which refuses the file);
    that test needs updating in ras-commander. The ras-commander release-gate stages
    (`existing` to `fluvial`) are otherwise identical case by case: 32,680 of 32,681 cases. A test pins the base-address split the engine relies on since
    0.12: the reader's `Superblock::base_address` is where the superblock was found, and the
    engine reads the recorded base itself, so the bytes after a user block still open with
    numeric reads refused, and a file with a user block is still refused at open.
  - The reader's MSRV is 1.85; this crate's stays 1.88. Upstream has no `v0.13.1` tag yet; the
    crates.io packages record commit `2ba2501be5115868cfefddb82907903104f4ba61`.
- **Fluvial-pluvial geometry output change.** The fluvial-pluvial boundary kernel
  (`src/python/fluvial_geometry.rs`) now decides every orientation, collinearity and
  segment contact with the same adaptive-precision predicates as mesh ring validation
  (`src/predicates.rs`). The raw `f64` cross product it used before could round a strict turn
  to zero at State Plane or UTM coordinate magnitudes, so the two validators could disagree on
  narrow or nearly collinear cells. Ring areas are now shoelace sums at a ring-local origin with
  error-free products and differences and Neumaier compensated summation, so polygon areas,
  the area-conservation check and `removed_area_m2` no longer drift on long, high-aspect-ratio
  rings. Ring winding is taken from the exact turn at the lowest vertex (IEEE comparison, so
  `-0.0` equals `0.0`), not from the sign of the rounded area. Polygon rings and IDs are
  unchanged where the old arithmetic was already exact; reported areas can change in the last
  bits, and cells the old arithmetic misjudged as collinear or zero-area are now classified
  exactly. On the 18 distinct 2D meshes of the release-gate corpus (2.87 million cells, four
  label layouts, 1.6 million output polygons) every ring, hole and region is unchanged from
  0.5.2, 7% of polygon areas change by at most 2.4e-14 relative, and the same polygons fall
  under the minimum area. New tests compare the kernel's verdicts with mesh validation and with
  exact integer arithmetic.
- **Dependencies:** `Cargo.lock` moves `serde_json` from 1.0.154 to 1.0.157, outside the
  ranges of RUSTSEC-2026-0649, RUSTSEC-2026-0650 and RUSTSEC-2026-0659. The export writers
  compile it into the wheel, though nothing here uses the affected APIs.

## 0.5.2 (2026-12-07)

Adds native reads for HEC-RAS 2025 result tables and face lines, plus
magnitude reductions for signed time series. The extension `API_VERSION`
stays 12 and the engine API stays 10. ras-commander versions that accept
0.5.x also accept 0.5.2.

- Read fixed-width compound tables from HEC-RAS 2025 beta build 0.1.0.5048
  through the `ras8_results` stored family. This includes culvert barrels,
  2D flow area attributes, and the other qualified boundary, geometry and log tables.
- Add `HdfSession.read_ras8_face_lines` to assemble face lines from stored node
  coordinates and interior points in face order.
- Add the keyword-only `magnitude=True` option to `temporal_reduce` for signed
  series such as face velocity. The extension API remains 12. Existing calls
  keep the same behavior and return shape.

## 0.5.1 (2026-11-24)

A build-only release for Rust consumers of the `arrow` feature. The code is unchanged: the
extension `API_VERSION` stays 12 and the engine API stays 10, so ras-commander versions that
accept 0.5.0 accept 0.5.1.

- The `arrow` feature accepts Arrow 58, 59 and 60 (`arrow-array`, `arrow-schema` and
  `arrow-buffer` `>=58, <61`; 0.5.0 required exactly `=59.0.0`). Its record batches are the
  consumer's own Arrow types, so a consumer on Arrow 58 (terrio upstream) or 60 can link the engine
  with one Arrow major in its tree. Cargo does not unify majors by itself: a fresh resolution adds
  Arrow 60 beside the consumer's 58, so the consumer aligns its lockfile once with
  `cargo update -p arrow-array@60.2.0 -p arrow-schema@60.2.0 -p arrow-buffer@60.2.0 -p arrow-data@60.2.0`
  (the second major's versions from `cargo tree -d`), and `cargo tree -d` then shows one
  `arrow-array`. The code is unchanged; its tests pass on every major in the range, and CI tests the
  `arrow` feature at both ends. The `exports-*` writers stay on exactly Arrow 59, the major
  geoparquet 0.9 and geopackage 0.10 are built on, and need the in-memory crates on 59 too. The
  committed `Cargo.lock` holds them there, and the wheels and the sdist build from it. `Cargo.lock`
  and the wheels are unchanged.

## 0.5.0 (2026-11-09)

HEC-RAS 5.0.x and 6.1 plan files read natively in more places: 2D summaries that store no
`Location`, and mesh inventories from the legacy `Names` dataset. The extension `API_VERSION` is
12 (0.4.0: 11); the engine API stays 10. No function, signature or Cargo feature is removed or
renamed. ras-commander 0.114.0 and later accept `API_VERSION` 11 and 12; releases up to 0.116 pin
`ras-commander-fast-hdf<0.4` and stay on 0.3.x until a release widens the pin.

- Qualify 2D summary arrays that store no `Location` (HEC-RAS 5.0.x face summaries, every
  HEC-RAS 6.1 summary, `Cell Last Iteration`/`Cell Maximum Iteration`) by ras-commander's name
  rule, proven by their width: `Face` in the name selects faces, otherwise cells, and the width
  must equal that domain's stored count and differ from the other domain's
  (`DomainRule::SummaryShapeAndName`, `summary_shape_and_name`). Only a value array `[n]` or a
  value/time pair `[2, n]` whose row 1 is labelled `Time` in days (`Rows`/`Rows Variables`/`Row
  Variables` with `Units`, or the 5.0 `Row 0:  <quantity>` / `Row 1:  Time` = `Days` pair)
  qualifies. Equal cell and face counts, a width the name contradicts, an unlabelled row 1 and
  other shapes (iteration lookups, starting differences) stay refused, with the reason. Values
  stay literal; the Arrow summary layers equal ras-commander's h5py
  `get_mesh_summary_output(include_geometry=False)` on every qualified variable of the corpus
  (see [mesh-results.md](docs/reference/mesh-results.md)). A summary with a stored `Location`,
  and the labelled water-surface rules, are unchanged. Additive within the extension API.
- Read HEC-RAS 5.0.x mesh inventories from the legacy `Names` dataset when
  `Attributes` is absent. Preserve stored row order and inventory provenance;
  remove the legacy name field's trailing blank padding.
- Qualify physical cells from contiguous cell-face ranges containing polygon
  cells followed by one-face boundary ghosts. Ambiguous boundaries and damaged
  ranges refuse the read. `Cell Maximum Index` and result widths are not used.
  Modern `Attributes` metadata continues to take precedence.
- Python extension `API_VERSION` is 12. Pair this build with the matching
  ras-commander adapter for legacy ghost filtering; older adapters fall back
  to h5py in automatic mode.

## 0.4.0 (2026-11-05)

The HDF5 reader is now `hdf5-reader`/`hdf5-core` 0.12.1 (from 0.10.1), so a build with
`netcdf-reader` 0.12 compiles one HDF5 reader. No reader type is in the public API, but error kinds
and the timing of some refusals change. The extension `API_VERSION` stays 11 and the engine API
stays 10. ras-commander's releases pin `ras-commander-fast-hdf>=0.3.0,<0.4` and so stay on 0.3.x
until a release widens the pin. What this changes for callers:

- **Files with a user block are refused at open** (`Unsupported`, code `encoding`). The reader can
  now read past the block, but no read has been compared with h5py. Before, such a file opened and
  its reads failed with the same kind and code. The bytes after a user block behave as before: the
  file type reads and numeric data is refused, because the engine reads the recorded base itself.
- **A zero-width datatype now fails with `Corrupt` when the reader parses it.** On an attribute,
  that fails the object's attributes as a whole, so other attributes on that object are no longer
  returned next to it. On a dataset, it fails at open. Other corrupt attributes are still reported
  one at a time. Zero-size time, opaque, compound and reference types and zero array dimensions
  are refused the same way, and datatype sizes over 255 bytes are no longer truncated.
- **SZIP datasets stay refused** (`Unsupported`, code `encoding`) in any filter position. The reader
  now decodes SZIP, but no read has been compared with h5py. SZIP in a filtered fractal heap (dense
  attribute or link storage) is not covered; HEC-RAS does not write such heaps.
- **Object headers over 64 MiB are refused** (`Unsupported`, code `resource_limit`), a new default
  limit in the reader that the engine does not change.
- **Missing variable-length heap objects fail dataset string reads** instead of returning empty
  strings. Attribute reads still report no value for them.
- **Deep dense groups and old enums read differently.** The reader now parses v2 B-trees with nested
  internal nodes, so dense links or attributes it could misparse enumerate differently, and it reads
  enum member names in datatype message versions 1 and 2 correctly (truncated padding is `Corrupt`).
- **Memory and speed.** The reader caches global heap collections (up to about 64 MiB more per open
  session) and shares dataset metadata between hard-link aliases, so repeated reads are faster.

## 0.3.0 (2026-10-31)

Breaking for one Python function: `export_geoparquet_ipc_files` is removed (the GeoParquet
archive profile moved to terrio). Everything else is additive. The extension `API_VERSION`
stays 11 and the engine API stays 10. ras-commander never called the removed binding, but
its releases pin `ras-commander-fast-hdf>=0.2.4,<0.3` and so stay on 0.2.x until a release
widens the pin. Cargo users on `^0.2` are not moved to 0.3.0 automatically.

Release wheels now include the `python-arrow` feature (`arrow_layer`, `layer_catalog`,
`ArrowLayer`) in addition to the export features, and the land-cover/precipitation bindings
(`FinalManningsModel`, `PrecipitationSteps`, `precipitation_grid_info`).

- **Removed** the GeoParquet archive profile: the `export_geoparquet_ipc_files` Python
  function and the Rust `exports::geoparquet` module (`export_layers`, `export_ipc`,
  `Options`, `hilbert_index`...). terrio owns file formats, and its
  `terrio::geoparquet::write_arrow_layers` / `terrio.write_geoparquet_layers(...,
  profile="archive")` is now the one implementation; on ras2cng's Bald Eagle p07 archive
  it writes the same rows, order, schema, row groups and `geo` metadata. ras2cng (its only
  consumer) moved to it. The plain `export_ipc_file(..., "parquet")` writer is unchanged.
  `API_VERSION` stays 11 (ras-commander does not use the removed binding).

- Canonical layer catalog and Arrow layers (features `arrow`, `python-arrow`). The engine
  returns `mesh_cells`, `mesh_faces`, `mesh_perimeters` (alias `mesh_areas`) and each
  stored 2D summary variable as Arrow record batches with WKB geometry. Python receives
  them through the Arrow PyCapsule stream interface (`arrow_layer`, `layer_catalog`),
  with no IPC files. The layers equal ras2cng's Python pipeline on 22 files from four
  HEC-RAS models: rows, order, types, values and WKB. Layouts ras-commander would read
  differently are refused. See `docs/reference/arrow-layers.md`. The `exports-*` writers
  are frozen; terrio will own file formats.
- Every catalog layer is Arrow now (feature `arrow`): `mesh_cell_points` (physical cell
  centres) and the stored feature layers `bc_lines`, `breaklines`, `refinement_regions`,
  `reference_lines`, `reference_points`, `mannings_n_regions`, `cross_sections`,
  `river_centerlines`, `river_bank_lines`, `river_edge_lines`, `river_flow_paths`,
  `structures`, `storage_areas`, `river_junctions`, `pump_stations`, `pipe_conduits` and
  `pipe_nodes`
  (`ReadOnlyHdfSession::feature_layer`). Each has `source_row`, every stored `Attributes`
  column under its stored name and `geometry`; multi-part lines are MultiLineStrings,
  multi-part polygons are refused. `read_layer` reads any layer by canonical name or alias.
- `FIELD_ALIASES` / `field_aliases()`: per-consumer column names (ras2cng `bc_line_id`,
  `bl_id`, `region_id`, `river_id`, breakline and storage-area snake_case names; terrio
  `is_ghost`). ras2cng's `river_reaches` is an alias of `river_centerlines`.
- `LayerOptions::summary_geometry` (Python `arrow_layer(..., geometry=True)`): summary
  layers carry the cell polygon or face line of each row, read from the same file.
- `layer_catalog()` returns `{"layers": [...], "field_aliases": [...]}`.
- Consumer naming rules in the catalog (`NamingRule`, `naming_rule`,
  `consumer_field_name`, `ArrowLayer::with_consumer_names`): terrio's snake_case field
  names come from the catalog, as ras2cng's aliases do. terrio aliases `is_ghost_cell` to
  `is_ghost` on `mesh_cell_points` too.
- `LayerOptions::include_ghost_cells` keeps ghost cells in `mesh_cell_points` with
  `is_ghost_cell`; `LayerOptions::summary_time_days` adds the stored Time row
  (`<slug>_time_days`) to timed summary layers; `ArrowLayer::omitted` reports the cells left
  out of `mesh_cells`. Defaults are unchanged.
- Final n Values raster (`FinalManningsModel`) and gridded precipitation rasters (`PrecipitationSteps`, `precipitation_grid_info`): additive, `API_VERSION` stays 11. Identical to RAS Mapper 7.0.1 and to ras2cng on the models listed in [the reference page](docs/reference/land-cover-precipitation.md).

## 0.2.5 (2026-10-30)

Robustness and coverage release. The engine API stays 10 (additions only) and the Python
extension `API_VERSION` stays 11, so ras-commander's `>=0.2.4,<0.3` pin and every Cargo
`^0.2` user accept it. Two defaults change behaviour: every dataset read now draws on a
process-wide 4 GiB in-flight decode budget (below), and release wheels no longer ship the
private panic test hooks.

What can now fail or wait that did not in 0.2.4 (all refusals are `ErrorKind::Unsupported`
with code `resource_limit`, in Python `UnsupportedError` with `engine_code ==
"resource_limit"`; ras-commander's `auto` mode falls back to h5py, `native` and `required`
raise):

- A single read whose estimate (values plus two chunk buffers per decoding worker) exceeds
  4 GiB is refused at once. With the default 2 GiB per-call budget this needs very large
  chunks on many workers; with an explicit `max_bytes` above 4 GiB on the `*_bounded`
  reads it is the expected result. Raise `RAS_FAST_HDF_DECODE_BUDGET_BYTES` or give the
  session its own budget (`set_decode_budget`) for such reads.
- A read on a caller's thread waits while other reads hold the budget, for at most 30 s
  (`RAS_FAST_HDF_DECODE_BUDGET_WAIT_MS`), and is then refused. A read on a session's
  parallel worker threads does not wait; it is refused at once when the budget is full.
  Before, these reads allocated regardless.
- An invalid `RAS_FAST_HDF_DECODE_BUDGET_*` value makes session opening fail with
  `InvalidRequest` (`ValueError`); unset, nothing changes.
- A `Variable Name` attribute larger than the unit-evidence budget (64 MiB by default)
  refuses the unit evidence instead of returning units without a quantity name. No
  HEC-RAS file is affected at the default.
- `_panic_for_test` (module and `HdfSession`) is absent from release wheels
  (`AttributeError`); it was a private test hook.

The final release gate on 4013987 (ras-commander main 29a2085ef: the routed native-vs-h5py
stages and the full test suite in h5py, `auto` and `required` modes) passed all 11 stages
with 0 failures, 0 errors and no routed case different, so no gated HEC-RAS read hits the
budget at its defaults.

Changes:

- Release wheels no longer contain the panic-injection test hooks
  (`_panic_for_test` on the module and on `HdfSession`). They are built only
  with the new `test-hooks` Cargo feature, which CI test builds enable; the CI
  wheel smoke test checks that release-feature wheels do not have them.
  ras-commander's panic-containment tests skip when the hooks are absent.
  `API_VERSION` stays 11: no binding ras-commander uses outside its tests
  changed.
- A contained Rust panic no longer prints Rust's default panic message to
  stderr. The extension installs a quiet panic hook when it is imported; the
  Python exception (`NativePanicError`, or ras-commander's `FastHdfPanicError`)
  still carries the message. Set `RUST_BACKTRACE` (not `0`) to get the default
  message and a backtrace on stderr.
- 1D summaries whose two axes have the same length (for example `Summary Output/Storage
  Areas/Maximum Water Surface (2, 2)` in a plan with exactly two storage areas) now take
  the element axis from stored `Row N:  name` (or `RowN`) attributes when these label
  exactly rows `0..len-1`. Before, only `Variable_Unit`/`Variables` declarations broke
  the tie and these variables were `Unsupported(identity_layout)`. Proven on HEC-RAS
  7.0.1 Beaver_LS_SAConn p01 (corpus `hec701r/Beaver_LS_SAConn.p01`): identical to h5py;
  no other summary variable in the 147-file corpus changes capability. Behaviour change
  within API 11.
- Budgeted unit reads (Rust, additive within API 10): `dataset_units_bounded`,
  `dataset_units_attribute_bounded` and `unit_system_evidence_bounded` take `max_bytes`,
  the largest stored attribute payload consulted, like `result_units`. The unbudgeted
  calls keep `DEFAULT_MAX_BYTES` and their results. The Python `dataset_unit_evidence`
  takes an optional `max_bytes` (default 64 MiB, unchanged). A `Variable Name` attribute
  over budget now refuses the unit evidence (`Unsupported(ResourceLimit)`) instead of
  reporting the units without a quantity name; at the 64 MiB default no HEC-RAS file is
  affected.
- Layer family presence (Rust, additive within API 10): `family_presence(LayerFamily)` and
  `layer_family_presence()` say which line, polygon, point and mesh families a file stores,
  from group membership and object headers only, with no dataset values read. A family is
  absent exactly when its reader reports canonical absence. A family that stores some of
  its datasets but not all is stored, and its reader refuses it. The readers are unchanged.
- `ReadOnlyHdfSession::hec_ras_file_type_of_bytes(data, name)` (Rust, additive within API 10)
  classifies the root `File Type` of an HDF5 file held in memory without copying all of it:
  only the first 64 KiB and the 4 KiB pages the reader asks for beyond them are copied, and a
  result is kept only when every byte read was copied, so it equals `from_bytes` then
  `hec_ras_file_type`. On the golden corpus it copies at most 72 KiB per file (8.1 MB for
  591 MB). It lets callers such as terrio check an upload before opening it, without a second
  copy of the file.
- Reference results joined to their geometry (Rust only, additive within API 10):
  `ReadOnlyHdfSession::reference_line_results` and `reference_point_results` return
  each `Geometry/Reference Lines` or `Geometry/Reference Points` feature with the
  (dataset, column) pairs of its result series, and every joined dataset's exact stored
  values, in one call. The join uses only the column-to-geometry links the
  `reference_line_results`/`reference_point_results` read families already prove; a
  qualified series whose link is Unsupported or Corrupt refuses the whole join with that
  status, absent geometry is Unavailable, and datasets the family does not qualify are
  listed in `omitted`. On the five corpus plans with reference geometry and results
  (HEC-RAS 7.0.1 BaldEagleDamBrk p03/p18, Weise p01, AustinOyster p01 and eBFE
  1101001306 p01), all 700 linked columns equal an independent h5py Name-axis join
  (`tests/reference_results_oracle.py`); the eBFE 6.x plan's reference lines are refused
  (its `Internal Faces` table has no integer columns to cross-check the link). No
  existing API, binding or Python behaviour changes.
- In-flight decode budget (additive within API 10; `API_VERSION` 11 unchanged).
  Every dataset read now reserves its estimated memory (the values it returns
  plus a stored and a decoded chunk buffer per decoding worker) from a shared
  byte budget before the reader allocates, and releases it when it returns. A
  read larger than the budget is refused at once, and a read that cannot get
  budget within the wait time is refused, both as `Unsupported` with code
  `resource_limit` (ras-commander's `auto` mode falls back to h5py). Reads that
  run on a rayon worker thread (a session's parallel reads) never wait, so a
  pool cannot deadlock; they are admitted or refused at once. Defaults:
  4 GiB and 30 s, so ordinary reads never wait. Admission and release are
  lock-free (one compare-and-swap); only a read that waits takes a lock.
  Sessions share the process-wide
  `hdf::DecodeBudget::global()` unless given their own with
  `ReadOnlyHdfSession::set_decode_budget`; `RAS_FAST_HDF_DECODE_BUDGET_BYTES`
  and `RAS_FAST_HDF_DECODE_BUDGET_WAIT_MS` set the process-wide one, and
  `capabilities()["decode_budget"]` reports it. New Rust API: `DecodeBudget`
  (`new`, `global`, `set_global`, `stats`), `DecodeBudgetStats`,
  `DEFAULT_DECODE_BUDGET_BYTES`, `DEFAULT_DECODE_BUDGET_WAIT`,
  `ReadOnlyHdfSession::decode_budget` / `set_decode_budget`.

## 0.2.4 (2026-10-28)

- `ReadOnlyHdfSession::hec_ras_file_type` classifies the stored root `File Type`
  attribute against `HEC_RAS_FILE_TYPES` (`HEC-RAS Geometry`, `HEC-RAS Results`):
  `HecRas`, `Other` (for example `HEC Terrain`) or `Absent`; a value that is not a
  single string is refused. It lets callers such as terrio's HECRAS driver claim only
  HEC-RAS geometry and plan files. Rust only; additive within API 10.
- Pipe networks (Rust only, additive within API 10): `OneDLineFamily::PipeConduits`
  (`Geometry/Pipe Conduits`, listed in the new `PIPE_LINE_FAMILIES`, not in
  `ONE_D_LINE_FAMILIES`) and `ReadOnlyHdfSession::pipe_nodes` (`Geometry/Pipe Nodes`).
  Both use the existing packed-line and point-family rules.
- Extensible-array chunk indexes with more elements than their index block
  (HDF5 1.10+ files written with `libver="latest"`, chunked along an unlimited
  dimension) are read instead of refused. hdf5-reader 0.9.3 returned fill values
  for their chunks past the index block, so the engine refused them (`Unsupported`,
  "non-inline extensible-array chunk index"); 0.10 maps them as libhdf5 does.
  Every value of `tests/fixtures/reader_policy/ea_latest.h5` (50 chunks) and the
  new `ea_deep.h5` (9,000 chunks: super blocks and paged data blocks) matches
  h5py, in full reads, slices and row/column gathers. HEC-RAS does not write
  this layout. Behaviour change, separate from the reader update.

- The HDF5 reader is now the crates.io `hdf5-reader`/`hdf5-core` 0.10.1
  (roteiro-gis/netcdf-rust), a normal dependency, instead of a patched copy of
  0.9.3 compiled into the crate. Upstream 0.10.0 and 0.10.1 contain 12 of the 14
  local patches (#102 to #109 and #111; the mapping is in `docs/reference/provenance.md`). The
  other two were CLB policies and are now applied by the engine itself, in
  `src/hdf/reader.rs`, with the same refusals, error kinds, codes and messages:
  a pipeline with LZ4, SZIP or an unknown filter as an intermediate decoding
  stage is refused (`Unsupported`, `encoding`), and so is an extensible-array
  chunk index with more elements than its index block. The policies are now
  judged per dataset rather than per chunk, so they are slightly stricter
  (no HEC-RAS file is affected). Engine outputs on every committed fixture are
  unchanged; five malformed-attribute fixtures keep their error kind and code
  but get upstream's wording ("reserved flags 0x80 in attribute v2" for
  "reserved attribute flags", "shared datatype/dataspace in attribute v2 is not
  supported" for "shared attribute encoding", and the size in "datatype
  description of 12 bytes exceeds its 8-byte message").
  0.10.1 adds #111: row/column gathers look up only the selected chunks in
  v1/v2 B-tree, fixed-array and extensible-array indexes, which the old patch
  0013 did with one bounded query (same values; sparse gathers do less index
  work). Upstream 0.10.0 also reads paged fixed-array chunk indexes correctly (bit
  order and checksum of the page bitmap, `e18dfde`) and numbers
  extensible-array chunks by the maximum dimensions (#105), so values of such
  datasets (not written by HEC-RAS) can differ from the old reader.
- `vendor/` now holds only `freestiler-core`. `vendor/hdf5-*`, `vendor/patches`,
  `vendor/reader-tests` and `vendor/LOCAL_PATCHES.md` are removed;
  `scripts/vendor_sources.py` verifies and rebuilds freestiler only. The crate's
  licence expression is `MIT AND ISC` (the reader's `MIT OR Apache-2.0` now
  applies to the dependency, listed in `THIRD-PARTY-NOTICES.md`). The whole
  crate is `#![forbid(unsafe_code)]`.

- Export contract v1 accepts the column types of ras2cng's archives. Arrow IPC and
  GeoParquet (plain and archive profile) store Float32, `Null` (all-null) columns,
  timezone-free Timestamp(Microsecond/Nanosecond), and `List` and `Struct` of supported
  types at any depth exactly: values, nulls, nested nulls, empty lists and offsets, with
  the Parquet 3-level `LIST` layout and element name `element`, as pyarrow writes it.
  FlatGeobuf (`Float`), GeoPackage (`FLOAT`, stored as REAL) and GeoJSON (exact float64
  value) store Float32 exactly; they refuse the other new types before writing anything.
  NaN and infinity now reject at any nesting depth. Field names that differ only in case
  (`River`, `river`) are kept by Arrow IPC and GeoParquet; FlatGeobuf, GeoPackage, GeoJSON
  and the PMTiles bridge still refuse them. Large/fixed-size lists, maps, dictionaries,
  narrower integers and timezone-qualified timestamps still reject.
- GeoParquet archive profile options `dictionary` (`"all"`, `"utf8"`, `"none"`),
  `hilbert_column` (store the Hilbert key as a nullable UInt64 column), `statistics`
  (`"page"`, or `"chunk"` for pyarrow's column-chunk statistics without a page index) and
  `geometry_statistics`. Both GeoParquet writers now name the Parquet root group
  `schema`, as pyarrow does. With ras2cng's options, on 17 archive files from five
  HEC-RAS 7.0.1 example projects (155 to 264,351 rows), ras2cng's Python writer and this
  profile give identical tables on read, Parquet schemas, GeoParquet metadata, row
  groups, codecs, dictionaries and statistics; the bytes differ (see
  `src/exports/README.md`).
- Fix: the archive profile's file-level GeoParquet `bbox` was `[null, null, null, null]`
  when any geometry was empty. It is now the extent of the non-empty geometries.
- The archive profile reorders a one-batch layer with `take` instead of `interleave`,
  which is faster for list and struct columns.

- `write_pmtiles` property columns can be NumPy arrays (`float64/32`, `int64/32`,
  `uint64/32`, `bool`), `(values, valid)` pairs with a boolean mask, or categorical
  `{"codes", "categories"}` string columns, read in Rust with no Python object per value.
  The optional `property_rows` (one source row per feature, `-1` for null) lets callers pass
  whole source-indexed result arrays. The archive is byte-identical to the list form. On a
  340,000-cell layer with 10 float columns plus `mesh_name`/`cell_id`, the Python
  preparation drops from 2.9-3.4 s to 0.01 s, and peak working set by about 100 MiB.
  Lists still work. Holes and multipart features (`ring_offsets`/`polygon_offsets`/
  `feature_offsets`) now have a decoded-tile test: exterior, hole and island keep their
  windings.
- GeoParquet archive profile fixes, found by writing a real ras2cng archive
  (BaldEagleDamBrk: 15 geometry files and the p07 results):
  - `geometry_types` in the `geo` metadata is sorted by name, as GeoPandas writes it.
    Before, it followed `HashSet` order and changed between runs. Output is now
    byte-identical for the same input and options.
  - The output no longer carries the internal `ras:export:v1` key in its Arrow schema
    metadata; `contract_metadata: true` keeps it. The embedded Arrow schema now carries
    the `geo` metadata, as pyarrow's writer does, so pyarrow `read_schema` sees it.
  - The file-level `bbox` is omitted, not `[null, null, null, null]`, when no row has a
    geometry.
  - New option `layer_row_groups` (default `true`; `false` fills row groups across
    layer boundaries, the pyarrow `write_table(row_group_size=N)` layout).
  - The `row_groups` metric is counted at close, so it includes a row group that is still
    open then (possible with `layer_row_groups: false`).
  - Unsupported-type refusals name the field. NaN or infinity hidden under a null list
    or struct slot is no longer refused: only values a valid row references are data.
- GeoParquet archive profile (`exports-geoparquet`): new
  `export_geoparquet_ipc_files(inputs, output, options)` writes one GeoParquet from one
  or more Arrow IPC layers, with ZSTD (level selectable), a row-group size, per-row bbox
  covering, Hilbert order within each layer and a `layer` discriminator column. Layers
  are validated against contract v1 on their own schemas and unified into one schema
  (a field missing from a layer is null there; a field with different types refuses).
  Covering is either the GeoParquet 1.1 `bbox` struct (`"struct"`, recommended,
  which geoparquet-io's spec check accepts) or ras2cng's four `bbox_xmin` ...
  `bbox_ymax` columns (`"columns"`), which DuckDB filters on but spec validators reject
  because their covering paths have one element. Hilbert order is DuckDB spatial's
  `ST_Hilbert` of each bbox centre over the layer's extent, bit for bit; null and empty
  geometries go last and ties keep input order. A row group ends at every layer
  boundary. Unordered export streams one batch at a time; Hilbert order buffers one
  layer at a time. The plain `parquet` format is unchanged (Snappy, 65,536-row groups).
  On the BaldEagleDamBrk g04 geometry (264,346 rows in 7 layers), against ras2cng 0.12's
  `_write_geoparquet`: identical rows, attributes and WKB; writer time 2.8-4.1 s to
  1.5-2.1 s (0.4-0.6 s native, the rest the Python Arrow adapter); peak working set
  1,460 to 855 MiB.
- Export contract v1 identity is now selectable per layer for the GeoParquet profile:
  a Utf8 namespace with an optional Int64 local ID (`Identity`), so mesh faces
  (`mesh_name`, `face_id`) and one-row-per-name layers (`mesh_name`) can be exported.
  The default stays `(mesh_name, cell_id)` and the other writers are unchanged.
- `parquet` now builds with its `zstd` feature (adds `zstd` 0.13 and `zstd-safe` 7 to
  the lock file; `zstd-sys` was already linked).
- Faster reference-line result reads. Since 0.2.2 every `read_family_dataset` of a
  `ReadFamily::ReferenceLines` dataset proved the column-to-geometry link again (it read
  the whole reference-line geometry family), although the link never changes what the
  read returns. Value reads no longer prove it; inventories still report it, and each
  Name axis's link is now proven once per session (the per-dataset `2D Areas` check
  still runs on every call). Output-block time rows (`family_time_rows`) are also proven
  once per session. On a 124-line plan a session read drops from about 4.5 ms to
  0.1 ms. Values, errors and capabilities are unchanged; errors are never memoized.
- Python extension: lists of identities (for example `read_xs_result`'s `section_ids`,
  `xs_result_inventory`'s `sections`, family `locations`) convert each run of equal
  `source`/`table` once and share the equal, immutable `pathlib.Path`/`str` object,
  instead of building one `pathlib.Path` per row.
- No API change: engine `API_VERSION` stays 10 and extension `API_VERSION` stays 11.

## 0.2.3 (2026-10-26)

- New read family `mesh_corner_elevations` (`ReadFamily::MeshCornerElevations`): the
  static ground elevation of every 2D mesh corner (face point), which RASMapper's
  depth-weighted sloping interpolation uses. Two stored layouts are read exactly, as
  rank-one little-endian `f4` arrays with one value per `FacePoints Coordinate` row:
  `Geometry/2D Flow Areas/<mesh>/FacePoints Elevation` (geometry or plan HDF) and the
  RASMapper mapping cache `.../Processed Data/Profile (Horizontal)/FacePoint Elevation`
  (`PostProcessing.hdf`). Values are returned bit for bit, NaN payloads and sentinels
  included. A cache stores no coordinates, so it is qualified only by the typed reader
  with the plan's corner count. Evidence: 41 geometry arrays in 35 HEC-RAS 7.0/7.0.1
  files and two native RASMapper 7.0.1 caches, all bit-identical to h5py.
- `ReadOnlyHdfSession::mesh_corner_elevations(mesh, layout, expected_corners, max_bytes)`
  reads one mesh in one layout with its provenance (file identity, dataset path, shape,
  attributes, corner count and its source). Absent data is Unavailable, never an empty
  array; a corner-count disagreement is Corrupt.
- The Python extension gains one entry point, `mesh_corner_elevations` (additive).
  Engine `API_VERSION` stays 10 and extension `API_VERSION` stays 11; consumers detect
  the entry point with `hasattr`.
- `ReadOnlyHdfSession::read_mesh_face_lines(mesh, max_bytes)` and the Python
  `HdfSession.read_mesh_face_lines(area, max_bytes=...)` return every face of a
  2D mesh as packed polylines (GeoArrow linestring layout: float64 `(N, 2)`
  coordinates, int64 offsets, face IDs). They read only the four face tables and
  reuse `Topology::face_lines`, so each line is ras-commander's Python
  `HdfMesh.get_mesh_cell_faces` line (start point, `Faces Perimeter Values` rows,
  end point). Layouts the Python per-face loop reads differently are refused:
  tables that are not `(rows, 2)` (Unsupported); unequal face tables, negative or
  out-of-range indices and perimeter spans, nonfinite coordinates
  (StructuralTopology). The packed output is budgeted before it is built.
  ras-commander builds all lines of a mesh in one `shapely.from_ragged_array`
  call from these buffers instead of one `LineString` per face.
- Additive: extension `API_VERSION` stays 11 and engine `API_VERSION` stays 10.
  ras-commander detects the method with `hasattr(HdfSession, "read_mesh_face_lines")`.

## 0.2.2 (2026-10-25)

- Reference-line results are linked to their geometry rows:
  `FamilyDataset::geometry_locations` is now filled for `ReadFamily::ReferenceLines`,
  matched by the exact stored `Name|SA-2D` and cross-checked against the geometry's
  `Internal Faces` and any `2D Areas` ordinals. A new `FamilyDataset::geometry_link`
  capability reports the link's status (Unavailable without reference-line geometry,
  Unsupported or Corrupt when the stored identities do not prove it); reading the
  results is unchanged. HEC-RAS 7.0.1's per-area series
  (`2D Flow Areas/<area>/Reference Lines`, bare names) are linked through the path's area,
  with the Faces cross-check against the same output block's `Reference Lines/Name` axis.
  Additive; the Python extension's `geometry_locations` for reference lines changes from
  empty to the linked rows.
- `ReadOnlyHdfSession::from_bytes(data, name, threads, parallel)` opens an HDF5
  file held in memory (a download or an upload). Reads are the same as for the
  file opened by path, with the same byte budgets and refusals; `name` stands in
  for the path in identities and error messages. The session owns the bytes, so
  the whole file stays in memory while it is open. This makes the engine usable
  in WebAssembly (terrio's JavaScript package), where there is no file system.
- Where the platform cannot start threads (WebAssembly without threads), a
  one-thread session runs its work on the calling thread instead of failing to
  build its worker pool. Results are unchanged; native builds are unaffected.
- Additive: engine `API_VERSION` stays 10 and extension `API_VERSION` stays 11.
  The Python extension and ras-commander do not call `from_bytes`.
- Qualified with the ras-commander equivalence gate (consumer 0.108.1, current
  manifests plus new HEC-RAS 7.0.1 reference-line/point fixtures): every result
  record is identical to 0.2.1's.

## 0.2.1 (2026-10-24)

- Test fixtures replaced with public sources; no API or behaviour change.
  The absent-Location legacy excerpts (`tests/fixtures/legacy_location`) are
  regenerated from the public FEMA eBFE Austin-Oyster plan `AustinOyster.p03`
  (HEC-RAS 5.0.7, area `Perimeter 1`). Source: FEMA estimated Base Flood
  Elevation (eBFE) program. The opt-in real-file tests now name
  `AustinOyster.p03` for 5.0.7 2D output and the eBFE-derived
  `Stream248.p02` (HEC-RAS 7.0.1) for 1D unsteady cross sections.
- Extension `API_VERSION` stays 11 and engine `API_VERSION` stays 10.

## 0.2.0 (2026-10-24)

- One Rust crate, `ras-commander-fast-hdf` (Rust import
  `ras_commander_fast_hdf`), at the repository root, ready to publish on
  crates.io. It replaces the engine crate `ras-commander-rust`, the separate
  extension crate in `python/`, the export crate `ras-export` and the vendored
  `hdf5-reader`/`hdf5-core` path crates. The name `ras-commander-rust` is
  retired. Rust users enable `hdf`, `mesh` and `results` as needed (default:
  `catalog`, standard library only); without the `python` feature no PyO3 or
  NumPy is in the dependency tree.
- The PyPI wheel is built from the same crate (`python/pyproject.toml`, features
  `python,extension-module`; release wheels add `exports-all,exports-pmtiles`).
  The Python API and behaviour are unchanged from 0.1.1; extension
  `API_VERSION` stays 11 and engine `API_VERSION` stays 10.
- HDF5 reader rebased from `hdf5-reader` 0.9.1 and its older local patch set
  onto upstream 0.9.3 (roteiro-gis/netcdf-rust `v0.9.3`) plus 14 local patches
  (`vendor/patches/`, described in `vendor/LOCAL_PATCHES.md`).
- `freestiler-core` (walkerke/freestiler `beb64b0`), previously a Git
  dependency, is embedded from `vendor/freestiler-core`. No Git dependencies
  remain.
- Embedded third-party source is compiled as private modules, recorded with
  hashes in `vendor/PROVENANCE.json` and checked by
  `scripts/vendor_sources.py --check`. Upstream's reader tests run from
  `vendor/reader-tests`.
- Layout: engine in `src/`, Python bridge in `src/python/` (was `python/src`),
  export writers in `src/exports/`, all tests in `tests/` with fixtures in
  `tests/fixtures`, `build.rs` at the root, notice scripts in `scripts/`.
- Licence notices: `THIRD-PARTY-NOTICES.md` (crate, all features) and
  `python/licenses/THIRD-PARTY-NOTICES.md` (wheel) come from one script,
  `scripts/generate_third_party_notices.py`. Inside the wheel the notices file
  is now under `.dist-info/licenses/licenses/` (same file name), because the
  sdist root already holds the crate's own notices.
- One name everywhere: the notices list the engine as
  `ras-commander-fast-hdf`, and the wheel's copy of this repository's licence
  is now `ras-commander-fast-hdf-LICENSE.txt` (was
  `ras-commander-rust-LICENSE.txt`). ras-commander 0.108.0 and later check
  these names.
- Path-based typed reads can share an open session. Every module-level
  function that takes an HDF path for a typed read (typed attributes, fixed
  strings, 1D line, geometry, result, summary and structure readers, 2D
  geometry families, stored-family and output-block readers) now also accepts
  an open `HdfSession` in place of the path. The call then reuses that
  session's file mapping, chunk cache and metadata memo instead of opening the
  file and repeating the layout and encoding proofs for each small read. The
  values are the same. A closed session raises `ValueError("HDF session is
  closed")`; a path behaves exactly as before. The module flag
  `SESSION_SOURCES = True` lets callers detect support. This is additive:
  `API_VERSION` stays 11.
- Cross-section geometry reads other than the property table no longer decode
  the whole HTAB value table (`Property Tables/XSEC Value`, stored by HEC-RAS
  with one row per compressed chunk) only to count its leading section rows.
  That count is used by the property-table field alone; it is now computed
  when that field or the full `xs_geometry_inventory` is requested. Results are
  unchanged. On the BaldEagle example the first cross-section read in a session
  drops from about 40-70 ms to under 2 ms.
- Engine (additive within API 10): `Topology::face_lines()` returns every 2D
  face as a polyline (start point, stored perimeter vertices, end point) and
  `read_mesh_perimeter()` returns an area's stored `Perimeter` as a closed ring,
  both exactly as ras-commander's Python `get_mesh_cell_faces` and
  `get_mesh_areas` build them (bit-identical on 20 public HEC example files).
  The extension does not call them yet; its API is unchanged.
- The engine no longer depends on `geo`. Cell-ring validation and winding now
  use the `robust` crate's adaptive-precision `orient2d` (the predicate `geo`
  used) and a port of `geo` 0.29's segment-contact classification. `geo` 0.29
  pinned `i_overlay`/`i_float` versions that conflict with `geo` 0.33, so Rust
  consumers that use `geo` 0.33 (terrio 0.5, RustGIS) could not link the
  engine. Results are unchanged: unit tests compare the predicates with
  `geo` 0.29 on every segment pair of a 4 x 4 grid and 800,000 random and
  near-collinear pairs, and packed polygons and omissions of 134 mesh/policy
  reads across 31 public HEC example HDF files are bit-identical to 0.1.1.
  Engine `API_VERSION` (10) and extension `API_VERSION` (11) are unchanged.
- Engine: HEC-RAS 5.0 Maximum/Minimum Water Surface summaries, which carry
  only `Row 0:  WSEL` = `Feet` and `Row 1:  Time` = `Days` attributes and no
  `Location`, now qualify as cell summaries (new `DomainRule::LegacyRowLabels`)
  instead of `unsupported(identity_layout)`. Values are the literal stored
  arrays, so ras-commander results do not change: before, it read the same
  values through its literal fallback. Any other layout stays refused.

## 0.1.1 (2026-10-24)

- Linux wheels for older and musl-based distributions: `manylinux2014`
  (glibc 2.17 or later) replaces `manylinux_2_28`, and a new `musllinux_1_2`
  wheel covers Alpine. `pip install ras-commander` no longer tries to compile
  the engine on those systems. Engine and extension code are unchanged.

- Documentation: this package is ras-commander's default HDF engine, not an
  optional extension. ras-commander 0.107.1 and later list it as a core
  dependency on Windows x64, Linux x64 and macOS arm64 (CPython), so
  `pip install ras-commander` installs it; on other platforms ras-commander
  uses h5py. `RAS_COMMANDER_FAST_HDF=h5py` still turns it off. The package
  itself is unchanged.

## 0.1.0 (2026-10-23)

First public release. The engine (previously the private
`ras-commander-rust` repository) and the Python extension (previously
`rust/fast-hdf` in ras-commander) now live together in this repository.

- Extension `API_VERSION` 11, engine `API_VERSION` 10. Works with
  ras-commander 0.107.0 and later.
- Native reads for ras-commander's plan results, geometry, terrain and
  land-cover HDF access: numeric, compound and fixed-length string datasets,
  attributes, 2D mesh geometry, summaries, time series and boundary
  conditions, cross sections and 1D results, structures, reference lines and
  points, terrain modifications and stored classification tables.
- Native 2D cell polygon assembly, fluvial/pluvial kernels, PMTiles and vector
  exports (GeoJSON, FlatGeobuf, GeoParquet, GeoPackage), and RAS text-file
  parsing.
- The wheel's `THIRD-PARTY-NOTICES.md` covers every bundled crate. `epsg-utils`
  (used by the GeoPackage writer) declares MIT but publishes no licence text;
  its notice reproduces the MIT text with an explanation.
- Qualified identical to h5py through ras-commander on 137 HEC-RAS 5.x–7.x
  files (3,800 method × file pairs in three modes) and 1,428 notebook calls,
  on Windows and Linux.
- `ENGINE_COMMIT` is now the commit of this repository the wheel was built
  from. Wheels built before the move report the private engine commit
  `0b024adc7857e9fb2d364997ad002e01a939cec1`, whose engine source is identical.
