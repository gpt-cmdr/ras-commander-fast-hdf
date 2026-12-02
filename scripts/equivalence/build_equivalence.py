"""Render the Rust engine equivalence tables as HTML fragments for the docs site.

    python scripts/equivalence/build_equivalence.py [--check]

Inputs: docs/equivalence/data/ (schema: docs/equivalence/data/SCHEMA.md):
hec_examples_7_0_plans.json and evidence_{mesh,preprocess,unsteady,unsteady_frozen,terrain}.json
(missing files are skipped). Outputs: docs/equivalence/_generated/projects.html and
terrain.html, which docs/equivalence/projects-and-plans.md and terrain-modification.md
include (pymdownx.snippets). Styles: docs/stylesheets/equivalence.css; behaviour:
docs/javascripts/equivalence.js.

Deterministic: the output depends only on the data files. The "evidence as of" date is the
newest ``as_of`` in the data, not the build date. --check fails if the committed fragments
differ from a fresh render. The MkDocs hook scripts/mkdocs_equivalence.py renders them before
every docs build.

Ported from the coordinator's private status page generator; the table logic is unchanged.
"""
from __future__ import annotations

import argparse
import html
import json
import re
import sys
from collections import Counter, OrderedDict, defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DATA = ROOT / "docs" / "equivalence" / "data"
OUT = ROOT / "docs" / "equivalence" / "_generated"

STAGES = [
    ("mesh", "Mesh"),
    ("preprocess_2d", "Geometry preprocess 2D"),
    ("preprocess_1d", "Geometry preprocess 1D"),
    ("precompute", "Pre-compute"),
    ("unsteady", "Unsteady solve"),
    ("textbuild", "Full chain: text to results"),
]
CHAIN_ONLY = {"textbuild"}  # shown, but not part of "All exact"
VARIANT_RE = re.compile(r"\(([^()]*(?:derivative|variant)[^()]*)\)", re.I)
GEOM_STAGES = {"mesh", "preprocess_2d", "preprocess_1d"}
SOURCE_ORDER = ["HEC", "eBFE", "USGS", "ScienceBase", "RBFS", "LWI", "Other", "Synthetic"]
SOURCE_LABEL = {
    "HEC": "HEC-RAS 7.0 example projects",
    "eBFE": "FEMA eBFE / BLE models",
    "USGS": "USGS models",
    "ScienceBase": "USGS ScienceBase models",
    "RBFS": "RBFS models",
    "LWI": "Louisiana Watershed Initiative models",
    "Other": "Controlled and derived test cases",
    "Synthetic": "Synthetic test cases",
}
STATUS = {
    # key: (symbol, label, rank for "worst of")
    "exact": ("✔", "Exact (bitwise identical)", 0),
    "near": ("≈", "Near (within tolerance)", 1),
    "partial": ("◐", "Partial", 2),
    "open": ("✗", "Open (not matching yet)", 3),
    "refused": ("⊘", "Refused by the engine", 4),
    "not_tested": ("○", "Not tested yet", 5),
}
ATLAS_RE = re.compile(r"atlas\s*14|ensemble|\bA14E\b", re.I)
EVIDENCE_FILES = ("evidence_mesh.json", "evidence_preprocess.json", "evidence_unsteady.json",
                  "evidence_unsteady_frozen.json")


def load(name):
    p = DATA / name
    return json.loads(p.read_text(encoding="utf-8")) if p.exists() else []


def esc(s):
    return html.escape("" if s is None else str(s), quote=True)


def norm_plan(p):
    if not p:
        return None
    m = re.search(r"p(\d+)", str(p), re.I)
    return f"p{int(m.group(1)):02d}" if m else str(p)


def norm_geom(g):
    if not g:
        return None
    m = re.search(r"g(\d+)", str(g), re.I)
    return f"g{int(m.group(1)):02d}" if m else str(g)


def worst(rows):
    return max(rows, key=lambda r: STATUS.get(r["status"], ("", "", 9))[2])


def cell(stage_rows, applicable=True):
    """Return (html, status_key|None)."""
    if not applicable:
        return '<td class="c na" title="Does not apply to this plan">–</td>', "na"
    if not stage_rows:
        return '<td class="c none" title="No evidence yet">·</td>', None
    r = worst(stage_rows)
    st = r["status"]
    sym = STATUS.get(st, ("?", st, 9))[0]
    tip = [
        f"{STATUS.get(x['status'], ('', x['status']))[1]}: {x.get('detail', '')}"
        f" [HEC-RAS {x.get('hec_version', '?')}, as of {x.get('as_of', '?')}]"
        for x in sorted(stage_rows, key=lambda x: (x.get("as_of") or "", x.get("detail") or ""))
    ]
    return f'<td class="c s-{esc(st)}" data-tip="{esc(chr(10).join(tip))}" tabindex="0">{sym}</td>', st


