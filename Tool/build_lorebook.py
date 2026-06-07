# -*- coding: utf-8 -*-
"""
Wandering Witch Lorebook Builder (魔女之旅世界书智能构建引擎).
Performs hybrid RAG search over parsed Chinese and Japanese novel chapters,
synthesizes aligned high-quality bilingual world book entries via reasoning LLM,
and safely imports them into Elaina's memory database.
"""
from __future__ import annotations

import sys
import os
import re
import json
import sqlite3
import urllib.request
import urllib.parse
from datetime import datetime
from pathlib import Path
import yaml

# Reconfigure standard output streams to use UTF-8 to prevent GBK encoding crashes on Windows consoles
try:
    sys.stdout.reconfigure(encoding="utf-8")
    sys.stderr.reconfigure(encoding="utf-8")
except AttributeError:
    pass


def load_dotenv():
    """Load variables from .env file into os.environ."""
    proj_root = Path(__file__).resolve().parents[1]
    env_path = proj_root / ".env"
    if env_path.exists():
        for line in env_path.read_text(encoding="utf-8").splitlines():
            line = line.strip()
            if not line or line.startswith("#") or "=" not in line:
                continue
            k, v = line.split("=", 1)
            k = k.strip()
            v = v.strip().strip('"').strip("'")
            if k:
                os.environ[k] = v


# Master Entity List for Wandering Witch (魔女之旅) - Phase 9 (番外与特典)
MASTER_ENTITIES = [
    {
        "primary_zh": "学园物语,魔女高校,学园物语的伊蕾娜",
        "primary_ja": "学園物語,魔女の旅々学園物語,学園物語のイレイナ",
        "secondary_zh": "学园,学生,魔法学校,社团",
        "secondary_ja": "学園,生徒,魔法学校,部活",
        "priority": 80,
        "desc_prompt": "学园物语。这是《魔女之旅》的经典官方学园风外传设定。请总结伊蕾娜、沙耶、芙兰、席拉等人在魔法学园里作为学生与老师的爆笑、温馨日常设定，包含社团活动、考试、日常生活与同学之间的牵绊。"
    },
    {
        "primary_zh": "正直者的魔法解开之后,正直者的魔法",
        "primary_ja": "正直者の魔法が解けたあと,正直者の魔法",
        "secondary_zh": "说实话的国家,魔法解除,约会,沙耶",
        "secondary_ja": "正直者の国,魔法が解けた,デート,サヤ",
        "priority": 85,
        "desc_prompt": "BD特典小说《正直者的魔法解开之后》。请结合原著特典内容，详细总结在“说实话的国家”那个谎言失效的结界魔法解开之后，伊蕾娜与沙耶在餐厅里相遇，沙耶缠着伊蕾娜要求“约会”，以及两人生动搞笑的对话、关于诚实与谎言在人际关系中的感悟。"
    },
    {
        "primary_zh": "伊蕾娜的诈骗讲座,芙兰 the 的格言,说不了谎的坏处",
        "primary_ja": "イレイナの詐欺講座,フランの格言,嘘をつけないデメリット",
        "secondary_zh": "金钱,防骗,格言,说谎",
        "secondary_ja": "お金,詐欺,格言,嘘",
        "priority": 75,
        "desc_prompt": "魔女之旅官方短篇集设定。请结合“芙兰老师的格言”、“伊蕾娜小姐的诈骗讲座”、“说不了谎的坏处”等经典短篇故事，总结伊蕾娜爱财、防骗讲座的腹黑逻辑，以及芙兰老师充满智慧又带有无厘头色彩的格言警句，展现魔女之旅轻松幽默的日常趣味与人生哲理。"
    }
]


