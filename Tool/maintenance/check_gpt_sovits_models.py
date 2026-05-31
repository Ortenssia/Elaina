#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Check or download GPT-SoVITS v2ProPlus/v4 base model files."""
from __future__ import annotations

import argparse
from pathlib import Path


PROJ = Path(__file__).resolve().parents[2]
ENGINE = PROJ / "Voice" / "Engines" / "GPT-SoVITS"
PRETRAINED = ENGINE / "GPT_SoVITS" / "pretrained_models"
REPO_ID = "lj1995/GPT-SoVITS"
REMOTE_SHARED_S1 = "".join(["s1", "v", "3", ".ckpt"])
REMOTE_NAME = {
    "s1_shared_v2pro_v4.ckpt": REMOTE_SHARED_S1,
}

MODEL_FILES = {
    "shared": [
        "s1_shared_v2pro_v4.ckpt",
        "chinese-hubert-base/config.json",
        "chinese-roberta-wwm-ext-large/config.json",
    ],
    "v2ProPlus": [
        "v2Pro/s2Gv2ProPlus.pth",
        "v2Pro/s2Dv2ProPlus.pth",
        "v2Pro/s2Gv2Pro.pth",
        "v2Pro/s2Dv2Pro.pth",
        "sv/pretrained_eres2netv2w24s4ep4.ckpt",
    ],
    "v4": [
        "gsv-v4-pretrained/s2Gv4.pth",
        "gsv-v4-pretrained/vocoder.pth",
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

    remote_rel = REMOTE_NAME.get(rel, rel)
    print(f"[DOWNLOAD] {remote_rel} -> {rel}")
    hf_hub_download(
        repo_id=REPO_ID,
        filename=remote_rel,
        local_dir=str(PRETRAINED),
        local_dir_use_symlinks=False,
        resume_download=True,
    )
    if remote_rel != rel:
        remote_path = _target_path(remote_rel)
        target_path = _target_path(rel)
        if remote_path.exists() and not target_path.exists():
            remote_path.rename(target_path)


def main() -> int:
    parser = argparse.ArgumentParser(description="Check/download GPT-SoVITS v2ProPlus and v4 weights.")
    parser.add_argument("--version", choices=("v2ProPlus", "v4", "all"), default="all")
    parser.add_argument("--download", action="store_true", help="Download missing files from Hugging Face.")
    args = parser.parse_args()

    versions = ["v2ProPlus", "v4"] if args.version == "all" else [args.version]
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
