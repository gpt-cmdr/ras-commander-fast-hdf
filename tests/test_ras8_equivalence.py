"""Compare an installed wheel with h5py and the Ras8 ras-commander adapter."""
import hashlib
import json
import os
from pathlib import Path
import shutil

import h5py
import numpy as np
import pytest
import ras_commander_fast_hdf as native
from ras_commander import fast_hdf, fast_results
from ras_commander.ras8.Ras8Results import Ras8Results

FIXTURE_DIR = Path(__file__).parent / "fixtures" / "ras8"
FIXTURE = FIXTURE_DIR / "result.h5"
BARRELS = "Geometry/Culverts/Barrels/Attributes"
AREAS = "Geometry/2D Flow Areas"
OUTPUT = "Results/Output Blocks/Base Output/2D Flow Areas"
FAMILY = "ras8_results"


def _parity(path, expected_tables):
    print(f"{path.name} SHA-256 {hashlib.sha256(path.read_bytes()).hexdigest()}")
    with native.HdfSession(path) as session, h5py.File(path, "r") as f:
        index = native.stored_family_index(session)
        tables = {row["path"]: row for row in index["datasets"] if row["owner"] == FAMILY}
        assert len(tables) == expected_tables
        for name, row in tables.items():
            assert (row["storage"], row["status"]) == ("compound", "supported"), row
            ds = f[name]
            reference = ds[:]
            table = native.read_family_dataset(session, FAMILY, name)["values"]
            columns = table["columns"]
            assert tuple(c["name"] for c in columns) == ds.dtype.names
            assert [c["byte_offset"] for c in columns] == [
                ds.dtype.fields[n][1] for n in ds.dtype.names
            ]
            assert tuple(table["shape"]) == reference.shape
            assert len(table["raw_bytes"]) == reference.nbytes
            # Preserve every stored byte, even outside compound members. Reading
            # into the file type avoids HDF5's default conversion to NULLPAD.
            stored = np.zeros(reference.shape, dtype=ds.dtype)
            ds.id.read(h5py.h5s.ALL, h5py.h5s.ALL, stored, mtype=ds.id.get_type())
            assert table["raw_bytes"] == stored.tobytes(), name

        # Exercise the unedited adapter in required-native mode. Exact bytes
        # include every fixed-width string byte, including its NUL padding.
        for name in (BARRELS, f"{AREAS}/Attributes"):
            with fast_hdf.backend_scope("native"):
                actual = fast_hdf.read_typed(f[name])
            reference = f[name][:]
            assert (actual.dtype, actual.shape) == (reference.dtype, reference.shape)
            assert actual.tobytes() == reference.tobytes(), name
            print(f"{name}: {reference.shape}, {reference.dtype.itemsize} bytes per row, exact")

        for area in (n for n, g in f[AREAS].items() if isinstance(g, h5py.Group)):
            mesh = f[f"{AREAS}/{area}"]
            nodes = mesh["Node Coordinates"][:]
            interior = mesh["Face Internal Points"]
            points = interior[:]
            spans = zip(interior.attrs["Start"], interior.attrs["Count"])
            lines = [
                np.vstack([nodes[a], points[s:s + c], nodes[b]])
                for (_, _, a, b), (s, c) in zip(mesh["Face Data"], spans)
            ]
            packed = session.read_ras8_face_lines(area)
            expected = np.concatenate(lines)
            assert packed["coordinates"].shape == expected.shape
            assert packed["coordinates"].dtype == np.float64
            assert packed["coordinates"].tobytes() == expected.tobytes()
            np.testing.assert_array_equal(
                packed["offsets"], np.r_[0, np.cumsum([len(line) for line in lines])], strict=True
            )
            np.testing.assert_array_equal(packed["face_ids"], np.arange(len(lines), dtype="int64"), strict=True)
            print(f"{area}: {len(lines)} face lines, {len(expected)} bit-identical XY pairs")

            velocity = f[f"{OUTPUT}/{area}/Face Velocity"]
            # Use two or fewer rows per block and exercise threshold fields as
            # well as the three fields used by the Ras8 public velocity reader.
            budget = 2 * velocity.shape[1] * velocity.dtype.itemsize
            threshold = 1.0
            reduced = native.temporal_reduce(
                path, velocity.name, threshold=threshold, max_block_bytes=budget, magnitude=True
            )
            reference = fast_results._python_reduce(np.abs(velocity[:]), None, threshold, budget)
            for field in ("maximum", "peak_index", "finite_count", "exceed_count", "first_exceed_index"):
                np.testing.assert_array_equal(reduced[field], getattr(reference, field), strict=True)
            finite = np.isfinite(reference.maximum)
            assert reduced["maximum"][finite].tobytes() == reference.maximum[finite].tobytes()
            assert reduced["rows"] == reference.rows
            assert reduced["blocks"] > 1 and reduced["block_bytes"] <= budget
            print(f"{velocity.shape}: {reduced['blocks']} blocks, magnitude and row indices exact")

    with fast_hdf.backend_scope("h5py"):
        reference_frame = Ras8Results.get_culvert_barrels(path)
    with fast_hdf.backend_scope("native"):
        assert Ras8Results.get_culvert_barrels(path).equals(reference_frame)


def test_ras8_fixture():
    manifest = json.loads((FIXTURE_DIR / "manifest.json").read_text(encoding="ascii"))
    assert hashlib.sha256(FIXTURE.read_bytes()).hexdigest() == manifest[0]["sha256"]
    _parity(FIXTURE, expected_tables=2)


def test_ras8_tulsa():
    path = os.environ.get("RAS8_TULSA_RESULT")
    if path is None:
        pytest.skip("set RAS8_TULSA_RESULT to the public Tulsa culvert result")
    _parity(Path(path), expected_tables=13)


@pytest.mark.parametrize("attribute,values", [
    ("Start", [-1, 0, 2, 2]),
    ("Start", [0, 1, 2, 2]),
    ("Count", [0, -1, 0, 0]),
    ("Count", [0, 2, 0]),
])
def test_rejects_invalid_interior_spans(tmp_path, attribute, values):
    path = tmp_path / "bad-span.h5"
    shutil.copyfile(FIXTURE, path)
    with h5py.File(path, "r+") as f:
        f[f"{AREAS}/Mesh/Face Internal Points"].attrs[attribute] = np.array(values, dtype="<i4")
    with native.HdfSession(path) as session, pytest.raises(native.TopologyError):
        session.read_ras8_face_lines("Mesh")


@pytest.mark.parametrize("column,value", [(0, -1), (0, 2), (1, -2), (1, 2), (2, -1), (3, 4)])
def test_rejects_invalid_cell_and_node_indexes(tmp_path, column, value):
    path = tmp_path / "bad-face.h5"
    shutil.copyfile(FIXTURE, path)
    with h5py.File(path, "r+") as f:
        f[f"{AREAS}/Mesh/Face Data"][0, column] = value
    with native.HdfSession(path) as session, pytest.raises(native.TopologyError):
        session.read_ras8_face_lines("Mesh")