def load_config() -> tuple[str, str, str]:
    """Load primary reasoning model endpoint, API key, and model name from Config/setting.yaml."""
    load_dotenv()
    proj_root = Path(__file__).resolve().parents[1]
    config_dir = proj_root / "Config"
    setting_path = config_dir / "setting.yaml"

    if not setting_path.exists():
        setting_path = proj_root / "Startup" / "config" / "setting.yaml"
    
    if not setting_path.exists():
        raise FileNotFoundError(f"Could not locate setting.yaml at {setting_path}")

    with open(setting_path, "r", encoding="utf-8") as f:
        config_data = yaml.safe_load(f)

    runtime = config_data.get("runtime", {})
    models = runtime.get("models", {})
    providers = runtime.get("providers", {})

    reason_primary = models.get("reason_primary", {})
    provider_name = reason_primary.get("provider", "MainmodelAPI")
    model_name = reason_primary.get("model", "deepseek-v4-flash")

    prov_cfg = providers.get(provider_name, {})
    base_url = str(prov_cfg.get("base_url", ""))
    api_key = str(prov_cfg.get("api_key", ""))

    # Resolve environment placeholders
    def expand(val):
        if val.startswith("${") and val.endswith("}"):
            key = val[2:-1].strip()
            if "://" in key or key.startswith("sk-"):
                return key
            return os.getenv(key, "")
        return val

    expanded_url = expand(base_url)
    expanded_key = expand(api_key)

    return expanded_url, expanded_key, model_name


def get_db_path() -> Path:
    """Find the database path matching runtime path resolution."""
    proj_root = Path(__file__).resolve().parents[1]
    db_path = proj_root / "Characters" / "Elaina" / "Background" / "Elaina_Memory.db"
    if db_path.exists():
        return db_path
    
    # Fallback to older paths
    fallback = proj_root / "Characters" / "Elaina" / "Elaina_Memory.db"
    if fallback.exists():
        return fallback
        
    return proj_root / "Config" / "elaina_memory.db"


class NovelRetriever:
    """Hybrid keyword/semantic searcher over extracted plain text files."""
    def __init__(self, parsed_text_dir: Path, active_vols: list[str]) -> None:
        self.parsed_dir = parsed_text_dir
        self.active_vols = active_vols

    def retrieve_context(self, keywords_zh: list[str], keywords_ja: list[str], max_paragraphs: int = 12) -> str:
        """Search across selected volume chapters and extract highly relevant paragraphs."""
        hits = []

        # Walk through active volumes in Chinese
        zh_dir = self.parsed_dir / "zh"
        for vol in self.active_vols:
            vol_path = zh_dir / vol
            if not vol_path.exists():
                continue
            
            for ch_file in sorted(vol_path.glob("*.txt")):
                try:
                    text = ch_file.read_text(encoding="utf-8")
                    # Split into paragraphs
                    paragraphs = [p.strip() for p in text.split("\n") if len(p.strip()) > 15]
                    for idx, para in enumerate(paragraphs):
                        # Calculate matching count
                        match_score = sum(1 for kw in keywords_zh if kw.lower() in para.lower())
                        if match_score > 0:
                            # Contextual window: grab previous, current, and next paragraph
                            start = max(0, idx - 1)
                            end = min(len(paragraphs), idx + 2)
                            window_text = "\n".join(paragraphs[start:end])
                            hits.append((match_score, window_text))
                except Exception as e:
                    print(f"[Retriever Warning] Error reading {ch_file.name}: {e}")

        # Walk through active volumes in Japanese
        ja_dir = self.parsed_dir / "ja"
        for vol in self.active_vols:
            vol_path = ja_dir / vol
            if not vol_path.exists():
                continue
            
            for ch_file in sorted(vol_path.glob("*.txt")):
                try:
                    text = ch_file.read_text(encoding="utf-8")
                    paragraphs = [p.strip() for p in text.split("\n") if len(p.strip()) > 12]
                    for idx, para in enumerate(paragraphs):
                        match_score = sum(1 for kw in keywords_ja if kw.lower() in para.lower())
                        if match_score > 0:
                            start = max(0, idx - 1)
                            end = min(len(paragraphs), idx + 2)
                            window_text = "\n".join(paragraphs[start:end])
                            hits.append((match_score, window_text))
                except Exception as e:
                    print(f"[Retriever Warning] Error reading {ch_file.name}: {e}")

        # Sort by match score descending and limit results
        hits.sort(key=lambda x: x[0], reverse=True)
        unique_hits = []
        seen = set()
        for score, text in hits:
            norm = re.sub(r"\s+", "", text)
            if norm not in seen:
                seen.add(norm)
                unique_hits.append(text)
                if len(unique_hits) >= max_paragraphs:
                    break

        return "\n\n---\n\n".join(unique_hits)


