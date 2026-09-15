# -*- coding: utf-8 -*-
"""
EPUB Text Parser & Extractor for Wandering Witch (魔女之旅) Novels.
Extracts clean, formatted plain text chapter by chapter from EPUB files without any external dependencies.
"""
from __future__ import annotations

import os
import re
import zipfile
import html
import xml.etree.ElementTree as ET
from pathlib import Path

# Namespaces for parsing OPF XML
NS = {
    "container": "urn:oasis:names:tc:opendocument:xmlns:container",
    "opf": "http://www.idpf.org/2007/opf",
    "xhtml": "http://www.w3.org/1999/xhtml"
}


def clean_html_tags(html_content: str) -> str:
    """Strip all HTML tags and resolve XML/HTML character entities."""
    # Remove script and style blocks
    content = re.sub(r"<(script|style)[^>]*>.*?</\1>", "", html_content, flags=re.DOTALL | re.IGNORECASE)
    # Replace common block elements with newlines to preserve spacing
    content = re.sub(r"</?(p|div|br|h1|h2|h3|h4|h5|h6|li|tr)[^>]*>", "\n", content, flags=re.IGNORECASE)
    # Remove all other HTML tags
    content = re.sub(r"<[^>]+>", "", content)
    # Unescape HTML entities
    content = html.unescape(content)
    # Clean up whitespace
    lines = []
    for line in content.split("\n"):
        line_str = line.strip()
        if line_str:
            lines.append(line_str)
    return "\n".join(lines)


class EpubParser:
    def __init__(self, epub_path: Path) -> None:
        self.epub_path = epub_path

    def extract_chapters(self) -> list[dict[str, str]]:
        """Extract clean text files grouped by reading order from EPUB.
        
        Returns a list of dicts: [{"name": filename, "text": clean_text}, ...]
        """
        if not self.epub_path.exists():
            raise FileNotFoundError(f"EPUB file not found: {self.epub_path}")

        chapters = []
        with zipfile.ZipFile(self.epub_path, "r") as zf:
            # 1. Parse META-INF/container.xml to find the root OPF file path
            try:
                container_data = zf.read("META-INF/container.xml")
                root = ET.fromstring(container_data)
                rootfile = root.find(".//container:rootfile", NS)
                if rootfile is None:
                    rootfile = root.find(".//rootfile")
                
                if rootfile is None or "full-path" not in rootfile.attrib:
                    raise ValueError("Could not find full-path of OPF file in container.xml")
                
                opf_path_str = rootfile.attrib["full-path"]
            except Exception as exc:
                # Fallback: scan zip for .opf file
                opf_files = [name for name in zf.namelist() if name.endswith(".opf")]
                if not opf_files:
                    raise RuntimeError(f"Could not parse container.xml or find OPF file in EPUB: {exc}")
                opf_path_str = opf_files[0]

            opf_path = Path(opf_path_str)
            opf_parent = opf_path.parent

            # 2. Parse the OPF file manifest and spine
            opf_data = zf.read(opf_path_str)
            opf_root = ET.fromstring(opf_data)

            # Map manifest item IDs to zip filenames
            manifest_items = {}
            manifest = opf_root.find("opf:manifest", NS)
            if manifest is None:
                manifest = opf_root.find("manifest")
            
            if manifest is not None:
                for item in manifest.findall("opf:item", NS) or manifest.findall("item"):
                    item_id = item.attrib.get("id")
                    href = item.attrib.get("href")
                    if item_id and href:
                        # Unquote URL-encoded filenames if any
                        import urllib.parse
                        decoded_href = urllib.parse.unquote(href)
                        # Resolve path relative to OPF file location
                        full_href = (opf_parent / decoded_href).as_posix().lstrip("/")
                        manifest_items[item_id] = full_href

            # Read HTML files in reading order from spine
            spine = opf_root.find("opf:spine", NS)
            if spine is None:
                spine = opf_root.find("spine")
            
            if spine is not None:
                for itemref in spine.findall("opf:itemref", NS) or spine.findall("itemref"):
                    idref = itemref.attrib.get("idref")
                    file_path = manifest_items.get(idref)
                    if file_path and file_path in zf.namelist():
                        try:
                            html_bytes = zf.read(file_path)
                            # Detect encoding, default to utf-8
                            html_str = html_bytes.decode("utf-8", errors="ignore")
                            clean_text = clean_html_tags(html_str)
                            if clean_text.strip():
                                chapters.append({
                                    "file_id": idref,
                                    "file_path": file_path,
                                    "text": clean_text
                                })
                        except Exception as e:
                            print(f"[EpubParser Warning] Failed to parse chapter {idref}: {e}")
        return chapters


def process_all_novels(src_dir: Path, out_dir: Path, is_japanese: bool = False) -> int:
    """Parse all EPUB novels in src_dir and save clean text files to out_dir."""
    src_dir = Path(src_dir)
    out_dir = Path(out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    
    epub_files = list(src_dir.glob("*.epub"))
    if not epub_files:
        print(f"[EpubParser] No EPUB files found in {src_dir}")
        return 0

    count = 0
    for epub_file in sorted(epub_files):
        print(f"[EpubParser] Processing {epub_file.name}...")
        try:
            # Determine volume name
            if is_japanese:
                # Match e.g. 魔女の旅々_Vol01.epub -> vol01
                match = re.search(r"Vol(\d+)", epub_file.name, re.IGNORECASE)
                if match:
                    vol_name = f"vol{match.group(1)}"
                else:
                    # Fallback on filename without ext
                    vol_name = epub_file.stem.replace("魔女の旅々_", "").lower()
            else:
                # Match e.g. 1.epub -> vol01
                match = re.search(r"^(\d+)", epub_file.name)
                if match:
                    vol_num = int(match.group(1))
                    vol_name = f"vol{vol_num:02d}"
                else:
                    vol_name = epub_file.stem.lower()

            parser = EpubParser(epub_file)
            chapters = parser.extract_chapters()
            
            vol_out = out_dir / vol_name
            vol_out.mkdir(parents=True, exist_ok=True)

            for idx, ch in enumerate(chapters, start=1):
                ch_filename = f"chapter_{idx:03d}.txt"
                ch_path = vol_out / ch_filename
                ch_path.write_text(ch["text"], encoding="utf-8")
            
            print(f"[EpubParser] Extracted {len(chapters)} chapters to {vol_out.relative_to(out_dir.parent)}")
            count += 1
        except Exception as exc:
            print(f"[EpubParser Error] Failed to process {epub_file.name}: {exc}")
    return count


if __name__ == "__main__":
    import sys
    
    # Local novel assets are external to the repository and configurable.
    resources_root = Path(os.environ.get("ELAINA_RESOURCES_DIR", r"E:\Resources\Elaina"))
    zh_src = resources_root / "魔女之旅-中文小说"
    ja_src = resources_root / "魔女の旅々-日语小说"
    parsed_root = Path(
        os.environ.get("ELAINA_PARSED_TEXT_DIR", str(resources_root / "Parsed_Text"))
    )
    zh_out = parsed_root / "zh"
    ja_out = parsed_root / "ja"

    print("========================================================")
    print("         魔女之旅小说文本全自动提取处理引擎")
    print("========================================================")
    
    zh_count = process_all_novels(zh_src, zh_out, is_japanese=False)
    print(f"-> 成功提取中文小说: {zh_count} 本")

    ja_count = process_all_novels(ja_src, ja_out, is_japanese=True)
    print(f"-> 成功提取日文小说: {ja_count} 本")
    
    print(f"\n[EpubParser] 处理全部完成！文本已保存在 {parsed_root} 中。")
