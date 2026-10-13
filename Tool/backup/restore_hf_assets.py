#!/usr/bin/env python3
"""Restore pinned private voice, character and original data assets."""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
import sys
import tempfile
from pathlib import Path, PurePosixPath

ROOT = Path(__file__).resolve().parents[2]
DEFAULT_MANIFEST = Path(__file__).with_name("assets-manifest.json")


def sha256(path: Path) -> str:
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def path_parts(name: str) -> tuple[str, ...]:
    if not isinstance(name, str) or not name:
        raise ValueError("Asset path must be a non-empty string")
    parts = PurePosixPath(name).parts
    if (not parts or PurePosixPath(name).is_absolute() or "\\" in name
            or PurePosixPath(name).as_posix() != name
            or any(ord(char) < 32 for char in name)
            or any(part in ("", ".", "..") or ":" in part for part in parts)):
        raise ValueError(f"Unsafe asset path: {name!r}")
    return parts


def target_path(root: Path, name: str) -> Path:
    parts = path_parts(name)
    target = root.joinpath(*parts)
    if not target.resolve().is_relative_to(root.resolve()):
        raise ValueError(f"Asset path escapes destination: {name!r}")
    return target


def read_manifest(path: Path) -> dict:
    manifest = json.loads(path.read_text(encoding="utf-8"))
    if manifest.get("schema_version") != 1:
        raise ValueError("Unsupported asset manifest version")
    seen = set()
    for item in manifest["files"]:
        name = item["path"]
        path_parts(name)
        normalized = name.casefold()
        if normalized in seen:
            raise ValueError(f"Duplicate asset path: {name}")
        seen.add(normalized)
        if not isinstance(item["bytes"], int) or item["bytes"] < 0:
            raise ValueError(f"Invalid asset size: {name}")
        if not re.fullmatch(r"[0-9a-f]{64}", item["sha256"]):
            raise ValueError(f"Invalid SHA-256: {name}")
        if item["repository"] not in manifest["repositories"]:
            raise ValueError(f"Unknown asset repository: {name}")
    return manifest


def valid_local(path: Path, item: dict) -> bool:
    return path.is_file() and path.stat().st_size == item["bytes"] and sha256(path) == item["sha256"]


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--manifest", type=Path, default=DEFAULT_MANIFEST)
    parser.add_argument("--root", type=Path, default=ROOT, help="Elaina resource root")
    parser.add_argument("--group", choices=("all", "models", "raw_data", "characters"), default="all")
    parser.add_argument("--dry-run", action="store_true", help="Show selected paths; no login, downloads or writes")
    parser.add_argument("--verify-only", action="store_true", help="Hash local assets; never download")
    parser.add_argument("--overwrite", action="store_true", help="Replace differing local files after downloaded hashes pass")
    args = parser.parse_args(argv)
    manifest = read_manifest(args.manifest)
    if args.group != "all" and args.group not in manifest["repositories"]:
        raise ValueError(f"This manifest does not include the {args.group} collection")
    root = args.root.resolve()
    files = [item for item in manifest["files"] if args.group == "all" or item["repository"] == args.group]
    targets = [(item, target_path(root, item["path"])) for item in files]
    if args.dry_run:
        for item, _ in targets:
            print(f'{item["repository"]}\t{item["bytes"]}\t{item["path"]}')
        print(f"Selected {len(files)} files, {sum(item['bytes'] for item in files):,} bytes")
        return 0
    pending = []
    for item, target in targets:
        if valid_local(target, item):
            print(f'OK {item["path"]}', flush=True)
        else:
            if target.exists() and not args.overwrite and not args.verify_only:
                raise ValueError(f'Local file differs: {item["path"]}; use --overwrite only if replacement is intended')
            pending.append((item, target))
    if args.verify_only:
        for item, _ in pending:
            print(f'MISSING OR DIFFERENT {item["path"]}', file=sys.stderr)
        print(f"Verified {len(files) - len(pending)}/{len(files)} local assets")
        return 1 if pending else 0
    if not pending:
        print(f"All {len(files)} selected assets already match")
        return 0
    if manifest.get("status") != "verified_uploaded":
        raise ValueError("This manifest has no completed, verified remote backup yet")
    for item, _ in pending:
        repo = manifest["repositories"][item["repository"]]
        if (not repo.get("private") or not repo.get("repo_id")
                or not re.fullmatch(r"[0-9a-f]{40}", repo.get("revision") or "")):
            raise ValueError("Restore requires a private repository and a pinned commit revision")
    os.environ.setdefault("HF_XET_CACHE", str(target_path(root, ".cache/hf-asset-restore/xet")))
    try:
        from huggingface_hub import HfApi, hf_hub_download
    except ImportError as exc:
        raise ValueError('Install dependencies: python -m pip install "huggingface_hub>=0.32"') from exc
    api = HfApi()
    for key in {item["repository"] for item, _ in pending}:
        repo = manifest["repositories"][key]
        info = api.repo_info(repo["repo_id"], repo_type=repo["repo_type"], revision=repo["revision"], token=True)
        if not info.private:
            raise ValueError(f'Repository is no longer private: {repo["repo_id"]}')
    root.mkdir(parents=True, exist_ok=True)
    # Cache under the chosen resource root. No tokens are stored by this script.
    cache = target_path(root, ".cache/hf-asset-restore")
    for item, target in pending:
        repo = manifest["repositories"][item["repository"]]
        print(f'DOWNLOAD {item["path"]}', flush=True)
        downloaded = Path(hf_hub_download(repo["repo_id"], item["path"], repo_type=repo["repo_type"],
                                        revision=repo["revision"], cache_dir=cache, token=True))
        if not valid_local(downloaded, item):
            raise ValueError(f'Downloaded asset failed size/SHA-256 verification: {item["path"]}')
        target_path(root, item["path"])
        target.parent.mkdir(parents=True, exist_ok=True)
        if target.exists() and not args.overwrite:
            if valid_local(target, item):
                continue
            raise ValueError(f'Local file appeared during download: {item["path"]}')
        fd, temporary = tempfile.mkstemp(prefix=".hf-restore-", dir=target.parent)
        try:
            with os.fdopen(fd, "wb") as stream, downloaded.open("rb") as source:
                shutil.copyfileobj(source, stream, length=8 * 1024 * 1024)
            target_path(root, item["path"])
            os.replace(temporary, target)
        finally:
            Path(temporary).unlink(missing_ok=True)
        print(f'RESTORED {item["path"]}', flush=True)
    print(f"Restored and verified {len(pending)} assets")
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (ValueError, OSError) as error:
        print(f"ERROR: {error}", file=sys.stderr)
        raise SystemExit(2)
