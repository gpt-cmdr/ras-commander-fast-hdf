"""Synthetic HDF5 external-link (link_type=64) cases for `tests/external_links.rs`.

A shared-geometry target file plus plan-style files that reach it through
relative, subdirectory, parent (`..`), chained and leaf-dataset external
links, an embedded-geometry twin with identical values, a campaign-pack pair,
and the failure cases (missing file, missing object, link cycle).

Regenerate with: python tests/generate_external_links_fixture.py --output tests/fixtures/external_links
"""
from pathlib import Path
import argparse
import hashlib
import json

import h5py
import numpy as np

CENTERS = np.array(
    [[0.0, 0.0], [10.0, 0.0], [20.0, 0.0], [10.0, 10.0], [20.0, 10.0]], dtype="<f8"
)
ELEV = np.array([100.0, 101.5, 102.0, 103.25, 104.0], dtype="<f4")
FACEPOINTS = np.array([[0.0, 0.0], [15.0, 0.0], [15.0, 10.0], [0.0, 10.0]], dtype="<f8")
INDEXES = np.arange(20, dtype="<i4").reshape(5, 4)
MAX_WSE = np.array([110.0, 111.0, 112.5, 113.0, 114.25], dtype="<f4")
AREA = "Geometry/2D Flow Areas/Mesh1"


def write_geometry(f):
    g = f.create_group("Geometry")
    g.attrs["note"] = np.bytes_(b"shared")
    mesh = g.create_group("2D Flow Areas/Mesh1")
    d = mesh.create_dataset(
        "Cells Center Coordinate", data=CENTERS, chunks=(2, 2),
        compression="gzip", compression_opts=1, shuffle=True,
    )
    d.attrs["Units"] = np.bytes_(b"ft")
    d = mesh.create_dataset(
        "Cells Minimum Elevation", data=ELEV, chunks=(3,),
        compression="gzip", compression_opts=1, shuffle=True,
    )
    d.attrs["Units"] = np.bytes_(b"ft")
    mesh.create_dataset("Cells FacePoint Indexes", data=INDEXES)
    mesh.create_dataset("FacePoints Coordinate", data=FACEPOINTS)
    g.create_dataset("Labels", data=np.array([b"alpha", b"beta"], dtype="S8"))


def write_results(f):
    f.create_dataset("Results/Maximum Water Surface", data=MAX_WSE)


