"""Verify a reduced suite against the original production-line denominator."""

import argparse
from bisect import bisect_right
import hashlib
import json
from pathlib import Path
from prepare_candidate import deletion_span


def read(path):
    return json.loads(path.read_text(encoding="utf-8"))


def verify(baseline, after, candidate, originals, other_cases, added_other_cases=0):
    before_sources = read(baseline / "sources.json")
    after_sources = read(after / "sources.json")
    if before_sources["files"].keys() != after_sources["files"].keys():
        raise RuntimeError("Production source inventory changed between measurements")
    manifest = {row["path"]: row for row in read(candidate / "manifest.json")}
    cases = before_sources["cases"]
    removed = {key for row in manifest.values() for key in row["removed_cases"]}
    universe = set()
    for path in (baseline / "universes").glob("*.json"):
        universe.update(read(path))
    shifts = {}
    for name, before in before_sources["files"].items():
        expected = (
            manifest[name]["after_sha256"] if name in manifest else before["sha256"]
        )
        if after_sources["files"].get(name, {}).get("sha256") != expected:
            raise RuntimeError(
                "Source drift prevents a like-for-like comparison: " + name
            )
        if name not in manifest:
            continue
        raw = (originals / name).read_bytes()
        if hashlib.sha256(raw).hexdigest() != before["sha256"]:
            raise RuntimeError("Original source hash mismatch: " + name)
        spans = []
        for key in manifest[name]["removed_cases"]:
            target, test_name = key.split("::", 1)
            crate = "core" if target == "elaina_core" else "tauri"
            matches = [
                c for c in cases if c["crate"] == crate and c["name"] == test_name
            ]
            if not matches:
                matches = [
                    c
                    for c in cases
                    if c["crate"] == crate
                    and c["name"].split("::")[-1] == test_name.split("::")[-1]
                ]
            if len(matches) != 1 or matches[0]["path"] != name:
                raise RuntimeError("Ambiguous removed test: " + key)
            spans.append(deletion_span(raw, matches[0]))
        rebuilt = raw
        for start, end in sorted(spans, reverse=True):
            rebuilt = rebuilt[:start] + rebuilt[end:]
        if hashlib.sha256(rebuilt).hexdigest() != expected:
            raise RuntimeError(
                "Candidate contains changes beyond case deletion: " + name
            )
        offsets = [0]
        for line in raw.splitlines(keepends=True):
            offsets.append(offsets[-1] + len(line))
        shifts[name] = (raw, offsets, sorted(spans))

    # Coordinates are computed from exact deleted byte ranges, not fuzzy text matching.
    translated = {}
    for old_key in universe:
        name, number = old_key.rsplit(":", 1)
        number = int(number)
        new_number = number
        if name in shifts:
            raw, offsets, spans = shifts[name]
            for start, end in spans:
                first = bisect_right(offsets, start)
                last = bisect_right(offsets, end - 1)
                if first <= number <= last:
                    raise RuntimeError(
                        "Deletion touches a production coverage line: " + old_key
                    )
                if end <= offsets[number - 1]:
                    new_number -= raw[start:end].count(b"\n")
        key = f"{name}:{new_number}"
        if key in translated:
            raise RuntimeError("Non-unique production line mapping: " + key)
        translated[key] = old_key

    before_results = read(baseline / "results.json")
    after_results = read(after / "results.json")
    before_inventory = read(baseline / "inventory.json")
    after_inventory = read(after / "inventory.json")
    before_keys = {r["key"] for r in before_inventory}
    after_keys = {r["key"] for r in after_inventory}
    if before_keys - after_keys != removed or after_keys - before_keys:
        raise RuntimeError(
            "Compiled test inventory does not match the deletion manifest"
        )
    if {r["key"] for r in after_results} != {
        r["key"] for r in after_inventory if not r["ignored"]
    }:
        raise RuntimeError(
            "Fresh measurement does not contain every retained active case"
        )
    before_covered = {key for r in before_results for key in r["covered"]}
    after_covered = {
        translated[key]
        for r in after_results
        for key in r["covered"]
        if key in translated
    }
    failures_before = {r["key"] for r in before_results if r["returncode"]}
    failures_after = {r["key"] for r in after_results if r["returncode"]}
    loss = 100 * (len(before_covered) - len(after_covered)) / len(universe)
    total = len(before_inventory) + other_cases
    return {
        "metric": "Rust production executable lines; fixed baseline denominator",
        "production_lines": len(universe),
        "before_covered": len(before_covered),
        "after_covered": len(after_covered),
        "before_percent": 100 * len(before_covered) / len(universe),
        "after_percent": 100 * len(after_covered) / len(universe),
        "loss_percentage_points": loss,
        "coverage_pass": abs(loss) <= 2,
        "before_named_cases": total,
        "after_named_cases": total - len(removed) + added_other_cases,
        "removed_cases": len(removed),
        "removed_percent": 100 * len(removed) / total,
        "unchanged_non_rust_cases": other_cases,
        "concurrently_added_non_rust_cases": added_other_cases,
        "net_case_reduction_percent": 100 * (len(removed) - added_other_cases) / total,
        "retained_active_rust_cases": len(after_results),
        "retained_ignored_rust_cases": sum(r["ignored"] for r in after_inventory),
        "baseline_failures": sorted(failures_before),
        "after_failures": sorted(failures_after),
        "new_failures": sorted(failures_after - failures_before),
        "lost_covered_lines": sorted(before_covered - after_covered),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for flag in ("baseline", "after", "candidate", "originals", "output"):
        parser.add_argument("--" + flag, type=Path, required=True)
    parser.add_argument("--other-cases", type=int, required=True)
    parser.add_argument("--added-other-cases", type=int, default=0)
    args = parser.parse_args()
    report = verify(
        args.baseline,
        args.after,
        args.candidate,
        args.originals,
        args.other_cases,
        args.added_other_cases,
    )
    args.output.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(
        json.dumps(
            {
                key: value
                for key, value in report.items()
                if key != "lost_covered_lines"
            },
            indent=2,
        )
    )
    if not report["coverage_pass"] or report["new_failures"]:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
