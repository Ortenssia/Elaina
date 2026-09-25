"""Produce a reviewable test-only deletion patch; never edit the working tree."""

import argparse
from collections import defaultdict
import difflib
import hashlib
import json
from pathlib import Path


def deletion_span(raw, case):
    start = case["start"]
    # Rust doc comments are attributes: leaving one at the end of a module is invalid.
    line_start = raw.rfind(b"\n", 0, start) + 1
    if not raw[line_start:start].strip():
        start = line_start
    while line_start:
        previous = raw.rfind(b"\n", 0, line_start - 1) + 1
        if not raw[previous:line_start].lstrip().startswith(b"///"):
            break
        start = previous
        line_start = previous
    end = case["end"]
    newline = raw.find(b"\n", end)
    if newline != -1 and not raw[end:newline].strip():
        end = newline + 1
        # Consume the separator after the removed item, avoiding empty indented lines.
        while end < len(raw):
            newline = raw.find(b"\n", end)
            if newline == -1 or raw[end:newline].strip():
                break
            end = newline + 1
    return start, end


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--root", type=Path, default=Path(__file__).resolve().parents[3]
    )
    parser.add_argument("--baseline", type=Path, required=True)
    parser.add_argument("--selection", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    sources = json.loads((args.baseline / "sources.json").read_text(encoding="utf-8"))
    selection = json.loads(args.selection.read_text(encoding="utf-8"))
    if selection["report"]["selected_loss_pp"] > 2:
        raise RuntimeError("Selection exceeds the authorized coverage constraint")
    by_name = defaultdict(list)
    by_leaf = defaultdict(list)
    for case in sources["cases"]:
        by_name[(case["crate"], case["name"])].append(case)
        by_leaf[(case["crate"], case["name"].split("::")[-1])].append(case)
    files = defaultdict(list)
    for key in selection["remove"]:
        target, name = key.split("::", 1)
        crate = "core" if target == "elaina_core" else "tauri"
        candidates = by_name[(crate, name)] or by_leaf[(crate, name.split("::")[-1])]
        if len(candidates) != 1:
            raise RuntimeError(f"Ambiguous AST identity: {key}")
        case = candidates[0]
        files[case["path"]].append((key, case))
    patch = []
    manifest = []
    for name, removed in sorted(files.items()):
        raw = (args.root / name).read_bytes()
        if hashlib.sha256(raw).hexdigest() != sources["files"][name]["sha256"]:
            raise RuntimeError("Source changed since measurement: " + name)
        after = raw
        end = len(raw)
        spans = []
        for key, case in sorted(
            removed, key=lambda item: item[1]["start"], reverse=True
        ):
            start, stop = deletion_span(raw, case)
            if stop > end:
                raise RuntimeError("Overlapping deletion: " + key)
            after = after[:start] + after[stop:]
            end = start
            spans.append([start, stop])
        dest = args.output / name
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_bytes(after)
        # A standard LF patch is separate from byte-preserving candidate files.
        before_text = raw.decode().replace("\r\n", "\n")
        after_text = after.decode().replace("\r\n", "\n")
        patch.extend(
            difflib.unified_diff(
                before_text.splitlines(True),
                after_text.splitlines(True),
                fromfile="a/" + name,
                tofile="b/" + name,
            )
        )
        manifest.append(
            {
                "path": name,
                "before_sha256": hashlib.sha256(raw).hexdigest(),
                "after_sha256": hashlib.sha256(after).hexdigest(),
                "removed_ranges": sorted(spans),
                "removed_cases": [key for key, _ in removed],
            }
        )
    args.output.mkdir(parents=True, exist_ok=True)
    (args.output / "candidate.patch").write_text("".join(patch), encoding="utf-8")
    (args.output / "manifest.json").write_text(
        json.dumps(manifest, indent=2), encoding="utf-8"
    )
    print(
        json.dumps(
            {
                "files": len(files),
                "removed_cases": sum(len(v) for v in files.values()),
                "patch": str(args.output / "candidate.patch"),
            }
        )
    )


if __name__ == "__main__":
    main()
