# Logo concepts: fast-mesh, fast-preprocess, fast-unsteady

These are concepts for the maintainer to choose from; none of them is final. They follow the
family template of `../ras-commander-fast-map_logo.svg`: the gradient background, the rust cog,
the green emblem, the terminal, the banner, a product pill and a tagline. Each concept changes
only the pill colour, the emblem's inner motif and the tagline.

| Engine | A: family pill | B | C |
|---|---|---|---|
| fast-mesh (violet `#7B3FBF`) | waves kept | triangle mesh | hex cells |
| fast-preprocess (amber `#B8860B`) | waves kept | property-table bars and curve | cross-section profile with table levels |
| fast-unsteady (blue `#1F6FEB`) | waves kept | hydrograph on a time axis | waves marked at time steps |

After a choice, the final marks are produced in the existing sizes:
- `ras-commander-<engine>_logo.svg`;
- `_social.svg`;
- `_github-social.svg`;
- PNG renders made with `scripts/render_logo_png.ps1`.

The hub then updates the engine cards. The family logo `ras-commander-rust-engines_logo.svg`
gains the three new pills, and its fast-dss "Coming Soon" pill is replaced, since fast-dss
0.1.3 is published.

The earlier fast-hdf concept files in this folder (`concept-a-*` to `concept-e-*`, `icon-*`) are
the history of the fast-hdf mark.
