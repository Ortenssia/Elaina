# -*- coding: utf-8 -*-
"""
Vertical Text Reconstructor for BD Special PDF (正直者の魔法が解けたあと).
Groups vertical columns and sorts from right to left to reconstruct Japanese narrative layout correctly.
"""
from __future__ import annotations

import sys
import os
from pathlib import Path
import fitz  # PyMuPDF

# Reconfigure standard output
try:
    sys.stdout.reconfigure(encoding="utf-8")
except AttributeError:
    pass


def reconstruct_pdf_vtext(pdf_path: Path, out_txt_path: Path):
    print(f"[V-Reconstruct] Parsing PDF at {pdf_path}...")
    doc = fitz.open(pdf_path)
    full_text_pages = []
    
    for p_idx in range(len(doc)):
        page = doc[p_idx]
        blocks = [b for b in page.get_text("blocks") if b[6] == 0]
        if not blocks:
            continue
            
        columns = []
        for b in blocks:
            t_clean = b[4].strip()
            # Filter out isolated page numbers at the bottom
            if t_clean.isdigit() and b[1] > 460:
                continue
            
            x_center = (b[0] + b[2]) / 2
            found = False
            for col in columns:
                col_x_center = sum((c[0] + c[2]) / 2 for c in col) / len(col)
                if abs(x_center - col_x_center) < 8:
                    col.append(b)
                    found = True
                    break
            if not found:
                columns.append([b])
        
        # Sort columns from right to left (descending X coordinate)
        columns.sort(key=lambda col: sum((c[0] + c[2]) / 2 for c in col) / len(col), reverse=True)
        
        page_lines = []
        for col in columns:
            col.sort(key=lambda b: b[1])  # sort by y0 ascending
            col_text = "".join(b[4].replace("\n", "") for b in col)
            if col_text.strip():
                page_lines.append(col_text)
                
        if page_lines:
            # We group the page text
            full_text_pages.append(f"--- Page {p_idx} ---\n" + "\n".join(page_lines))
            
    out_txt_path.parent.mkdir(parents=True, exist_ok=True)
    out_txt_path.write_text("\n\n".join(full_text_pages), encoding="utf-8")
    print(f"[V-Reconstruct] Successfully parsed {len(full_text_pages)} pages. Output written to {out_txt_path.name}")


def main():
    resources_root = Path(os.environ.get("ELAINA_RESOURCES_DIR", r"E:\Resources\Elaina"))
    parsed_root = Path(
        os.environ.get("ELAINA_PARSED_TEXT_DIR", str(resources_root / "Parsed_Text"))
    )
    pdf_path = resources_root / "魔女の旅々-日语小说" / "魔女の旅々_BD特典_正直者の魔法.pdf"
    out_txt_path = parsed_root / "ja" / "正直者的魔法" / "chapter_001.txt"
        
    if pdf_path.exists():
        reconstruct_pdf_vtext(pdf_path, out_txt_path)
    else:
        print(f"[Error] PDF file not found at {pdf_path}")


if __name__ == "__main__":
    main()
