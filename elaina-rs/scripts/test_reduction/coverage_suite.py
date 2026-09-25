"""Collect real per-case Rust production-line coverage with compiler-matched LLVM."""

import argparse
from concurrent.futures import ThreadPoolExecutor, as_completed
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import time
import threading


def run(args, **kwargs):
    return subprocess.run(
        [str(a) for a in args],
        encoding="utf-8",
        errors="replace",
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        creationflags=0x08000000 if os.name == "nt" else 0,
        **kwargs,
    )


def write(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    temp = path.with_suffix(path.suffix + ".tmp")
    temp.write_text(
        json.dumps(data, ensure_ascii=False, separators=(",", ":")), encoding="utf-8"
    )
    temp.replace(path)


def source_inventory(root):
    from tree_sitter import Language, Parser
    import tree_sitter_rust

    parser = Parser(Language(tree_sitter_rust.language()))
    files, cases, external = {}, [], set()
    for crate in ("core", "tauri"):
        source_root = root / "elaina-rs/crates" / crate / "src"
        for path in source_root.rglob("*.rs"):
            raw = path.read_bytes()
            tree = parser.parse(raw)
            if tree.root_node.has_error:
                raise RuntimeError(f"Cannot safely parse {path}")
            rel = path.relative_to(root).as_posix()
            excluded = set()
            module = list(path.relative_to(source_root).with_suffix("").parts)
            if module[-1] in ("lib", "main", "mod"):
                module.pop()

            def walk(node, names, test_context=False):
                attributes = []
                for child in node.named_children:
                    if child.type == "attribute_item":
                        attributes.append(child)
                        continue
                    if child.type in ("line_comment", "block_comment"):
                        continue
                    text = b" ".join(
                        raw[a.start_byte : a.end_byte] for a in attributes
                    ).decode()
                    is_case = bool(re.search(r"#\[(?:tokio::)?test(?:\(|\])", text))
                    cfg_test = bool(re.search(r"#\[cfg\(test\)\]", text))
                    context = test_context or cfg_test or is_case
                    start = (
                        attributes[0].start_point.row
                        if attributes
                        else child.start_point.row
                    )
                    if context:
                        excluded.update(range(start + 1, child.end_point.row + 2))
                    if child.type == "function_item" and is_case:
                        name = raw[
                            child.child_by_field_name("name")
                            .start_byte : child.child_by_field_name("name")
                            .end_byte
                        ].decode()
                        cases.append(
                            {
                                "crate": crate,
                                "name": "::".join(module + names + [name]),
                                "path": rel,
                                "start": (
                                    attributes[0].start_byte
                                    if attributes
                                    else child.start_byte
                                ),
                                "end": child.end_byte,
                                "ignored": "#[ignore" in text,
                            }
                        )
                    if child.type == "mod_item":
                        name = raw[
                            child.child_by_field_name("name")
                            .start_byte : child.child_by_field_name("name")
                            .end_byte
                        ].decode()
                        body = child.child_by_field_name("body")
                        if body:
                            walk(body, names + [name], context)
                        elif context:
                            override = re.search(r'path\s*=\s*"([^"]+)"', text)
                            base = (
                                path.parent
                                if path.stem in ("lib", "main", "mod")
                                else path.parent / path.stem
                            )
                            options = (
                                [path.parent / override[1]]
                                if override
                                else [base / (name + ".rs"), base / name / "mod.rs"]
                            )
                            external.update(p.resolve() for p in options if p.is_file())
                    attributes = []

            walk(tree.root_node, [])
            files[rel] = {
                "sha256": hashlib.sha256(raw).hexdigest(),
                "excluded": sorted(excluded),
                "lines": len(raw.splitlines()),
            }
    # External test modules and their child files contain no production lines.
    for path in external:
        rel = path.relative_to(root.resolve()).as_posix()
        if rel in files:
            files[rel]["excluded"] = list(range(1, files[rel]["lines"] + 1))
    for rel, meta in files.items():
        parts = Path(rel).parts
        if (
            "tests" in parts
            or Path(rel).stem.endswith("_tests")
            or Path(rel).stem in ("tests", "test_cartridges")
        ):
            meta["excluded"] = list(range(1, meta["lines"] + 1))
    return {"files": files, "cases": cases}


def parse_lcov(text, root, sources):
    file, omitted = None, set()
    covered, universe = set(), set()
    for line in text.splitlines():
        if line.startswith("SF:"):
            try:
                file = Path(line[3:]).resolve().relative_to(root.resolve()).as_posix()
            except ValueError:
                file = None
            if file not in sources:
                file = None
            omitted = set(sources[file]["excluded"]) if file else set()
        elif file and line.startswith("DA:"):
            number, hits, *_ = line[3:].split(",")
            number = int(number)
            if number not in omitted:
                key = f"{file}:{number}"
                universe.add(key)
                if int(hits):
                    covered.add(key)
    return sorted(universe), sorted(covered)


def collect(args):
    root, out = args.root.resolve(), args.output.resolve()
    if not os.environ.get("ELAINA_DATABASE_URL"):
        raise RuntimeError("Set ELAINA_DATABASE_URL to a disposable PostgreSQL fixture")
    out.mkdir(parents=True, exist_ok=True)
    sources = source_inventory(root)
    existing = out / "sources.json"
    if (
        existing.is_file()
        and json.loads(existing.read_text(encoding="utf-8")) != sources
    ):
        raise RuntimeError(
            "Source changed since baseline; use a new evidence directory"
        )
    write(existing, sources)
    llvm = args.llvm_bin.resolve()
    executables, inventory = [], []
    inventory_env = dict(
        os.environ, LLVM_PROFILE_FILE=str(out / "inventory-%p.profraw")
    )
    for entry in json.loads(args.build.read_text(encoding="utf-8")):
        binary = Path(entry["path"])
        listed = run(
            [binary, "--list", "--format", "terse"], env=inventory_env, timeout=120
        )
        if listed.returncode:
            raise RuntimeError(listed.stderr)
        names = [s[:-6] for s in listed.stdout.splitlines() if s.endswith(": test")]
        if not names:
            continue
        ignored = run(
            [binary, "--list", "--ignored", "--format", "terse"],
            env=inventory_env,
            timeout=120,
        )
        if ignored.returncode:
            raise RuntimeError(ignored.stderr)
        skip = {s[:-6] for s in ignored.stdout.splitlines() if s.endswith(": test")}
        dest = out / "executables" / binary.name
        dest.parent.mkdir(exist_ok=True)
        if dest.exists():
            if (
                hashlib.sha256(binary.read_bytes()).digest()
                != hashlib.sha256(dest.read_bytes()).digest()
            ):
                raise RuntimeError(
                    "Instrumented executable changed; use a new baseline"
                )
        else:
            shutil.copy2(binary, dest)
        executables.append(str(dest))
        inventory += [
            {
                "key": entry["target"] + "::" + name,
                "name": name,
                "binary": str(dest),
                "ignored": name in skip,
            }
            for name in names
        ]
    write(out / "inventory.json", inventory)
    write(
        out / "measurement.json",
        {
            "metric": "production executable lines",
            "platform": os.name,
            "rustc": run([args.rustc, "--version", "--verbose"]).stdout,
            "executables": executables,
            "compiler_flags": ["-C", "instrument-coverage"],
            "test_threads": 1,
            "process_workers": args.workers,
        },
    )
    active = [v for v in inventory if not v["ignored"]]
    print(
        json.dumps(
            {"phase": "collect", "cases": len(inventory), "active": len(active)}
        ),
        flush=True,
    )
    universe_lock = threading.Lock()
    universe_files = {}

    def remember_universe(entry, lines):
        key = Path(entry["binary"]).name
        with universe_lock:
            if key not in universe_files:
                universe_files[key] = lines
                write(out / "universes" / (key + ".json"), lines)
            elif universe_files[key] != lines:
                raise RuntimeError("Executable line universe changed within one binary")

    def case(entry):
        key = hashlib.sha256(entry["key"].encode()).hexdigest()[:20]
        folder = out / "cases" / key
        folder.mkdir(parents=True, exist_ok=True)
        result_path = folder / "result.json"
        if result_path.is_file():
            saved = json.loads(result_path.read_text(encoding="utf-8"))
            if "universe" in saved:
                remember_universe(entry, saved.pop("universe"))
                write(result_path, saved)
            else:
                remember_universe(
                    entry,
                    json.loads(
                        (
                            out / "universes" / (Path(entry["binary"]).name + ".json")
                        ).read_text(encoding="utf-8")
                    ),
                )
            return saved
        for unfinished in folder.glob("*.profraw"):
            unfinished.unlink()
        env = dict(os.environ, LLVM_PROFILE_FILE=str(folder / "%p.profraw"))
        before = time.monotonic()
        try:
            proc = run(
                [
                    entry["binary"],
                    "--exact",
                    entry["name"],
                    "--test-threads=1",
                    "--nocapture",
                ],
                cwd=root / "elaina-rs",
                env=env,
                timeout=args.timeout,
            )
            code, stdout, stderr = proc.returncode, proc.stdout, proc.stderr
        except subprocess.TimeoutExpired as error:
            code, stdout, stderr = -1, str(error.stdout or ""), "test timeout"
        (folder / "stdout.log").write_text(stdout, encoding="utf-8")
        (folder / "stderr.log").write_text(stderr, encoding="utf-8")
        profiles = list(folder.glob("*.profraw"))
        if not profiles:
            raise RuntimeError("No profile: " + entry["key"])
        merged = folder / "coverage.profdata"
        prof = run(
            [
                llvm / ("llvm-profdata.exe" if os.name == "nt" else "llvm-profdata"),
                "merge",
                "-sparse",
                "-num-threads=1",
                *profiles,
                "-o",
                merged,
            ],
            timeout=120,
        )
        if prof.returncode:
            raise RuntimeError(prof.stderr)
        cov = run(
            [
                llvm / ("llvm-cov.exe" if os.name == "nt" else "llvm-cov"),
                "export",
                entry["binary"],
                "-format=lcov",
                "-skip-functions",
                "-skip-branches",
                "-num-threads=1",
                "-instr-profile=" + str(merged),
            ],
            timeout=120,
        )
        if cov.returncode:
            raise RuntimeError(cov.stderr)
        universe, covered = parse_lcov(cov.stdout, root, sources["files"])
        remember_universe(entry, universe)
        result = {
            **entry,
            "returncode": code,
            "seconds": round(time.monotonic() - before, 3),
            "covered": covered,
        }
        write(result_path, result)
        return result

    results = []
    with ThreadPoolExecutor(max_workers=args.workers) as pool:
        pending = [pool.submit(case, entry) for entry in active]
        for completed in as_completed(pending):
            result = completed.result()
            results.append(result)
            if len(results) % 25 == 0 or result["returncode"]:
                print(
                    json.dumps(
                        {
                            "completed": len(results),
                            "total": len(active),
                            "last": result["key"],
                            "status": result["returncode"],
                        }
                    ),
                    flush=True,
                )
    write(out / "results.json", results)
    universe = set().union(*(set(lines) for lines in universe_files.values()))
    covered = set().union(*(set(r["covered"]) for r in results))
    summary = {
        "tests": len(inventory),
        "executed": len(results),
        "failed": [r["key"] for r in results if r["returncode"]],
        "lines": len(universe),
        "covered": len(covered),
        "line_percent": 100 * len(covered) / len(universe),
    }
    write(out / "baseline.json", summary)
    print(json.dumps(summary), flush=True)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[3])
    p.add_argument("--output", type=Path, required=True)
    p.add_argument("--build", type=Path, required=True)
    p.add_argument("--llvm-bin", type=Path, required=True)
    p.add_argument("--rustc", default="rustc")
    p.add_argument("--workers", type=int, default=2)
    p.add_argument("--timeout", type=int, default=120)
    collect(p.parse_args())


if __name__ == "__main__":
    main()
