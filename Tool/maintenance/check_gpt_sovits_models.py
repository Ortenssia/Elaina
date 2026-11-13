#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Check or download GPT-SoVITS V5 base model files."""
from __future__ import annotations

import argparse
from pathlib import Path


PROJ = Path(__file__).resolve().parents[2]
ENGINE = PROJ / "Voice" / "Engines" / "GPT-SoVITS"
PRETRAINED = ENGINE / "GPT_SoVITS" / "pretrained_models"
REPO_ID = "lj1995/GPT-SoVITS"
MODEL_FILES = {
    "shared": [
        "s1v3.ckpt",
        "chinese-hubert-base/config.json",
        "chinese-roberta-wwm-ext-large/config.json",
        "gsv-v5-pretrained/vocoder.pth",
    ],
    "v5dev": [
        "gsv-v5-pretrained/s2Gv5dev.pth",
    ],
    "v5turbo": [
        "gsv-v5-pretrained/s2Gv5turbo.pth",
    ],
}


def _target_path(rel: str) -> Path:
    return PRETRAINED / rel


def _missing(version: str) -> list[str]:
    rels = MODEL_FILES["shared"] + MODEL_FILES[version]
    return [rel for rel in rels if not _target_path(rel).exists()]


def _download(rel: str) -> None:
    try:
        from huggingface_hub import hf_hub_download
    except ImportError as exc:
        raise RuntimeError(
            "huggingface_hub is not installed in this Python environment. "
            "Install it or download the listed files manually from Hugging Face."
        ) from exc

    print(f"[DOWNLOAD] {rel}")
    hf_hub_download(
        repo_id=REPO_ID,
        filename=rel,
        local_dir=str(PRETRAINED),
        local_dir_use_symlinks=False,
        resume_download=True,
    )


def main() -> int:
    parser = argparse.ArgumentParser(description="Check/download GPT-SoVITS V5 weights.")
    parser.add_argument("--version", choices=("v5dev", "v5turbo", "all"), default="all")
    parser.add_argument("--download", action="store_true", help="Download missing files from Hugging Face.")
    args = parser.parse_args()

    versions = list(MODEL_FILES) if args.version == "all" else [args.version]
    versions = [version for version in versions if version != "shared"]
    PRETRAINED.mkdir(parents=True, exist_ok=True)

    any_missing = False
    for version in versions:
        missing = _missing(version)
        if missing:
            any_missing = True
            print(f"\n[{version}] missing {len(missing)} file(s):")
            for rel in missing:
                print(f"  - {rel}")
            if args.download:
                for rel in missing:
                    _download(rel)
        else:
            print(f"\n[{version}] OK")

    if args.download:
        print("\nRe-check after download:")
        return main_check_only(versions)

    if any_missing:
        print("\nRun with --download to fetch missing files, or place them under:")
        print(f"  {PRETRAINED}")
        return 1
    return 0


def main_check_only(versions: list[str]) -> int:
    ok = True
    for version in versions:
        missing = _missing(version)
        if missing:
            ok = False
            print(f"  [{version}] still missing: {', '.join(missing)}")
        else:
            print(f"  [{version}] OK")
    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
