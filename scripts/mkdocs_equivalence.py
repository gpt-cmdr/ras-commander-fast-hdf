"""MkDocs hook: render the equivalence tables before every build.

Runs scripts/equivalence/build_equivalence.py, which writes the HTML fragments that
docs/equivalence/*.md include through pymdownx.snippets. The fragments depend only on
docs/equivalence/data/, so the build is deterministic.
"""
import importlib.util
from pathlib import Path

_SCRIPT = Path(__file__).resolve().parent / "equivalence" / "build_equivalence.py"


def on_pre_build(config, **kwargs):
    spec = importlib.util.spec_from_file_location("build_equivalence", _SCRIPT)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    module.OUT.mkdir(parents=True, exist_ok=True)
    for name, text in module.render().items():
        path = module.OUT / name
        if not path.exists() or path.read_text(encoding="utf-8") != text:
            path.write_text(text, encoding="utf-8", newline="\n")