def write_campaign(f, mode, target=None):
    f.attrs["Schema"] = np.bytes_(b"fast-unsteady-campaign-pack/v1")
    f.attrs["Producer"] = np.bytes_(b"fixture")
    f.attrs["Storm Count"] = np.int32(3)
    f.attrs["Geometry Mode"] = np.bytes_(mode.encode())
    if target is not None:
        f.attrs["Shared Geometry Path"] = np.bytes_(target.encode())
    c = f.create_group("Campaign")
    c.attrs["Schema"] = np.bytes_(b"fast-unsteady-campaign-pack/v1")
    c.attrs["Storm Count"] = np.int32(3)
    c.attrs["2D Flow Areas"] = np.array([b"Mesh1"], dtype="S16")
    s = c.create_group("Storms")
    s.create_dataset("Storm Index", data=np.array([0, 1, 2], dtype="<i4"))
    s.create_dataset("Rain Scale", data=np.array([0.5, 1.0, 2.0], dtype="<f8"))
    s.create_dataset("Exit Code", data=np.array([0, 0, 1], dtype="<i4"))
    w = s.create_dataset("Wall Seconds", data=np.array([1.5, 2.5, 3.5], dtype="<f8"))
    w.attrs["Units"] = np.bytes_(b"s")
    s.create_dataset(
        "Plan", data=np.array([b"storm-0.hdf", b"storm-1.hdf", b"storm-2.hdf"], dtype="S22")
    )
    area = c.create_group("2D Flow Areas/Mesh1")
    base = np.tile(MAX_WSE, (3, 1)) + np.arange(3, dtype="<f4").reshape(3, 1)
    for name, units, data in [
        ("Maximum Water Surface", b"ft", base),
        ("Maximum Water Surface Time", b"days", base * np.float32(0.01)),
        ("Maximum Depth", b"ft", base - np.float32(100.0)),
    ]:
        d = area.create_dataset(
            name, data=data.astype("<f4"), chunks=(2, 3),
            compression="gzip", compression_opts=1, shuffle=True,
        )
        d.attrs["Units"] = np.bytes_(units)
        d.attrs["Rows"] = np.bytes_(b"Storm")
        d.attrs["Columns"] = np.bytes_(b"Cell")


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--output", type=Path, required=True)
    a = p.parse_args()
    out = a.output
    (out / "shared").mkdir(parents=True, exist_ok=True)
    lib = "latest"

    with h5py.File(out / "geometry_target.h5", "w", libver=lib) as f:
        write_geometry(f)
    with h5py.File(out / "shared" / "geometry_target.h5", "w", libver=lib) as f:
        write_geometry(f)
    with h5py.File(out / "embedded.h5", "w", libver=lib) as f:
        write_geometry(f)
        write_results(f)
    with h5py.File(out / "linked_relative.h5", "w", libver=lib) as f:
        write_results(f)
        f["Geometry"] = h5py.ExternalLink("geometry_target.h5", "/Geometry")
    with h5py.File(out / "linked_subdir.h5", "w", libver=lib) as f:
        write_results(f)
        f["Geometry"] = h5py.ExternalLink("shared/geometry_target.h5", "/Geometry")
    with h5py.File(out / "shared" / "linked_up.h5", "w", libver=lib) as f:
        write_results(f)
        f["Geometry"] = h5py.ExternalLink("../geometry_target.h5", "/Geometry")
    with h5py.File(out / "chain_mid.h5", "w", libver=lib) as f:
        f["Geometry"] = h5py.ExternalLink("geometry_target.h5", "/Geometry")
    with h5py.File(out / "linked_chain.h5", "w", libver=lib) as f:
        write_results(f)
        f["Geometry"] = h5py.ExternalLink("chain_mid.h5", "/Geometry")
    with h5py.File(out / "linked_dataset.h5", "w", libver=lib) as f:
        write_results(f)
        f["ext_elev"] = h5py.ExternalLink(
            "geometry_target.h5", "/Geometry/2D Flow Areas/Mesh1/Cells Minimum Elevation"
        )
    with h5py.File(out / "linked_missing_file.h5", "w", libver=lib) as f:
        write_results(f)
        f["Geometry"] = h5py.ExternalLink("absent_geometry.h5", "/Geometry")
    with h5py.File(out / "linked_missing_obj.h5", "w", libver=lib) as f:
        write_results(f)
        f["Geometry"] = h5py.ExternalLink("geometry_target.h5", "/Nope")
    with h5py.File(out / "cycle_a.h5", "w", libver=lib) as f:
        f["Geometry"] = h5py.ExternalLink("cycle_b.h5", "/Geometry")
    with h5py.File(out / "cycle_b.h5", "w", libver=lib) as f:
        f["Geometry"] = h5py.ExternalLink("cycle_a.h5", "/Geometry")
    with h5py.File(out / "campaign_emb.h5", "w", libver=lib) as f:
        write_geometry(f)
        write_campaign(f, "minimal-embedded")
    with h5py.File(out / "campaign_ext.h5", "w", libver=lib) as f:
        write_campaign(f, "external-link", target="geometry_target.h5")
        f["Geometry"] = h5py.ExternalLink("geometry_target.h5", "/Geometry")

    files = {}
    for q in sorted(out.rglob("*.h5")):
        files[q.relative_to(out).as_posix()] = hashlib.sha256(q.read_bytes()).hexdigest()
    (out / "provenance.json").write_bytes(
        (
            json.dumps(
                dict(source=f"synthetic h5py {h5py.__version__}", files=files), indent=2
            )
            + "\n"
        ).encode()
    )


if __name__ == "__main__":
    main()