def match_hec(inv, ev_rows):
    """Index evidence rows by (folder, plan|geom, stage) for the HEC inventory."""
    folders_by_prj = defaultdict(set)
    proj_by_folder = {}
    plans_in = {(o["folder"], o["prj"].lower(), norm_plan(o["plan"].split(".")[-1])) for o in inv}
    for o in inv:
        folders_by_prj[o["prj"].lower()].add(o["folder"])
        proj_by_folder[o["folder"]] = o["project"]
    idx = defaultdict(list)
    unmatched = []
    variants = defaultdict(set)
    for r in ev_rows:
        if r.get("source") != "HEC":
            continue
        cands = folders_by_prj.get((r.get("prj") or "").lower(), set())
        if len(cands) > 1:
            proj = (r.get("project") or "").lower()
            base = VARIANT_RE.sub("", proj).strip()
            narrowed = {f for f in cands if proj_by_folder[f].lower() == base} or {
                f for f in cands if proj_by_folder[f].lower() in proj or proj in proj_by_folder[f].lower()}
            cands = narrowed or cands
        if len(cands) > 1 and norm_plan(r.get("plan")):
            has = {f for f in cands if (f, (r.get("prj") or "").lower(), norm_plan(r.get("plan"))) in plans_in}
            cands = has or cands
        if len(cands) > 1 and (r.get("project") or "").strip(" ()").lower() not in {proj_by_folder[f].lower() for f in cands}:
            # evidence names only the project file; take the first folder (as the evidence author did)
            cands = {sorted(cands, key=lambda f: (len(proj_by_folder[f]), f))[0]}
        if len(cands) != 1:
            unmatched.append(r)
            continue
        vm = VARIANT_RE.search(r.get("project") or "")
        variant = vm.group(1) if vm else ""
        folder = (next(iter(cands)), (r.get("prj") or "").lower(), variant)
        if variant and norm_plan(r.get("plan")):
            variants[(folder[0], folder[1], norm_plan(r.get("plan")))].add(variant)
        plan, geom = norm_plan(r.get("plan")), norm_geom(r.get("geom"))
        if r["stage"] in GEOM_STAGES and geom:
            idx[(folder, "geom", geom, r["stage"])].append(r)
        elif plan:
            idx[(folder, "plan", plan, r["stage"])].append(r)
        elif geom:
            idx[(folder, "geom", geom, r["stage"])].append(r)
        else:
            idx[(folder, "any", None, r["stage"])].append(r)
    return idx, unmatched, variants


def plan_rows_hec(inv, idx, variants):
    rows = []
    multi = Counter()
    for f, _ in {(o["folder"], o["prj"]) for o in inv}:
        multi[f] += 1
    for o in inv:
        plan0 = norm_plan(o["plan"].split(".")[-1])
        for variant in [""] + sorted(variants.get((o["folder"], o["prj"].lower(), plan0), ())):
            fkey = (o["folder"], o["prj"].lower(), variant)
            gkey = (o["folder"], o["prj"].lower(), "")
            geom = norm_geom(o["geom"])
            kind = o["kind"]
            app = {
                "mesh": bool(o.get("has_2d")),
                "preprocess_2d": bool(o.get("has_2d")),
                "preprocess_1d": bool(o.get("has_1d")),
                "precompute": kind == "unsteady",
                "unsteady": kind == "unsteady",
                "textbuild": kind == "unsteady",
            }
            ev = {}
            for st, _ in STAGES:
                got = idx.get((fkey, "plan", plan0, st), [])
                if st in GEOM_STAGES or not got:
                    got = got + idx.get((gkey if st in GEOM_STAGES else fkey, "geom", geom, st), [])
                got = got + idx.get((fkey, "any", None, st), [])
                ev[st] = got
            pname = o["project"] if multi[o["folder"]] == 1 else f'{o["project"]} — {o["prj"]}'
            title = o["title"] if not variant else f"Modified copy: {variant}"
            rows.append(dict(source="HEC", group=o["category"], project=pname, prj=o["prj"],
                             plan=plan0, title=title, geom=geom, kind=kind, app=app, ev=ev, variant=variant))
    return rows


