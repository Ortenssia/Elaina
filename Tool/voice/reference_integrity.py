#!/usr/bin/env python3
"""Validate speaker-verification enrollment audio and detect corpus leakage."""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path

PROJ = Path(__file__).resolve().parents[2]
DATA_DIR = PROJ / "Voice" / "Data"
DEFAULT_REFERENCE_DIR = DATA_DIR / "Process" / "ref"
DEFAULT_MANIFEST = DEFAULT_REFERENCE_DIR / "enrollment_manifest.json"
DEFAULT_CORPUS_ROOTS = [
    DATA_DIR / "Process" / "ecapa",
    DATA_DIR / "Process" / "postprocess",
    DATA_DIR / "DataSets",
]


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for block in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def _resolve_manifest_path(manifest_path: Path, value: str) -> Path:
    candidate = Path(value)
    if not candidate.is_absolute():
        candidate = manifest_path.parent / candidate
    return candidate.resolve()


def load_verified_reference_paths(manifest_path: Path) -> list[Path]:
    """Return approved enrollment files after strict provenance/hash checks."""
    if not manifest_path.exists():
        raise FileNotFoundError(
            f"Speaker enrollment manifest not found: {manifest_path}. "
            "Create a manually reviewed, train-external enrollment set; legacy "
            "directory scanning is intentionally disabled."
        )
    payload = json.loads(manifest_path.read_text(encoding="utf-8"))
    if payload.get("schema_version") != 1:
        raise ValueError("Enrollment manifest schema_version must be 1")
    entries = payload.get("entries")
    if not isinstance(entries, list) or not entries:
        raise ValueError("Enrollment manifest must contain a non-empty entries list")

    paths: list[Path] = []
    seen_hashes: set[str] = set()
    for index, entry in enumerate(entries):
        if not entry.get("approved"):
            continue
        if entry.get("role") != "speaker_verification_enrollment":
            raise ValueError(f"Entry {index} has invalid role")
        if entry.get("dataset_membership") != "excluded":
            raise ValueError(
                f"Entry {index} must declare dataset_membership='excluded'"
            )
        origin = str(entry.get("origin", "")).strip()
        if not origin or origin.lower() in {"unknown", "legacy_unknown"}:
            raise ValueError(f"Entry {index} lacks auditable external origin")
        path = _resolve_manifest_path(manifest_path, str(entry.get("path", "")))
        if not path.is_file() or path.suffix.lower() != ".wav":
            raise ValueError(f"Entry {index} is not a readable WAV: {path}")
        expected_hash = str(entry.get("sha256", "")).lower()
        actual_hash = sha256_file(path)
        if expected_hash != actual_hash:
            raise ValueError(f"Entry {index} hash mismatch: {path.name}")
        if actual_hash in seen_hashes:
            raise ValueError(f"Duplicate enrollment audio hash: {path.name}")
        seen_hashes.add(actual_hash)
        paths.append(path)

    if not paths:
        raise ValueError("Enrollment manifest has no approved references")
    return paths


def _wav_hash_index(roots: list[Path]) -> dict[str, list[str]]:
    index: dict[str, list[str]] = {}
    for root in roots:
        if not root.exists():
            continue
        for path in sorted(root.rglob("*.wav")):
            digest = sha256_file(path)
            try:
                label = path.resolve().relative_to(PROJ.resolve()).as_posix()
            except ValueError:
                label = str(path.resolve())
            index.setdefault(digest, []).append(label)
    return index


def audit_reference_directory(reference_dir: Path, corpus_roots: list[Path]) -> dict:
    corpus_hashes = _wav_hash_index(corpus_roots)
    rows = []
    for path in sorted(reference_dir.glob("*.wav")):
        digest = sha256_file(path)
        matches = corpus_hashes.get(digest, [])
        rows.append(
            {
                "path": path.name,
                "sha256": digest,
                "exact_corpus_overlap": bool(matches),
                "overlap_paths": matches,
            }
        )
    return {
        "schema_version": 1,
        "reference_directory": str(reference_dir.resolve()),
        "corpus_roots": [str(root.resolve()) for root in corpus_roots],
        "total_references": len(rows),
        "overlap_count": sum(1 for row in rows if row["exact_corpus_overlap"]),
        "references": rows,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    subparsers = parser.add_subparsers(dest="command", required=True)

    audit = subparsers.add_parser("audit", help="Audit legacy references against corpora")
    audit.add_argument("--reference-dir", type=Path, default=DEFAULT_REFERENCE_DIR)
    audit.add_argument("--corpus-root", action="append", type=Path, default=None)
    audit.add_argument("--output", type=Path, default=None)

    validate = subparsers.add_parser("validate", help="Validate strict enrollment manifest")
    validate.add_argument("--manifest", type=Path, default=DEFAULT_MANIFEST)
    args = parser.parse_args()

    try:
        if args.command == "validate":
            paths = load_verified_reference_paths(args.manifest)
            print(f"Validated {len(paths)} approved enrollment references.")
            return 0

        roots = args.corpus_root or DEFAULT_CORPUS_ROOTS
        report = audit_reference_directory(args.reference_dir, roots)
        encoded = json.dumps(report, ensure_ascii=False, indent=2)
        if args.output:
            args.output.parent.mkdir(parents=True, exist_ok=True)
            args.output.write_text(encoded, encoding="utf-8")
            print(f"Audit report: {args.output}")
        else:
            print(encoded)
        print(
            f"References: {report['total_references']}; "
            f"exact corpus overlaps: {report['overlap_count']}"
        )
        return 2 if report["overlap_count"] else 0
    except (FileNotFoundError, ValueError, json.JSONDecodeError) as exc:
        print(f"ERROR: {exc}")
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
