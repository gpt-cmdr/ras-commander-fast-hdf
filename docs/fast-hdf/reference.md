# Fast-HDF reference

<!-- DRAFT SKELETON. TODO(writing): final prose by the writing-model pass (Google first draft,
Meta edit, Claude accuracy check) under the repository technical-writing contract. Keep the
section headings; replace every TODO(writing) line. Do not describe how the engine was
developed or derived. -->

| Page | Covers |
|---|---|
| [Python extension](python-extension.md) | What `ras_commander_fast_hdf` exposes: versions, sessions, read functions, errors. |
| [Rust crate](rust-crate.md) | Using the crate from Rust: Cargo features, modules, status vocabulary, budgets. |
| [Performance](performance.md) | How much faster ras-commander reads are with the engine. |
| [Engine API contract](reference/engine-api.md) | Every engine surface, its statuses and limits. |
| [Read families](reference/read-families.md) | Stored table families and their qualification. |
| [Final n Values and precipitation](reference/land-cover-precipitation.md) | Final n Values and gridded precipitation reads. |
| [Mesh results](reference/mesh-results.md) | 2D mesh summary, time-series and boundary-condition reads. |
| [Arrow layers](reference/arrow-layers.md) | Arrow record batches for GIS layers. |
| [1D geometry and results](reference/one-d.md) | Cross sections, 1D output, structures and pumps. |
| [Sessions](reference/sessions.md) | `HdfSession` lifetime and caching. |

TODO(writing): collapse these pages to what users need (release plan W3).