def plan_rows_other(ev_rows):
    """Rows for non-HEC sources (and unmatched HEC rows), keyed by project then plan or geometry."""
    by_proj = OrderedDict()
    for r in ev_rows:
        key = (r.get("source") or "Other", r.get("project") or r.get("prj") or "?")
        by_proj.setdefault(key, []).append(r)
    rows = []
    for (src, proj), rs in by_proj.items():
        plans = OrderedDict()
        geom_only = OrderedDict()
        for r in rs:
            p = norm_plan(r.get("plan"))
            if p:
                plans.setdefault(p, []).append(r)
            else:
                geom_only.setdefault(norm_geom(r.get("geom")), []).append(r)
        plan_geom = {}
        for p, prs in plans.items():
            gs = {norm_geom(x.get("geom")) for x in prs if x.get("geom")}
            plan_geom[p] = next(iter(gs)) if len(gs) == 1 else None
        used_geoms = set()
        built = []
        for p, prs in plans.items():
            g = plan_geom[p]
            ev = defaultdict(list)
            for x in prs:
                ev[x["stage"]].append(x)
            if g in geom_only:
                used_geoms.add(g)
                for x in geom_only[g]:
                    ev[x["stage"]].append(x)
            title = next((x.get("title") for x in prs if x.get("title")), "")
            built.append(dict(plan=p, geom=g, title=title, ev=ev))
        for g, grs in geom_only.items():
            if g in used_geoms:
                continue
            ev = defaultdict(list)
            for x in grs:
                ev[x["stage"]].append(x)
            built.append(dict(plan=None, geom=g, title="", ev=ev))
        # collapse Atlas 14 ensembles to one row per project
        ens = [b for b in built if b["plan"] and (ATLAS_RE.search(b["title"] or "") or ATLAS_RE.search(proj))]
        if len(ens) > 1:
            merged = defaultdict(list)
            for b in ens:
                for st, xs in b["ev"].items():
                    merged[st].extend(xs)
            built = [b for b in built if b not in ens] + [dict(plan=f"{len(ens)} plans", geom=None,
                     title="Atlas 14 ensemble (one row; worst status shown)", ev=merged)]
        for b in built:
            rows.append(dict(source=src, group=src, project=proj, prj=rs[0].get("prj"), plan=b["plan"],
                             title=b["title"], geom=b["geom"], kind="", app={st: True for st, _ in STAGES},
                             ev=b["ev"], inferred_app=True))
    return rows


def full_status(row):
    """'full' if every applicable stage is exact with evidence; else None."""
    keys = [st for st, _ in STAGES if row["app"].get(st) and st not in CHAIN_ONLY]
    if row.get("inferred_app"):
        keys = [st for st in keys if row["ev"].get(st)]
    if not keys:
        return None
    return "full" if all(row["ev"].get(st) and worst(row["ev"][st])["status"] == "exact" for st in keys) else None


def legend():
    styles = ["s-exact", "s-near", "s-partial", "s-open", "s-refused", "s-not_tested"]
    items = "".join(f'<span><span class="sym {c}">{sym}</span>{esc(label)}</span>'
                    for (sym, label, _), c in zip(STATUS.values(), styles))
    items += '<span><span class="sym none">·</span>No evidence yet</span>'
    items += '<span><span class="sym none">–</span>Stage does not apply (e.g. no 2D area, steady plan)</span>'
    return f'<div class="eq-legend">{items}</div>'


def controls(placeholder, gaps_label, srcs):
    opts = "".join(f'<option value="{esc(s)}">{esc(SOURCE_LABEL.get(s, s))}</option>' for s in srcs)
    return (f'<div class="eq-controls"><input class="eq-q" type="search" placeholder="{esc(placeholder)}" aria-label="Filter rows">'
            f' <label><input class="eq-gaps" type="checkbox"> {esc(gaps_label)}</label>'
            f' <label>Source <select class="eq-src"><option value="">All sources</option>{opts}</select></label></div>')


def card(label, a, b, sub=""):
    pct = 100 * a / b if b else 0
    return (f'<div class="eq-card"><span class="muted">{esc(label)}</span><b>{a} <small>of {b}</small></b>'
            f'<span class="muted">{esc(sub)}</span><div class="eq-bar"><span style="width:{pct:.1f}%"></span></div></div>')


