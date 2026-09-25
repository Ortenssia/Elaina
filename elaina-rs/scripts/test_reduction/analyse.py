"""Select a smaller suite against a fixed, measured production-line universe."""

import argparse
from collections import Counter, defaultdict
import json
import math
import re
from pathlib import Path


def load(root):
    results = []
    universe = set()
    for path in (root / "universes").glob("*.json"):
        universe.update(json.loads(path.read_text(encoding="utf-8")))
    for path in sorted((root / "cases").glob("*/result.json")):
        row = json.loads(path.read_text(encoding="utf-8"))
        universe.update(row.pop("universe", []))
        results.append(row)
    inventory = json.loads((root / "inventory.json").read_text(encoding="utf-8"))
    lines = sorted(set().union(*(set(r["covered"]) for r in results)))
    indices = {line: i for i, line in enumerate(lines)}
    coverage = []
    owners = [[] for _ in lines]
    for i, row in enumerate(results):
        bits = 0
        for line in row["covered"]:
            index = indices[line]
            bits |= 1 << index
            owners[index].append(i)
        coverage.append(bits)
    return results, inventory, universe, lines, coverage, owners


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("baseline", type=Path)
    p.add_argument("--other-cases", type=int, required=True)
    p.add_argument("--drop-percent", type=float, default=80)
    p.add_argument("--loss-pp", type=float, default=2)
    p.add_argument("--partial", action="store_true")
    p.add_argument("--solve-seconds", type=int, default=0)
    args = p.parse_args()
    if not args.partial and not (args.baseline / "baseline.json").is_file():
        raise RuntimeError("Complete the entire baseline before selecting deletions")
    results, inventory, universe, lines, bits, owners = load(args.baseline)
    ignored = [r for r in inventory if r["ignored"]]
    total = len(inventory) + args.other_cases
    keep_total = math.ceil(total * (1 - args.drop_percent / 100) - 1e-8)
    budget = keep_total - args.other_cases - len(ignored)
    required = math.ceil(len(lines) - len(universe) * args.loss_pp / 100)
    pinned = {
        i
        for i, r in enumerate(results)
        if r["returncode"] != 0 or r["name"].endswith("_fixture")
    }
    # Authorization assertions remain valuable even when they execute shared lines.
    pinned.update(
        i for i, r in enumerate(results) if "interface::security::" in r["name"]
    )
    root = Path(__file__).resolve().parents[3]
    references = set()
    for folder, pattern in [
        ("elaina-rs/Web/scripts", "*.mjs"),
        ("elaina-rs/crates", "*.rs"),
    ]:
        for path in (root / folder).rglob(pattern):
            references.update(
                re.findall(r'"([A-Za-z0-9_:]+)"', path.read_text(encoding="utf-8"))
            )
    pinned.update(
        i
        for i, r in enumerate(results)
        if r["name"] in references or r["name"].split("::")[-1] in references
    )
    chosen = set(pinned)
    covered = 0
    for i in chosen:
        covered |= bits[i]
    candidates = set(range(len(results))) - chosen
    target_snapshot = None
    while candidates and (covered.bit_count() < required or len(chosen) < budget):
        i = max(
            candidates,
            key=lambda i: ((bits[i] & ~covered).bit_count(), -results[i]["seconds"]),
        )
        chosen.add(i)
        candidates.remove(i)
        covered |= bits[i]
        if len(chosen) == budget:
            target_snapshot = covered.bit_count()
    if target_snapshot is None and len(chosen) <= budget:
        target_snapshot = covered.bit_count()
    exclusive = Counter(group[0] for group in owners if len(group) == 1)
    # Every dropped case loses its exclusive lines; overlapping-line losses can only add.
    deleted = max(0, len(results) - budget)
    unavoidable = sum(sorted(exclusive[i] for i in range(len(results)))[:deleted])
    report = {
        "complete": not args.partial,
        "rust_cases": len(inventory),
        "collected": len(results),
        "other_named_cases_unchanged": args.other_cases,
        "total_named_cases": total,
        "lines": len(universe),
        "baseline_covered": len(lines),
        "baseline_line_percent": 100 * len(lines) / len(universe),
        "requested_remaining": keep_total,
        "rust_active_budget": budget,
        "protected_active_cases": len(pinned),
        "max_lost_lines": math.floor(len(universe) * args.loss_pp / 100),
        "required_covered_lines": required,
        "exclusive_line_loss_lower_bound_at_requested_size": unavoidable,
        "requested_size_impossible_by_exclusive_lines": unavoidable
        > len(universe) * args.loss_pp / 100,
        "greedy_covered_at_requested_size": target_snapshot,
        "greedy_active_retained": len(chosen),
        "greedy_covered": covered.bit_count(),
        "greedy_loss_pp": 100 * (len(lines) - covered.bit_count()) / len(universe),
        "greedy_removed_percent": 100 * (len(results) - len(chosen)) / total,
        "baseline_failures": [r["key"] for r in results if r["returncode"]],
    }
    if args.solve_seconds:
        # z_g may be fractional, but selected x cases make its optimal value 0 or 1.
        # Minimize retained cases with a coverage-loss constraint. The dual bound
        # supplies a lower bound, unlike a heuristic claim of impossibility.
        import numpy as np
        from scipy.optimize import milp, Bounds, LinearConstraint
        from scipy.sparse import coo_matrix

        groups = Counter(tuple(group) for group in owners)
        rows = []
        cols = []
        values = []
        weights = []
        n = len(results)
        for row, (group, weight) in enumerate(groups.items()):
            weights.append(weight)
            for case in group:
                rows.append(row)
                cols.append(case)
                values.append(-1.0)
            rows.append(row)
            cols.append(n + row)
            values.append(1.0)
        m = len(weights)
        for g, w in enumerate(weights):
            rows.append(m)
            cols.append(n + g)
            values.append(float(w))
        matrix = coo_matrix((values, (rows, cols)), shape=(m + 1, n + m)).tocsc()
        lower = np.zeros(n + m)
        for i in pinned:
            lower[i] = 1
        objective = np.r_[np.ones(n), np.zeros(m)]
        constraints = LinearConstraint(
            matrix, np.r_[np.full(m, -np.inf), required], np.r_[np.zeros(m), np.inf]
        )
        solution = milp(
            objective,
            integrality=np.r_[np.ones(n), np.zeros(m)],
            bounds=Bounds(lower, np.ones(n + m)),
            constraints=constraints,
            options={"time_limit": args.solve_seconds, "mip_rel_gap": 0.002},
        )
        report["optimizer"] = {
            "message": solution.message,
            "minimum_retained_lower_bound": getattr(solution, "mip_dual_bound", None),
            "retained_incumbent": getattr(solution, "fun", None),
            "gap": getattr(solution, "mip_gap", None),
        }
        if solution.x is not None:
            candidate = {i for i in range(n) if solution.x[i] > 0.5}
            check = 0
            for i in candidate:
                check |= bits[i]
            if check.bit_count() >= required and len(candidate) < len(chosen):
                chosen = candidate
                covered = check
    report["selected_active_retained"] = len(chosen)
    report["selected_loss_pp"] = (
        100 * (len(lines) - covered.bit_count()) / len(universe)
    )
    report["selected_removed_percent"] = 100 * (len(results) - len(chosen)) / total
    if not args.partial:
        output = {
            "report": report,
            "keep": [results[i]["key"] for i in sorted(chosen)],
            "remove": [r["key"] for i, r in enumerate(results) if i not in chosen],
            "ignored": [r["key"] for r in ignored],
        }
        (args.baseline / "selection.json").write_text(
            json.dumps(output, indent=2), encoding="utf-8"
        )
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
