"""Export engine equivalence evidence into the public docs data folder.

    python scripts/equivalence/export_public_evidence.py <private evidence dir> [--out docs/equivalence/data]

Run by the engine-release coordinator, not by the docs build. The private evidence rows
(schema: docs/equivalence/data/SCHEMA.md) carry local receipt paths and some models that
are not public. This export:

- keeps only rows whose models are public or synthetic (PUBLIC_SOURCES; "Other" rows only
  when they are controlled variants of a HEC-RAS example project, OTHER_ALLOW);
- drops the ``evidence`` field (local paths and links to private repositories);
- replaces any local path left inside a text field with "[local path]";
- writes each file sorted and with stable formatting, so a re-export of unchanged evidence
  produces identical bytes.

The excluded rows are counted on stdout so the coordinator can review them.
"""
from __future__ import annotations

import argparse
import json
import re
from collections import Counter
from pathlib import Path

FILES = [
    "hec_examples_7_0_plans.json",
    "evidence_mesh.json",
    "evidence_preprocess.json",
    "evidence_unsteady.json",
    "evidence_unsteady_frozen.json",
    "evidence_terrain.json",
]
# TODO(coordinator): confirm whether LWI and RBFS models may be listed publicly (release plan A5
# names HEC examples, eBFE/BLE and USGS/ScienceBase only). Add them here once confirmed.
PUBLIC_SOURCES = {"HEC", "eBFE", "USGS", "ScienceBase", "Synthetic"}
# "Other" rows that are constructed from HEC-RAS example projects or are synthetic.
OTHER_ALLOW = re.compile(
    r"bald eagle|be-g\d|junctionhydraulics|\bdavis\b|muncie|beaver|seed-generation|synthetic|two-area region",
    re.I,
)
DROP_FIELDS = {"evidence"}
LOCAL_PATH = re.compile(r"(?:[A-Za-z]:[\\/]|\\\\[A-Za-z0-9_.-]+\\|/(?:home|mnt|srv|opt|tmp)/)[^\s;,)\"']*")


def public(row: dict) -> bool:
    source = row.get("source")
    if source in PUBLIC_SOURCES:
        return True
    if source == "Other":
        return bool(OTHER_ALLOW.search(f'{row.get("project", "")} {row.get("prj", "")}'))
    return False


def clean(value):
    if isinstance(value, str):
        return LOCAL_PATH.sub("[local path]", value)
    return value


def sort_key(row: dict):
    return tuple(str(row.get(k) or "") for k in ("source", "project", "prj", "plan", "geom", "stage",
                                                 "terrain", "case", "hec_version", "as_of", "detail"))


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("source_dir", type=Path)
    parser.add_argument("--out", type=Path,
                        default=Path(__file__).resolve().parents[2] / "docs" / "equivalence" / "data")
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    for name in FILES:
        src = args.source_dir / name
        if not src.exists():
            print(f"skip (missing): {name}")
            continue
        rows = json.loads(src.read_text(encoding="utf-8"))
        if name == "hec_examples_7_0_plans.json":
            kept, dropped = rows, Counter()
        else:
            kept, dropped = [], Counter()
            for row in rows:
                if public(row):
                    kept.append({k: clean(v) for k, v in row.items() if k not in DROP_FIELDS})
                else:
                    dropped[(row.get("source"), row.get("project"))] += 1
            kept.sort(key=sort_key)
        text = json.dumps(kept, ensure_ascii=False, indent=1, sort_keys=True) + "\n"
        (args.out / name).write_text(text, encoding="utf-8", newline="\n")
        print(f"{name}: kept {len(kept)}, excluded {sum(dropped.values())}")
        for (source, project), n in sorted(dropped.items(), key=str):
            print(f"  excluded {n:3d}  {source} | {project}")


if __name__ == "__main__":
    main()