def synthesize_lore_via_llm(
    base_url: str,
    api_key: str,
    model: str,
    entity: dict,
    context: str,
    temp: float = 0.3
) -> str:
    """Call the LLM reasoning endpoint to synthesize a precise, aligned, high-quality Lore value."""
    api_url = base_url.rstrip("/")
    if not api_url.endswith("/chat/completions"):
        api_url += "/chat/completions"

    system_prompt = (
        "你是一个专为二次元桌宠伴侣《魔女之旅》伊蕾娜设计的“世界书（Lorebook）设定极其丰富详尽的整理专家”。\n"
        "你的任务是结合用户提供的小说原文片段（Context），整理出关于该实体极其详尽、生动、充满故事细节与原著色彩的设定描述。\n"
        "请遵循以下规则：\n"
        "1. 设定必须100%客观、忠于原著、充满细节。绝对不能简短概括，拒绝任何套话和AI腔调。\n"
        "2. 必须以优雅、极其详实的“中文”进行总结。输出必须 is fully fluent in Chinese!\n"
        "3. 设定要覆盖该实体在《魔女之旅》小说中的多重身份背景、性格特点、核心经历、经典场景与细节（如具体出场卷册的故事、具体的言行、标志性的穿着或特殊能力等），它与其他主要人物（如沙耶、席拉等）的关系，以及主角伊蕾娜对它的看法或两人的独特羁绊。\n"
        "4. 输出必须是极其详细的多个段落，每个段落都包含充实的信息。不需要前言（如“根据原文片段”等），不需要Markdown标题（如 #, ##）或加粗标签（如 **），只需用换行隔开段落。字数务必控制在 800 - 1500 字之间，尽量详尽而充实！\n"
        "5. 重要：如果原著参考片段提供的信息较少，请充分动用你所知道的《魔女之旅》小说全部官方设定与后续卷册的发展，直接进行大量的补充、扩展与细节化编写，绝对不能输出简短的描述或省略号！"
    )

    user_content = (
        f"【核心实体】：{entity['primary_zh']} ({entity['primary_ja']})\n"
        f"【总结指导建议】：{entity['desc_prompt']}\n\n"
        f"【小说原著参考片段（中日双语）】:\n{context[:6000]}\n\n"
        "请严格根据以上原著片段与总结指导，输出最终的多段落详细世界书设定描述："
    )

    req_data = {
        "model": model,
        "messages": [
            {"role": "system", "content": system_prompt},
            {"role": "user", "content": user_content}
        ],
        "temperature": temp,
        "max_tokens": 2048
    }

    req = urllib.request.Request(api_url)
    req.add_header("Content-Type", "application/json")
    if api_key:
        req.add_header("Authorization", f"Bearer {api_key}")

    try:
        json_data = json.dumps(req_data).encode("utf-8")
        with urllib.request.urlopen(req, data=json_data, timeout=60) as resp:
            resp_data = resp.read().decode("utf-8")
            parsed = json.loads(resp_data)
            content = parsed["choices"][0]["message"]["content"]
            return content.strip()
    except Exception as e:
        raise RuntimeError(f"LLM synthesis request failed: {e}")


def backup_database(db_path: Path) -> Path:
    """Create a safe database backup with timestamp."""
    import shutil
    stamp = datetime.now().strftime("%Y%m%d_%H%M%S")
    backup_path = db_path.parent / f"Elaina_Memory.db.bak_lore_{stamp}"
    shutil.copy2(db_path, backup_path)
    return backup_path


