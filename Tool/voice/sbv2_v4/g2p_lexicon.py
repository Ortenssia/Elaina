#!/usr/bin/env python3
"""Majo no Tabitabi (Wandering Witch) custom OpenJTalk/MeCab user dictionary helpers.

Provides portable validation, compilation (`.csv` -> `.dic`), runtime application,
and G2P verification for *Majo no Tabitabi* proper nouns and signature terms.
"""

from __future__ import annotations

import argparse
import csv
import json
from dataclasses import dataclass
from pathlib import Path
from typing import Any

DEFAULT_LEXICON_CSV = Path(__file__).resolve().parent / "elaina_openjtalk_dict.csv"

# Small Katakana glyphs that combine with the preceding kana into a single mora.
_SMALL_COMBO_KANA = frozenset("ァィゥェォャュョヮヵヶ")
_ALLOWED_KATAKANA_EXTRA = frozenset("ー")


@dataclass(frozen=True)
class LexiconEntry:
    surface: str
    left_id: int
    right_id: int
    cost: int
    pos: str
    pos1: str
    pos2: str
    pos3: str
    yomi: str
    pronunciation: str
    accent_type: int
    mora_count: int
    accent_rule: str


def count_katakana_mora(pronunciation: str) -> int:
    """Count Japanese moras in a Katakana pronunciation string."""
    text = pronunciation.strip()
    if not text:
        return 0
    moras = 0
    for idx, ch in enumerate(text):
        if ch in _SMALL_COMBO_KANA and idx > 0:
            continue
        moras += 1
    return moras


def load_and_validate_lexicon(csv_path: Path = DEFAULT_LEXICON_CSV) -> list[LexiconEntry]:
    """Load OpenJTalk/MeCab 15-column CSV and strictly validate mora & accent fields."""
    path = Path(csv_path).resolve()
    if not path.is_file():
        raise FileNotFoundError(f"Lexicon CSV not found: {path}")

    entries: list[LexiconEntry] = []
    seen_surfaces: set[str] = set()
    with path.open("r", encoding="utf-8", newline="") as handle:
        reader = csv.reader(handle)
        for line_no, row in enumerate(reader, start=1):
            if not row or (len(row) == 1 and not row[0].strip()):
                continue
            if row[0].lstrip().startswith("#"):
                continue
            if len(row) != 15:
                raise ValueError(
                    f"{path.name}:{line_no}: expected 15 OpenJTalk CSV columns, got {len(row)}"
                )
            surface = row[0].strip()
            if not surface:
                raise ValueError(f"{path.name}:{line_no}: empty surface form")
            if surface in seen_surfaces:
                raise ValueError(f"{path.name}:{line_no}: duplicate surface form '{surface}'")
            seen_surfaces.add(surface)

            left_id = int(row[1])
            right_id = int(row[2])
            cost = int(row[3])
            yomi = row[11].strip()
            pron = row[12].strip()
            accent_field = row[13].strip()
            accent_rule = row[14].strip()

            if "/" not in accent_field:
                raise ValueError(
                    f"{path.name}:{line_no}: invalid accent field '{accent_field}' (want 'A/M')"
                )
            accent_s, mora_s = accent_field.split("/", 1)
            accent_type = int(accent_s)
            mora_count = int(mora_s)
            computed_mora = count_katakana_mora(pron)
            if mora_count != computed_mora:
                raise ValueError(
                    f"{path.name}:{line_no} ({surface}): declared mora_count={mora_count} "
                    f"!= computed {computed_mora} for pronunciation '{pron}'"
                )
            if accent_type < 0 or accent_type > mora_count:
                raise ValueError(
                    f"{path.name}:{line_no} ({surface}): accent_type={accent_type} "
                    f"out of range [0, {mora_count}]"
                )

            entries.append(
                LexiconEntry(
                    surface=surface,
                    left_id=left_id,
                    right_id=right_id,
                    cost=cost,
                    pos=row[4],
                    pos1=row[5],
                    pos2=row[6],
                    pos3=row[7],
                    yomi=yomi,
                    pronunciation=pron,
                    accent_type=accent_type,
                    mora_count=mora_count,
                    accent_rule=accent_rule,
                )
            )
    return entries