def build_projects(inv, ev_all, as_of):
    idx, unmatched, variants = match_hec(inv, ev_all)
    hec_rows = plan_rows_hec(inv, idx, variants)
    other_rows = plan_rows_other([r for r in ev_all if r.get("source") != "HEC"]
                                 + [dict(r, source="Other") for r in unmatched])
    rows = hec_rows + other_rows
    for r in rows:
        r["full"] = full_status(r)

    stock = [r for r in hec_rows if not r.get("variant")]
    cards = [card("Every applicable stage exact", sum(1 for r in stock if r["full"]), len(stock),
                  "stock HEC example plans")]
    for st, label in STAGES:
        app = [r for r in stock if r["app"][st]]
        ex = sum(1 for r in app if r["ev"][st] and worst(r["ev"][st])["status"] == "exact")
        cards.append(card(label, ex, len(app), "applicable plans exact"))

    srcs = [s for s in SOURCE_ORDER if any(r["source"] == s for r in rows)] + sorted(
        {r["source"] for r in rows} - set(SOURCE_ORDER))
    head = ("<tr><th>Project</th><th>Plan</th><th>Plan title</th><th>Geom</th><th>Type</th>"
            + "".join(f'<th class="c">{esc(l)}</th>' for _, l in STAGES)
            + '<th class="c" title="Every applicable stage (mesh to unsteady solve) is bitwise exact">All exact</th></tr>')
    body = []
    ncols = 6 + len(STAGES)
    for s in srcs:
        srows = [r for r in rows if r["source"] == s]
        nfull = sum(1 for r in srows if r["full"])
        body.append(f'<tr class="src"><th colspan="{ncols}">{esc(SOURCE_LABEL.get(s, s))} — '
                    f'{nfull} of {len(srows)} rows exact at every stage with evidence</th></tr>')
        groups = OrderedDict()
        for r in srows:
            groups.setdefault(r["group"] if s == "HEC" else "", []).append(r)
        for g, grs in groups.items():
            if g:
                body.append(f'<tr class="grp"><th colspan="{ncols}">{esc(g)}</th></tr>')
            last = None
            for r in grs:
                first = r["project"] != last
                last = r["project"]
                cells = "".join(cell(r["ev"].get(st, []), r["app"].get(st, True) if s == "HEC" else True)[0]
                                for st, _ in STAGES)
                kind = {"unsteady": "Unsteady", "steady": "Steady", "other": "Other"}.get(r["kind"], "")
                body.append(
                    f'<tr class="r{" proj" if first else ""}" data-src="{esc(s)}" data-full="{1 if r["full"] else 0}">'
                    f'<td class="proj">{esc(r["project"]) if first else ""}</td><td class="plan">{esc(r["plan"] or "—")}</td>'
                    f'<td>{esc(r["title"])}</td><td class="plan">{esc(r["geom"] or "")}</td><td>{esc(kind)}</td>{cells}'
                    f'<td class="full">{"✔" if r["full"] else ""}</td></tr>')
    return (f'<div class="eq" data-eq>\n<div class="eq-summary">{"".join(cards)}</div>\n{legend()}\n'
            f'{controls("Filter projects, plans, titles", "Hide rows already exact at every stage", srcs)}\n'
            f'<div class="eq-wrap"><table class="eq-table"><thead>{head}</thead><tbody>\n'
            + "\n".join(body)
            + f'\n</tbody></table></div>\n<p class="eq-foot">Evidence as of {esc(as_of)}. Reference: native '
              'HEC-RAS on the same inputs; hover or focus a cell for the detail.</p>\n</div>\n')


def build_terrain(ev, as_of):
    srcs = [s for s in SOURCE_ORDER if any(r.get("source") == s for r in ev)] + sorted(
        {r.get("source") for r in ev} - set(SOURCE_ORDER))
    versions = sorted({r.get("hec_version") or "?" for r in ev})
    rows = OrderedDict()
    for r in sorted(ev, key=lambda r: (SOURCE_ORDER.index(r.get("source")) if r.get("source") in SOURCE_ORDER else 99,
                                       str(r.get("project")), str(r.get("terrain")), str(r.get("case")))):
        k = (r.get("source"), r.get("project"), r.get("terrain"), r.get("case"))
        rows.setdefault(k, {"mod": r.get("mod_types"), "v": defaultdict(list), "plat": set()})
        rows[k]["v"][r.get("hec_version") or "?"].append(r)
        if r.get("platforms"):
            rows[k]["plat"].add(r["platforms"])
    ncols = 4 + len(versions) + 1
    head = ("<tr><th>Project</th><th>Terrain</th><th>Case</th><th>Modification types</th>"
            + "".join(f'<th class="c">HEC-RAS {esc(v)}</th>' for v in versions) + "<th>Platforms</th></tr>")
    body = []
    tot = ex = 0
    for s in srcs:
        body.append(f'<tr class="src"><th colspan="{ncols}">{esc(SOURCE_LABEL.get(s, s))}</th></tr>')
        last = None
        for k in [k for k in rows if k[0] == s]:
            d = rows[k]
            first = k[1] != last
            last = k[1]
            cells = ""
            for v in versions:
                h, st = cell(d["v"][v], True) if d["v"].get(v) else ('<td class="c na">–</td>', "na")
                cells += h
                if st not in ("na", None):
                    tot += 1
                    ex += st == "exact"
            full = all(worst(x)["status"] == "exact" for x in d["v"].values())
            body.append(f'<tr class="r{" proj" if first else ""}" data-src="{esc(s)}" data-full="{1 if full else 0}">'
                        f'<td class="proj">{esc(k[1]) if first else ""}</td><td class="term">{esc(k[2])}</td>'
                        f'<td class="case">{esc(k[3])}</td><td class="mod">{esc(d["mod"])}</td>{cells}'
                        f'<td>{esc(", ".join(sorted(d["plat"])))}</td></tr>')
    return (f'<div class="eq" data-eq>\n<div class="eq-summary">{card("Case and version checks exact", ex, tot)}</div>\n'
            f'{legend()}\n{controls("Filter cases", "Hide cases already exact", srcs)}\n'
            f'<div class="eq-wrap"><table class="eq-table"><thead>{head}</thead><tbody>\n'
            + "\n".join(body)
            + f'\n</tbody></table></div>\n<p class="eq-foot">Evidence as of {esc(as_of)}. Reference: the '
              'terrain HEC-RAS (RAS Mapper) writes for the same inputs; hover or focus a cell for the detail.</p>\n</div>\n')


