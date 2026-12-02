# Equivalence: projects and plans

<!-- DRAFT. TODO(writing): keep this introduction to about 150 words. The table is generated:
scripts/equivalence/build_equivalence.py renders it from docs/equivalence/data/. -->

--8<-- "_snippets/engine-notice.md"

Each row is one plan. Each stage column compares the Rust engine's output with native HEC-RAS on
the same inputs: **exact** means bitwise identical for every compared dataset of that stage.
Mesh and geometry-preprocessing results belong to a geometry, so every plan on that geometry
shows them. *Modified copy* rows are controlled variants of an example project.

TODO(writing): name the reference HEC-RAS versions and core counts, define the tiers (exact,
near, partial, refused), and explain how to report a discrepancy.

--8<-- "equivalence/_generated/projects.html"
