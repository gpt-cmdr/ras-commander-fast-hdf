"""Offline checks for the REST release helper's checksum and redirect rules."""
from __future__ import annotations

import hashlib
from pathlib import Path
import tempfile
import unittest
import urllib.request

import github_release as release


def _write(directory: Path, files: dict[str, bytes], sums: dict[str, bytes] | None = None):
    for name, data in files.items():
        (directory / name).write_bytes(data)
    listed = files if sums is None else sums
    lines = [f"{hashlib.sha256(data).hexdigest()}  {name}" for name, data in listed.items()]
    (directory / "SHA256SUMS").write_text("\n".join(lines) + "\n", encoding="utf-8")


class VerifyDir(unittest.TestCase):
    def test_accepts_matching_assets(self):
        with tempfile.TemporaryDirectory() as tmp:
            _write(Path(tmp), {"a.whl": b"a", "b.tar.gz": b"b"})
            self.assertEqual(release.verify_dir(Path(tmp)), ["a.whl", "b.tar.gz"])

    def test_rejects_changed_bytes(self):
        with tempfile.TemporaryDirectory() as tmp:
            _write(Path(tmp), {"a.whl": b"a"}, {"a.whl": b"other"})
            with self.assertRaisesRegex(ValueError, "checksum mismatch"):
                release.verify_dir(Path(tmp))

    def test_rejects_unlisted_and_missing_assets(self):
        with tempfile.TemporaryDirectory() as tmp:
            _write(Path(tmp), {"a.whl": b"a", "extra.crate": b"c"}, {"a.whl": b"a"})
            with self.assertRaisesRegex(ValueError, "differ"):
                release.verify_dir(Path(tmp))
        with tempfile.TemporaryDirectory() as tmp:
            _write(Path(tmp), {"a.whl": b"a"}, {"a.whl": b"a", "gone.whl": b"g"})
            with self.assertRaisesRegex(ValueError, "differ"):
                release.verify_dir(Path(tmp))

    def test_allows_only_unlisted_build_metadata(self):
        with tempfile.TemporaryDirectory() as tmp:
            _write(Path(tmp), {"a.whl": b"a", "BUILD-linux.json": b"{}"}, {"a.whl": b"a"})
            self.assertEqual(release.verify_dir(Path(tmp)), ["a.whl"])

    def test_strict_rejects_unlisted_build_metadata(self):
        with tempfile.TemporaryDirectory() as tmp:
            _write(Path(tmp), {"a.whl": b"a", "BUILD-linux.json": b"{}"}, {"a.whl": b"a"})
            with self.assertRaisesRegex(ValueError, "BUILD-linux.json"):
                release.verify_dir(Path(tmp), strict=True)

    def test_accepts_binary_marker_and_rejects_paths(self):
        digest = hashlib.sha256(b"a").hexdigest()
        self.assertEqual(release.parse_sums(f"{digest} *a.whl\n"), {"a.whl": digest})
        with self.assertRaises(ValueError):
            release.parse_sums(f"{digest}  ../a.whl\n")
        with self.assertRaises(ValueError):
            release.parse_sums(f"{digest}  a.whl\n{digest}  a.whl\n")


class Redirect(unittest.TestCase):
    def _follow(self, old, new):
        req = urllib.request.Request(old, headers={"Authorization": "Bearer t"})
        handler = release._StripAuthOnHostChange()
        return handler.redirect_request(req, None, 302, "Found", {}, new)

    def test_drops_token_for_storage_host(self):
        new = self._follow("https://api.github.com/x", "https://objects.githubusercontent.com/y")
        self.assertFalse(new.has_header("Authorization"))

    def test_keeps_token_on_same_host(self):
        new = self._follow("https://api.github.com/x", "https://api.github.com/y")
        self.assertTrue(new.has_header("Authorization"))


if __name__ == "__main__":
    unittest.main()
