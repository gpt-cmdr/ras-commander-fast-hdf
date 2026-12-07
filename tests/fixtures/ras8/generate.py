"""Generate a small Ras8 0.1.0.5048 result and record its SHA-256."""
import hashlib
import json
from pathlib import Path

import h5py
import numpy as np

ROOT = Path(__file__).resolve().parent
BARRELS = "Geometry/Culverts/Barrels/Attributes"
AREAS = "Geometry/2D Flow Areas"
BLOCK = "Results/Output Blocks/Base Output"


def write(path):
    with h5py.File(path, "w") as f:
        plan = f.create_group("Plan Data")
        plan.attrs["Software Version"] = np.bytes_(b"0.1.0.5048-dev")
        mesh = f.create_group(f"{AREAS}/Mesh")
        areas = np.array(
            [(b"Mesh", 2, 0)],
            dtype=[("Name", "S4"), ("Cell Count", "<i4"), ("Property Tables Pinned", "u1")],
        )
        f[f"{AREAS}/Attributes"] = areas
        mesh["Cell Coordinates"] = np.array([[0.5, 0.5], [1.5, 0.5]], dtype="<f8")
        mesh["Node Coordinates"] = np.array(
            [[-0.0, 0.0], [1, 0], [1, 1], [2, 1]], dtype="<f8"
        )
        mesh["Face Data"] = np.array(
            [[0, -1, 0, 1], [0, 1, 1, 2], [1, -1, 2, 3], [1, -1, 3, 1]], dtype="<i4"
        )
        internal = mesh.create_dataset(
            "Face Internal Points", data=np.array([[1.1, 0.3], [1.2, 0.8]], dtype="<f8")
        )
        internal.attrs["Start"] = np.array([0, 0, 2, 2], dtype="<i4")
        internal.attrs["Count"] = np.array([0, 2, 0, 0], dtype="<i4")

        barrels = np.array(
            [(b"Left", b"Box", 9.0, b"Up", 8.5, b"Down"),
             (b"Right", b"Arch", -0.0, b"Up\0discard", 8.4, b"Down")],
            dtype=[
                ("Name", "S22"),
                ("Barrel Properties", "S21"),
                ("Upstream Invert", "<f8"),
                ("Upstream Opening", "S27"),
                ("Downstream Invert", "<f8"),
                ("Downstream Opening", "S27"),
            ],
        )
        # Use the writer's NULLTERM strings. Writing through the same memory
        # type retains the deliberate bytes after the NUL for the parity test.
        compound = h5py.h5t.create(h5py.h5t.COMPOUND, barrels.dtype.itemsize)
        for name in barrels.dtype.names:
            dtype, offset = barrels.dtype.fields[name]
            member = h5py.h5t.py_create(dtype)
            if dtype.kind == "S":
                member.set_strpad(h5py.h5t.STR_NULLTERM)
            compound.insert(name.encode("ascii"), offset, member)
        group = f.require_group("Geometry/Culverts/Barrels")
        properties = h5py.h5p.create(h5py.h5p.DATASET_CREATE)
        properties.set_obj_track_times(False)
        dataset = h5py.h5d.create(
            group.id, b"Attributes", compound, h5py.h5s.create_simple(barrels.shape), dcpl=properties
        )
        dataset.write(h5py.h5s.ALL, h5py.h5s.ALL, barrels, mtype=compound)

        f[f"{BLOCK}/Time"] = np.arange(4, dtype="<f8") / 24
        f.create_dataset(
            f"{BLOCK}/2D Flow Areas/Mesh/Face Velocity",
            data=np.array(
                [[-3, np.nan, -0.0, -1], [3, np.inf, 0.0, -4],
                 [2, -np.inf, np.nan, 4], [-2, np.nan, -0.0, 1]],
                dtype="<f4",
            ),
            chunks=(2, 4),
            compression="gzip",
        )


if __name__ == "__main__":
    fixture = ROOT / "result.h5"
    write(fixture)
    manifest = [{"name": fixture.name, "sha256": hashlib.sha256(fixture.read_bytes()).hexdigest()}]
    (ROOT / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="ascii")
