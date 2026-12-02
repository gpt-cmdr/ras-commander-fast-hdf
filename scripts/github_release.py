"""Create or verify a GitHub Release through the REST API, without the gh CLI.

Release publication runs on CLB's self-hosted Linux runner, which has no gh
CLI. ``create`` requires the tag to exist and the release not to, uploads every
asset to a draft, and publishes it only after all uploads succeed. ``download``
fetches a published release's assets and checks them against its SHA256SUMS.
Both read GITHUB_TOKEN and GITHUB_REPOSITORY from the Actions environment.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import sys
import urllib.error
import urllib.parse
import urllib.request

API = os.environ.get("GITHUB_API_URL", "https://api.github.com").rstrip("/")


class _StripAuthOnHostChange(urllib.request.HTTPRedirectHandler):
    """Asset downloads redirect to storage that rejects the GitHub token."""

    def redirect_request(self, req, fp, code, msg, headers, newurl):
        new = super().redirect_request(req, fp, code, msg, headers, newurl)
        if new is not None and urllib.parse.urlsplit(newurl).netloc != urllib.parse.urlsplit(req.full_url).netloc:
            new.remove_header("Authorization")
        return new


_OPENER = urllib.request.build_opener(_StripAuthOnHostChange())


def _request(method, url, token, *, data=None, content_type=None, accept="application/vnd.github+json"):
    headers = {"Accept": accept, "Authorization": f"Bearer {token}",
               "X-GitHub-Api-Version": "2022-11-28", "User-Agent": "clb-engine-release"}
    if content_type:
        headers["Content-Type"] = content_type
    req = urllib.request.Request(url, data=data, headers=headers, method=method)
    with _OPENER.open(req, timeout=300) as response:
        return response.read()


def _json(method, url, token, payload=None):
    body = None if payload is None else json.dumps(payload).encode()
    raw = _request(method, url, token, data=body, content_type="application/json" if body else None)
    return json.loads(raw) if raw else None


def _exists(url, token):
    try:
        _json("GET", url, token)
        return True
    except urllib.error.HTTPError as exc:
        if exc.code == 404:
            return False
        raise


def parse_sums(text):
    sums = {}
    for line in text.splitlines():
        if not line.strip():
            continue
        digest, name = line.split(maxsplit=1)
        name = name.lstrip("*")
        if name in sums or "/" in name or "\\" in name or len(digest) != 64:
            raise ValueError(f"invalid SHA256SUMS line: {line!r}")
        sums[name] = digest.lower()
    return sums


def verify_dir(directory: Path, *, strict: bool = False):
    """Every listed file is present and matches; only build metadata may be unlisted.

    Releases through 0.21.0 attached BUILD-*.json without listing it in
    SHA256SUMS; later releases list it. Unlisted packages are rejected. With
    strict (used before creating a release), every file must be listed.
    """
    sums = parse_sums((directory / "SHA256SUMS").read_text(encoding="utf-8"))
    present = {p.name for p in directory.iterdir() if p.is_file() and p.name != "SHA256SUMS"}
    unlisted = {n for n in present - set(sums)
                if strict or not (n.startswith("BUILD-") and n.endswith(".json"))}
    if set(sums) - present or unlisted:
        raise ValueError(f"assets and SHA256SUMS differ: {sorted((set(sums) - present) | unlisted)}")
    for name, digest in sums.items():
        actual = hashlib.sha256((directory / name).read_bytes()).hexdigest()
        if actual != digest:
            raise ValueError(f"checksum mismatch: {name}")
    return sorted(sums)


def _drafts_for(base, tag, token):
    """Drafts are invisible to /releases/tags/{tag}; list them explicitly."""
    found, page = [], 1
    while True:
        batch = _json("GET", f"{base}/releases?per_page=100&page={page}", token)
        found += [r["id"] for r in batch if r.get("draft") and r.get("tag_name") == tag]
        if len(batch) < 100:
            return found
        page += 1


def create(repo, tag, directory: Path, notes, token):
    base = f"{API}/repos/{repo}"
    if not _exists(f"{base}/git/ref/tags/{urllib.parse.quote(tag)}", token):
        raise SystemExit(f"tag {tag} does not exist")
    if _exists(f"{base}/releases/tags/{urllib.parse.quote(tag)}", token):
        raise SystemExit(f"release {tag} already exists; published versions are not replaced")
    drafts = _drafts_for(base, tag, token)
    if drafts:
        raise SystemExit(f"draft release(s) {drafts} for {tag} already exist; "
                         "inspect and delete them before rerunning")
    files = verify_dir(directory, strict=True)
    release = _json("POST", f"{base}/releases", token,
                    {"tag_name": tag, "name": tag, "body": notes, "draft": True})
    try:
        upload = release["upload_url"].split("{", 1)[0]
        for name in [*files, "SHA256SUMS"]:
            _request("POST", f"{upload}?name={urllib.parse.quote(name)}", token,
                     data=(directory / name).read_bytes(), content_type="application/octet-stream")
            print(f"uploaded {name}", flush=True)
    except BaseException:
        # Leave nothing behind for a rerun to trip over; the draft was never public.
        try:
            _request("DELETE", f"{base}/releases/{release['id']}", token)
            print(f"deleted incomplete draft {release['id']}", flush=True)
        except Exception as cleanup:  # report, but keep the original failure
            print(f"could not delete incomplete draft {release['id']}: {cleanup}", flush=True)
        raise
    _json("PATCH", f"{base}/releases/{release['id']}", token, {"draft": False})
    print(f"published release {tag}", flush=True)


def download(repo, tag, directory: Path, token):
    release = _json("GET", f"{API}/repos/{repo}/releases/tags/{urllib.parse.quote(tag)}", token)
    if release.get("draft"):
        raise SystemExit(f"release {tag} is still a draft")
    directory.mkdir(parents=True)
    for asset in release["assets"]:
        name = asset["name"]
        if "/" in name or "\\" in name:
            raise ValueError(f"unexpected asset name {name!r}")
        (directory / name).write_bytes(
            _request("GET", asset["url"], token, accept="application/octet-stream"))
    names = verify_dir(directory)
    print(f"verified {len(names)} assets of {tag}", flush=True)


def main(argv=None):
    cli = argparse.ArgumentParser(description=__doc__)
    sub = cli.add_subparsers(dest="command", required=True)
    c = sub.add_parser("create")
    c.add_argument("--tag", required=True)
    c.add_argument("--dir", required=True, type=Path)
    c.add_argument("--notes", required=True)
    d = sub.add_parser("download")
    d.add_argument("--tag", required=True)
    d.add_argument("--dir", required=True, type=Path)
    args = cli.parse_args(argv)
    token, repo = os.environ["GITHUB_TOKEN"], os.environ["GITHUB_REPOSITORY"]
    if args.command == "create":
        create(repo, args.tag, args.dir, args.notes, token)
    else:
        download(repo, args.tag, args.dir, token)
    return 0


if __name__ == "__main__":
    sys.exit(main())
