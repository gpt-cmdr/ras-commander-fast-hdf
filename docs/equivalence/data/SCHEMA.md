# Equivalence evidence schema

The equivalence tables ([projects and plans](../projects-and-plans.md),
[terrain modification](../terrain-modification.md)) are generated from the JSON files in this
folder by `scripts/equivalence/build_equivalence.py`. Each engine's qualification runs write
rows in this schema. The coordinator exports them here with
`scripts/equivalence/export_public_evidence.py`, which keeps only public and synthetic models
and drops local receipt paths.

## Inventory: `hec_examples_7_0_plans.json`

All 154 plans of the HEC-RAS 7.0 example projects. Fields:

| Field | Example |
|---|---|
| `category` | `1D Unsteady Flow Hydraulics` |
| `project`, `folder`, `prj` | display name, example folder, project file stem (`MixedFlow`) |
| `plan` | `MixedFlow.p02` |
| `title` | plan title |
| `geom`, `flow` | `g01`, `u01` |
| `kind` | `steady`, `unsteady` or `other` |
| `has_1d`, `has_2d` | whether the plan's geometry has 1D or 2D elements |

## Evidence rows: `evidence_{mesh,preprocess,unsteady,unsteady_frozen}.json`

A list of rows:

```json
{"source": "HEC|eBFE|USGS|ScienceBase|Other|Synthetic",
 "project": "display name",
 "prj": "project file stem or model id",
 "plan": "p02, or null when the result is per geometry",
 "geom": "g01 or null",
 "stage": "mesh|preprocess_2d|preprocess_1d|precompute|unsteady",
 "status": "exact|near|partial|open|refused|not_tested",
 "detail": "one short sentence: what matched or what differs (numbers)",
 "hec_version": "7.0.1|7.0.2|6.6|...",
 "as_of": "YYYY-MM-DD"}
```

- **Mapping.** HEC rows are matched to the inventory by `prj` and the plan or geometry number.
  A modified copy of an example project is marked in `project` with a parenthesised
  `(... derivative)` or `(... variant)`.
- **Status:**
  - `exact`: bitwise identical on every compared dataset for that stage.
  - `near`: within a stated tolerance; `detail` names the residual.
  - `partial`: some datasets match.
  - `open`: attempted, not matching yet.
  - `refused`: the engine deliberately refuses this input.
  - `not_tested`: listed as pending.
- **Stages.** A `precompute` row whose `detail` starts with "text-only" is shown in the *Full
  chain: text to results* column.
- **Newest wins.** When several rows share a source, project, plan or geometry, and stage, only
  the newest `as_of` is kept.

## Terrain rows: `evidence_terrain.json`

The same fields, plus:

| Field | Meaning |
|---|---|
| `terrain` | the terrain layer |
| `case` | the modification case |
| `mod_types` | the modification types in the case |
| `platforms` | the operating systems the case ran on |

There is one column per `hec_version`.

## Rules

- **Public models only:** HEC-RAS example projects, FEMA eBFE/BLE, USGS and ScienceBase models, and synthetic or controlled cases built from them. Client models never appear here.
- **No local paths, and no links to private repositories.**
- **Claims:** rows report what the evidence supports. Exactness is not inferred.
