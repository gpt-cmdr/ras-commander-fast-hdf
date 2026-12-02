# Development

<!-- DRAFT SKELETON. TODO(writing): final prose by the writing-model pass (Google first draft,
Meta edit, Claude accuracy check) under the repository technical-writing contract. Keep the
section headings; replace every TODO(writing) line. Do not describe how the engine was
developed or derived. -->

Build, test, qualification and release notes for each engine. These pages are for contributors;
users start at the [engine pages](../index.md).

| Engine | Development notes |
|---|---|
| Fast-HDF | [Developer documentation](fast-hdf/index.md) |
| Fast-Map | TODO(writing): link the fast-map repository docs |
| Fast-DSS | TODO(writing): link the fast-dss repository docs (releasing, crates.io plan) |
| Fast-Mesh | TODO(writing): after the first public release |
| Fast-Preprocess | TODO(writing): after the first public release |
| Fast-Unsteady | TODO(writing): after the first public release |

## Equivalence data

The equivalence tables are generated from `docs/equivalence/data/` (schema:
[SCHEMA.md](https://github.com/gpt-cmdr/ras-commander-fast-hdf/blob/main/docs/equivalence/data/SCHEMA.md)).

```bash
python scripts/equivalence/build_equivalence.py          # render the tables
python scripts/equivalence/build_equivalence.py --check  # fail if they are stale
```

The MkDocs hook `scripts/mkdocs_equivalence.py` renders them before every build.