def normalize(rows):
    """Label solver variants consistently, unify ScienceBase names, keep the newest row per key."""
    for r in rows:
        proj, det = r.get("project") or "", str(r.get("detail") or "")
        if r.get("source") == "HEC" and not VARIANT_RE.search(proj):
            if det.startswith("FV 1D engine"):
                r["project"] = f"{proj} (FV derivative)"
            elif r.get("prj") in ("Muncie", "BaldEagleDamBrk") and r.get("stage") == "unsteady" and (
                    "2D DW" in det or "Breach disabled" in det):
                r["project"] = f"{proj} (breach-disabled derivative)"
            elif r.get("prj") == "Chippewa_2D" and "sediment off" in det:
                r["project"] = f"{proj} (sediment-off derivative)"
        if r.get("source") == "ScienceBase":
            key = f"{proj} {r.get('prj') or ''}".lower()
            if "manat" in key or str(r.get("prj", "")).upper().startswith("MN"):
                r["project"] = "Río Grande de Manatí Lower Reach"
            elif "upper" in key or str(r.get("prj", "")).upper().startswith("TU"):
                r["project"] = "Río Toro Negro Upper Reach"
            elif "toro" in key or str(r.get("prj", "")).upper().startswith("TN"):
                r["project"] = "Río Toro Negro Lower Reach"

    def key(r):
        if r.get("source") == "HEC":
            vm = VARIANT_RE.search(r.get("project") or "")
            who = ((r.get("prj") or "").lower(), vm.group(1).lower() if vm else "")
        else:
            who = ((r.get("project") or "").lower(), "")
        return (r.get("source"), who, norm_plan(r.get("plan")),
                norm_geom(r.get("geom")) if not r.get("plan") else None, r.get("stage"))

    newest = {}
    for r in rows:
        newest[key(r)] = max(newest.get(key(r), ""), r.get("as_of") or "")
    return [r for r in rows if (r.get("as_of") or "") >= newest[key(r)]]


def render() -> dict[str, str]:
    inv = load("hec_examples_7_0_plans.json")
    ev_all = []
    for f in EVIDENCE_FILES:
        ev_all.extend(load(f))
    for r in ev_all:
        if r.get("stage") == "precompute" and str(r.get("detail", "")).lower().startswith("text-only"):
            r["stage"] = "textbuild"
    ev_all = normalize(ev_all)
    terrain = load("evidence_terrain.json")
    as_of = max((r.get("as_of") or "" for r in ev_all + terrain), default="") or "unknown"
    return {"projects.html": build_projects(inv, ev_all, as_of), "terrain.html": build_terrain(terrain, as_of)}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--check", action="store_true", help="fail if the committed fragments are stale")
    args = parser.parse_args()
    stale = []
    OUT.mkdir(parents=True, exist_ok=True)
    for name, text in render().items():
        path = OUT / name
        if args.check:
            if not path.exists() or path.read_text(encoding="utf-8") != text:
                stale.append(name)
        else:
            path.write_text(text, encoding="utf-8", newline="\n")
    if stale:
        sys.exit(f"stale equivalence fragments: {stale}; run scripts/equivalence/build_equivalence.py")
    print("equivalence fragments " + ("verified" if args.check else "written") + f" in {OUT.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