def compile_user_dict(
    csv_path: Path = DEFAULT_LEXICON_CSV,
    output_dic_path: Path | None = None,
) -> dict[str, Any]:
    """Compile the CSV into an OpenJTalk `.dic` using pyopenjtalk if available."""
    entries = load_and_validate_lexicon(csv_path)
    src = Path(csv_path).resolve()
    dst = (output_dic_path or src.with_suffix(".dic")).resolve()

    try:
        import pyopenjtalk  # type: ignore[import-not-found]
    except Exception as exc:
        return {
            "status": "unsupported",
            "reason": f"pyopenjtalk not importable in current environment: {exc}",
            "csv_path": str(src),
            "dic_path": str(dst),
            "entry_count": len(entries),
        }

    dst.parent.mkdir(parents=True, exist_ok=True)
    if hasattr(pyopenjtalk, "mecab_dict_index"):
        pyopenjtalk.mecab_dict_index(str(src), str(dst))
    elif hasattr(pyopenjtalk, "create_user_dict"):
        pyopenjtalk.create_user_dict(str(src), str(dst))
    else:
        return {
            "status": "degraded",
            "reason": "pyopenjtalk exposes neither mecab_dict_index nor create_user_dict",
            "csv_path": str(src),
            "dic_path": str(dst),
            "entry_count": len(entries),
        }

    if not dst.is_file():
        raise RuntimeError(f"OpenJTalk user dict compilation produced no file at {dst}")
    return {
        "status": "supported",
        "csv_path": str(src),
        "dic_path": str(dst),
        "entry_count": len(entries),
        "size_bytes": dst.stat().st_size,
    }


def apply_user_dict(dic_path: Path) -> dict[str, Any]:
    """Activate a compiled OpenJTalk `.dic` in the current pyopenjtalk runtime."""
    dst = Path(dic_path).resolve()
    if not dst.is_file():
        raise FileNotFoundError(f"Compiled OpenJTalk user dict not found: {dst}")
    try:
        import pyopenjtalk  # type: ignore[import-not-found]
    except Exception as exc:
        return {
            "status": "unsupported",
            "reason": f"pyopenjtalk not importable: {exc}",
            "dic_path": str(dst),
        }

    if hasattr(pyopenjtalk, "update_global_jtalk_with_user_dict"):
        pyopenjtalk.update_global_jtalk_with_user_dict(str(dst))
        return {"status": "supported", "dic_path": str(dst)}
    return {
        "status": "degraded",
        "reason": "pyopenjtalk.update_global_jtalk_with_user_dict not available",
        "dic_path": str(dst),
    }


def verify_lexicon_samples(
    csv_path: Path = DEFAULT_LEXICON_CSV,
    output_dic_path: Path | None = None,
) -> dict[str, Any]:
    """Compile, activate, and compare pyopenjtalk readings before/after user dict."""
    compile_res = compile_user_dict(csv_path=csv_path, output_dic_path=output_dic_path)
    if compile_res["status"] != "supported":
        return compile_res

    import pyopenjtalk  # type: ignore[import-not-found]

    probes = [
        "そう、私です。灰の魔女イレイナです。",
        "フラン先生とサヤとアムネシアとロベリアへ旅に出ます。",
        "魔女の旅々、ニケの冒険譚と魔法統括協会の魔導書。",
    ]
    before = {text: pyopenjtalk.g2p(text, kana=True) for text in probes}
    apply_res = apply_user_dict(Path(compile_res["dic_path"]))
    if apply_res["status"] != "supported":
        return {**compile_res, "apply": apply_res}
    after = {text: pyopenjtalk.g2p(text, kana=True) for text in probes}
    return {
        "status": "supported",
        "entry_count": compile_res["entry_count"],
        "dic_path": compile_res["dic_path"],
        "probes": [
            {"text": text, "before_kana": before[text], "after_kana": after[text]}
            for text in probes
        ],
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Validate & compile Elaina OpenJTalk user dict")
    parser.add_argument("--csv", type=Path, default=DEFAULT_LEXICON_CSV)
    parser.add_argument("--out-dic", type=Path, default=None)
    parser.add_argument("--verify", action="store_true")
    args = parser.parse_args(argv)

    if args.verify:
        result = verify_lexicon_samples(csv_path=args.csv, output_dic_path=args.out_dic)
    else:
        result = compile_user_dict(csv_path=args.csv, output_dic_path=args.out_dic)
    print(json.dumps(result, ensure_ascii=False, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