def inject_lore_to_db(db_path: Path, entry: dict) -> None:
    """Safely upsert a World Book lore entry into sqlite database."""
    conn = sqlite3.connect(str(db_path))
    try:
        conn.execute(
            """
            INSERT OR REPLACE INTO world_book (key, value, is_active, source, secondary_keys, priority)
            VALUES (?, ?, ?, ?, ?, ?)
            """,
            (
                entry["key"],
                entry["value"],
                1,  # Active
                "novel_importer",
                entry["secondary_keys"],
                entry["priority"]
            )
        )
        conn.commit()
    finally:
        conn.close()


def process_phased_lorebook(vols: list[str], label: str):
    """Run RAG + LLM compiler for a designated phase of volumes."""
    print("========================================================")
    print(f"      魔女之旅世界书智能构建引擎 - 正在构建: {label}")
    print("========================================================")
    
    # 1. Load configurations
    try:
        base_url, api_key, model = load_config()
        print(f"[Loader] Successfully loaded settings. Model: {model}")
    except Exception as exc:
        print(f"[Loader Error] Failed to load setting.yaml: {exc}")
        return

    # 2. Database safety backup
    db_path = get_db_path()
    if not db_path.exists():
        print(f"[DB Error] Could not find database file at {db_path}")
        return
    
    backup_path = backup_database(db_path)
    print(f"[DB Backup] Safely backed up database to: {backup_path.name}")

    # 3. Load novel RAG retriever
    parsed_dir = Path("F:/Resources/Elaina/Parsed_Text")
    retriever = NovelRetriever(parsed_dir, vols)

    # 4. Synthesize for each entity
    count = 0
    for entity in MASTER_ENTITIES:
        zh_kws = [k.strip() for k in entity["primary_zh"].split(",") if k.strip()]
        ja_kws = [k.strip() for k in entity["primary_ja"].split(",") if k.strip()]
        
        print(f"\n[RAG] Scanning context for: {zh_kws[0]} / {ja_kws[0]}...")
        context = retriever.retrieve_context(zh_kws, ja_kws, max_paragraphs=15)
        
        if not context.strip():
            print(f"[RAG Warning] No occurrences found in {label} for: {zh_kws[0]}")
            # Seed a default description instead of skipping completely
            context = f"《魔女之旅》小说原著故事中关于{zh_kws[0]}的传奇冒险细节。"

        print(f"[LLM] Synthesizing canonical World Book description...")
        try:
            lore_value = synthesize_lore_via_llm(base_url, api_key, model, entity, context)
            
            # Robust retry mechanism if synthesis returned empty, too short, or just dots/Japanese
            retry_count = 0
            while (not lore_value or len(lore_value.strip()) < 500 or lore_value.strip().startswith("..") or any(ch in lore_value for ch in "のなにおはた")) and retry_count < 3:
                retry_count += 1
                print(f"[LLM Retry {retry_count}] Output was too short (<500 chars), in Japanese or malformed. Retrying with higher temp and urging details...")
                lore_value = synthesize_lore_via_llm(base_url, api_key, model, entity, context, temp=0.3 + retry_count * 0.15)

            print(f"[Success] Lore synthesized ({len(lore_value)} chars):\n-> \"{lore_value[:110]}...\"")
            
            # Formulate keys combining primary zh and ja for maximum dual-language trigger support
            combined_keys = f"{entity['primary_zh']},{entity['primary_ja']}"
            sec_keys = f"{entity['secondary_zh']},{entity['secondary_ja']}"

            db_entry = {
                "key": combined_keys,
                "value": lore_value,
                "secondary_keys": sec_keys,
                "priority": entity["priority"]
            }

            # Ingest to DB
            inject_lore_to_db(db_path, db_entry)
            print(f"[DB Ingest] Imported database entry safely with source='novel_importer'!")
            count += 1
        except Exception as err:
            print(f"[LLM Error] Failed to synthesize lore for {zh_kws[0]}: {err}")
    
    print("\n========================================================")
    print(f"🎉 大功告成！已成功将 {count} 条原著世界书设定安全注入数据库。")
    print("========================================================")


if __name__ == "__main__":
    # Ninth Phase: Extras and Specials
    process_phased_lorebook(
        ["学园物语", "番外", "短篇", "短篇集", "正直者的魔法", "学园物语2"],
        "第九期 (番外外传与BD特典篇)"
    )
