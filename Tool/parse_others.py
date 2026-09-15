# -*- coding: utf-8 -*-
"""
Parser for extra novels and PDF specials.
Parses extra EPUB novels in '其他' directory and extracts text from BD Special PDF.
"""
from __future__ import annotations

import os
import sys
import re
from pathlib import Path
import fitz  # PyMuPDF

# Reconfigure stdout for utf-8
try:
    sys.stdout.reconfigure(encoding="utf-8")
except AttributeError:
    pass

# Import the EpubParser from epub_parser
sys.path.append(str(Path(__file__).resolve().parent))
from epub_parser import EpubParser


def extract_pdf(pdf_path: Path, out_txt_path: Path) -> bool:
    """Extract text from PDF using PyMuPDF and write to a txt file."""
    print(f"[PDF Extract] Extracting from {pdf_path.name}...")
    try:
        doc = fitz.open(pdf_path)
        text_list = []
        for page in doc:
            text_list.append(page.get_text())
        
        full_text = "\n".join(text_list)
        out_txt_path.parent.mkdir(parents=True, exist_ok=True)
        out_txt_path.write_text(full_text, encoding="utf-8")
        print(f"[PDF Extract] Success! Written to {out_txt_path.name}")
        return True
    except Exception as exc:
        print(f"[PDF Extract Error] Failed to parse PDF: {exc}")
        return False


def main():
    resources_root = Path(os.environ.get("ELAINA_RESOURCES_DIR", r"E:\Resources\Elaina"))
    parsed_root = Path(
        os.environ.get("ELAINA_PARSED_TEXT_DIR", str(resources_root / "Parsed_Text"))
    )

    # Define source paths
    zh_other_dir = resources_root / "魔女之旅-中文小说" / "其他"
    ja_root_dir = resources_root / "魔女の旅々-日语小说"
    
    # 1. Parse BD Special PDF (正直者の魔法)
    pdf_path = ja_root_dir / "魔女の旅々_BD特典_正直者の魔法.pdf"
    if pdf_path.exists():
        out_pdf_txt = parsed_root / "ja" / "正直者的魔法" / "chapter_001.txt"
        extract_pdf(pdf_path, out_pdf_txt)
    else:
        print(f"[PDF Warning] BD Special PDF not found at {pdf_path}")

    # 2. Parse EPUBs
    epub_mappings = [
        # Source file path, output dir name, language
        (zh_other_dir / "学园物语.epub", "学园物语", "zh"),
        (zh_other_dir / "番外.epub", "番外", "zh"),
        (zh_other_dir / "短篇.epub", "短篇", "zh"),
        (zh_other_dir / "短篇集.epub", "短篇集", "zh"),
        (ja_root_dir / "魔女の旅々_学園物語.epub", "学园物语", "ja"),
        (zh_other_dir / "魔女の旅々 学園物語２ 日文版.epub", "学园物语2", "ja")
    ]

    for src_path, target_name, lang in epub_mappings:
        if not src_path.exists():
            print(f"[EPUB Warning] Source file not found: {src_path}")
            continue
        
        print(f"[EPUB Extract] Parsing {src_path.name}...")
        try:
            parser = EpubParser(src_path)
            chapters = parser.extract_chapters()
            
            vol_out = parsed_root / lang / target_name
            vol_out.mkdir(parents=True, exist_ok=True)
            
            for idx, ch in enumerate(chapters, start=1):
                ch_filename = f"chapter_{idx:03d}.txt"
                ch_path = vol_out / ch_filename
                ch_path.write_text(ch["text"], encoding="utf-8")
                
            print(f"[EPUB Extract] Successfully extracted {len(chapters)} chapters to {vol_out.relative_to(parsed_root)}")
        except Exception as exc:
            print(f"[EPUB Extract Error] Failed to process {src_path.name}: {exc}")


if __name__ == "__main__":
    main()
