# RAS Commander Rust Engines

<!-- DRAFT SKELETON. TODO(writing): final prose by the writing-model pass (Google first draft,
Meta edit, Claude accuracy check) under the repository technical-writing contract. Keep the
section headings; replace every TODO(writing) line. Do not describe how the engine was
developed or derived. -->

<p align="center"><img src="images/logo/ras-commander-rust-engines_logo.svg" alt="RAS Commander Rust Engines" width="450"></p>

--8<-- "_snippets/engine-notice.md"

TODO(writing): one paragraph. The engines are native (Rust) implementations of individual
HEC-RAS workflow steps that ras-commander can use in place of its Python or HEC-RAS path, each
compared stage by stage with HEC-RAS output. Link "Choose an Execution Backend" in the
ras-commander docs.

## Engines

<div class="grid cards" markdown>

-   **[Fast-HDF](fast-hdf/index.md)**

    ---

    <img src="images/logo/ras-commander-fast-hdf_logo.svg" alt="RAS Commander Fast-HDF" width="220">

    HEC-RAS HDF results and geometry reader. Published (PyPI and crates.io).

-   **[Fast-Map](fast-map/index.md)**

    ---

    <img src="images/logo/ras-commander-fast-map_logo.svg" alt="RAS Commander Fast-Map" width="220">

    RAS Mapper terrain modification and result mapping. Published (PyPI and crates.io).

-   **[Fast-DSS](fast-dss/index.md)**

    ---

    <img src="images/logo/ras-commander-fast-dss_logo.svg" alt="RAS Commander Fast-DSS" width="220">

    HEC-DSS version 6 and 7 reader and writer. Published on PyPI; crates.io planned.

-   **[Fast-Mesh](fast-mesh/index.md)**

    ---

    <img src="images/logo/concepts/ras-commander-fast-mesh_concept-a-family-pill.svg" alt="RAS Commander Fast-Mesh" width="220">

    2D mesh generation. Not yet released.

-   **[Fast-Preprocess](fast-preprocess/index.md)**

    ---

    <img src="images/logo/concepts/ras-commander-fast-preprocess_concept-a-family-pill.svg" alt="RAS Commander Fast-Preprocess" width="220">

    Geometry preprocessor (hydraulic property tables). Not yet released.

-   **[Fast-Unsteady](fast-unsteady/index.md)**

    ---

    <img src="images/logo/concepts/ras-commander-fast-unsteady_concept-a-family-pill.svg" alt="RAS Commander Fast-Unsteady" width="220">

    1D and 2D unsteady flow solver. Not yet released.

</div>

## Equivalence status

- [Equivalence: projects and plans](equivalence/projects-and-plans.md): every HEC-RAS 7.0
  example plan and the other public models, stage by stage.
- [Equivalence: terrain modification](equivalence/terrain-modification.md): Fast-Map terrain
  rasters by HEC-RAS version.

## Install matrix

| Engine | Python package | Rust crate | Status |
|---|---|---|---|
| [Fast-HDF](fast-hdf/install.md) | `ras-commander-fast-hdf` | `ras-commander-fast-hdf` | Published (PyPI and crates.io) |
| [Fast-Map](fast-map/install.md) | `ras-commander-fast-map` | `ras-commander-fast-map` | Published (PyPI and crates.io) |
| [Fast-DSS](fast-dss/install.md) | `ras-commander-fast-dss` | `ras-commander-fast-dss-core` | Published on PyPI; crates.io planned |
| [Fast-Mesh](fast-mesh/install.md) | `ras-commander-fast-mesh` | `ras-commander-fast-mesh` | Not yet released |
| [Fast-Preprocess](fast-preprocess/install.md) | `ras-commander-fast-preprocess` | `ras-commander-fast-preprocess` | Not yet released |
| [Fast-Unsteady](fast-unsteady/install.md) | `ras-commander-fast-unsteady` | `ras-commander-fast-unsteady` | Not yet released |

TODO(writing): platform notes (Windows x64 and Linux x64 wheels; no macOS wheels; source builds
need Rust) and the `ras-commander[engines]` extra once it exists.

## Development

Build, test and release notes for each engine are under [Development](development/index.md).
