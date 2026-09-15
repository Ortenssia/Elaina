# -*- coding: utf-8 -*-
"""Build a review-only World Book draft from parsed Wandering Witch novels.

This tool deliberately has no database access. Generated text is untrusted and
is written under ``Tool/build/lorebook_drafts``. A human must verify evidence,
edit the entry to the canonical size/shape, and copy approved entries into
``Characters/Elaina/World/Canon/world_book.yaml``. Runtime bootstrap only loads
that reviewed canonical manifest.
"""
from __future__ import annotations

import argparse
import json
import os
import re
import sys
import urllib.request
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

import yaml

try:
    sys.stdout.reconfigure(encoding="utf-8")
    sys.stderr.reconfigure(encoding="utf-8")
except AttributeError:
    pass

PROJECT_ROOT = Path(__file__).resolve().parents[1]
DEFAULT_PARSED_TEXT_DIR = Path(
    os.environ.get("ELAINA_PARSED_TEXT_DIR", r"E:\Resources\Elaina\Parsed_Text")
)
DEFAULT_DRAFT_PATH = (
    PROJECT_ROOT / "Tool" / "build" / "lorebook_drafts" / "elaina.generated.yaml"
)
CANON_PATH = (
    PROJECT_ROOT
    / "Characters"
    / "Elaina"
    / "World"
    / "Canon"
    / "world_book.yaml"
)
MAX_CANON_VALUE_CHARS = 1_200

# This is a curation queue, not canon. Add or remove entities here before a
# manual evidence-review run.
DRAFT_ENTITIES: list[dict[str, Any]] = [
    {
        "id": "academy_stories",
        "primary_zh": "学园物语,魔女高校,学园物语的伊蕾娜",
        "primary_ja": "学園物語,魔女の旅々学園物語,学園物語のイレイナ",
        "secondary_zh": "学园,学生,魔法学校,社团",
        "secondary_ja": "学園,生徒,魔法学校,部活",
        "priority": 80,
        "guidance": "整理官方学园外传的身份、关系和明确发生过的事件。",
    },
    {
        "id": "honest_magic_afterward",
        "primary_zh": "正直者的魔法解开之后,正直者的魔法",
        "primary_ja": "正直者の魔法が解けたあと,正直者の魔法",
        "secondary_zh": "说实话的国家,魔法解除,约会,沙耶",
        "secondary_ja": "正直者の国,魔法が解けた,デート,サヤ",
        "priority": 85,
        "guidance": "整理特典中结界解除后伊蕾娜与沙耶的相遇和对话。",
    },
    {
        "id": "humorous_short_stories",
        "primary_zh": "伊蕾娜的诈骗讲座,芙兰的格言,说不了谎的坏处",
        "primary_ja": "イレイナの詐欺講座,フランの格言,嘘をつけないデメリット",
        "secondary_zh": "金钱,防骗,格言,说谎",
        "secondary_ja": "お金,詐欺,格言,嘘",
        "priority": 75,
        "guidance": "整理短篇中可由原文直接支持的幽默事件和人物表现。",
    },
]


def load_dotenv() -> None:
    """Load simple KEY=VALUE entries without logging secrets."""
    env_path = PROJECT_ROOT / ".env"
    if not env_path.exists():
        return
    for raw_line in env_path.read_text(encoding="utf-8").splitlines():
        line = raw_line.strip()
        if not line or line.startswith("#") or "=" not in line:
            continue
        key, value = line.split("=", 1)
        key = key.strip()
        if key:
            os.environ.setdefault(key, value.strip().strip('"').strip("'"))


def _expand_env(value: str) -> str:
    value = value.strip()
    match = re.fullmatch(r"\$\{([A-Za-z_][A-Za-z0-9_]*)\}", value)
    return os.environ.get(match.group(1), "") if match else value


def load_model_config() -> tuple[str, str, str]:
    """Load the configured reasoning route without exposing its credential."""
    load_dotenv()
    setting_path = PROJECT_ROOT / "Config" / "setting.yaml"
    if not setting_path.exists():
        setting_path = PROJECT_ROOT / "Startup" / "config" / "setting.yaml"
    if not setting_path.exists():
        raise FileNotFoundError("Config/setting.yaml is required for draft synthesis")

    config = yaml.safe_load(setting_path.read_text(encoding="utf-8")) or {}
    runtime = config.get("runtime") or {}
    models = runtime.get("models") or {}
    providers = runtime.get("providers") or {}
    route = models.get("reason_primary") or {}
    provider_name = str(route.get("provider") or "").strip()
    model_name = str(route.get("model") or "").strip()
    provider = providers.get(provider_name) or {}
    base_url = _expand_env(str(provider.get("base_url") or ""))
    api_key = _expand_env(str(provider.get("api_key") or ""))
    if not base_url or not model_name:
        raise ValueError("reason_primary must provide a non-empty provider URL and model")
    return base_url, api_key, model_name


class NovelRetriever:
    """Deterministic keyword retrieval over local parsed Chinese/Japanese text."""

    def __init__(self, parsed_text_dir: Path, active_volumes: list[str]) -> None:
        self.parsed_dir = parsed_text_dir
        self.active_volumes = active_volumes

    def retrieve(
        self,
        keywords_zh: list[str],
        keywords_ja: list[str],
        max_paragraphs: int = 12,
    ) -> tuple[str, list[str]]:
        hits: list[tuple[int, str, str]] = []
        for language, keywords, min_chars in (
            ("zh", keywords_zh, 15),
            ("ja", keywords_ja, 12),
        ):
            for volume in self.active_volumes:
                volume_path = self.parsed_dir / language / volume
                if not volume_path.exists():
                    continue
                for chapter_path in sorted(volume_path.glob("*.txt")):
                    try:
                        paragraphs = [
                            paragraph.strip()
                            for paragraph in chapter_path.read_text(encoding="utf-8").splitlines()
                            if len(paragraph.strip()) > min_chars
                        ]
                    except (OSError, UnicodeError) as error:
                        print(f"[retrieval warning] {chapter_path}: {error}")
                        continue
                    for index, paragraph in enumerate(paragraphs):
                        score = sum(
                            1 for keyword in keywords if keyword.casefold() in paragraph.casefold()
                        )
                        if score:
                            window = "\n".join(
                                paragraphs[max(0, index - 1) : min(len(paragraphs), index + 2)]
                            )
                            source = chapter_path.relative_to(self.parsed_dir).as_posix()
                            hits.append((score, source, window))

        hits.sort(key=lambda hit: (-hit[0], hit[1], hit[2]))
        contexts: list[str] = []
        sources: list[str] = []
        seen: set[str] = set()
        for _, source, excerpt in hits:
            normalized = re.sub(r"\s+", "", excerpt)
            if normalized in seen:
                continue
            seen.add(normalized)
            contexts.append(f"[source:{source}]\n{excerpt}")
            if source not in sources:
                sources.append(source)
            if len(contexts) >= max_paragraphs:
                break
        return "\n\n---\n\n".join(contexts), sources


def synthesize_draft(
    base_url: str,
    api_key: str,
    model: str,
    entity: dict[str, Any],
    context: str,
) -> str:
    """Synthesize a bounded proposal from supplied evidence only."""
    api_url = base_url.rstrip("/")
    if not api_url.endswith("/chat/completions"):
        api_url += "/chat/completions"
    system_prompt = (
        "你是《魔女之旅》世界知识的证据整理器。只允许使用用户给出的原著片段；"
        "不得使用模型记忆补全、不得推测、不得写角色指令或对话规则。输出纯中文事实摘要，"
        "400至1000字，不使用Markdown，清楚区分事实、人物关系和发生条件。"
        "证据不足时只输出 EVIDENCE_INSUFFICIENT。"
    )
    user_prompt = (
        f"实体：{entity['primary_zh']} / {entity['primary_ja']}\n"
        f"整理重点：{entity['guidance']}\n\n"
        f"原著片段：\n{context[:12_000]}"
    )
    body = {
        "model": model,
        "messages": [
            {"role": "system", "content": system_prompt},
            {"role": "user", "content": user_prompt},
        ],
        "temperature": 0.1,
        "max_tokens": 1_600,
    }
    request = urllib.request.Request(
        api_url,
        data=json.dumps(body, ensure_ascii=False).encode("utf-8"),
        headers={"Content-Type": "application/json"},
        method="POST",
    )
    if api_key:
        request.add_header("Authorization", f"Bearer {api_key}")
    try:
        with urllib.request.urlopen(request, timeout=90) as response:
            payload = json.loads(response.read().decode("utf-8"))
        value = str(payload["choices"][0]["message"]["content"]).strip()
    except (OSError, KeyError, TypeError, ValueError, json.JSONDecodeError) as error:
        raise RuntimeError(f"draft synthesis failed: {error}") from error
    if value == "EVIDENCE_INSUFFICIENT":
        return ""
    if not value or len(value) > MAX_CANON_VALUE_CHARS or any(ch.iscontrol() for ch in value):
        raise ValueError(
            f"generated value must contain 1..={MAX_CANON_VALUE_CHARS} safe characters"
        )
    return value


def _split_keywords(value: str) -> list[str]:
    return [keyword.strip() for keyword in value.split(",") if keyword.strip()]


def build_review_draft(
    parsed_dir: Path,
    volumes: list[str],
    output_path: Path,
) -> int:
    """Build the untrusted draft. Nothing here changes canonical or runtime state."""
    if not parsed_dir.is_dir():
        raise FileNotFoundError(f"parsed novel directory does not exist: {parsed_dir}")
    if output_path.resolve() == CANON_PATH.resolve():
        raise ValueError("refusing to write generated content directly to canonical World Book")

    base_url, api_key, model = load_model_config()
    retriever = NovelRetriever(parsed_dir, volumes)
    draft_entries: list[dict[str, Any]] = []
    for entity in DRAFT_ENTITIES:
        primary_zh = _split_keywords(entity["primary_zh"])
        primary_ja = _split_keywords(entity["primary_ja"])
        context, sources = retriever.retrieve(primary_zh, primary_ja, max_paragraphs=15)
        if not context:
            print(f"[skip] no source evidence for {entity['id']}")
            continue
        print(f"[draft] synthesizing {entity['id']} from {len(sources)} source files")
        value = synthesize_draft(base_url, api_key, model, entity, context)
        if not value:
            print(f"[skip] evidence declared insufficient for {entity['id']}")
            continue
        triggers = list(
            dict.fromkeys(
                primary_zh
                + primary_ja
                + _split_keywords(entity["secondary_zh"])
                + _split_keywords(entity["secondary_ja"])
            )
        )
        draft_entries.append(
            {
                "proposedId": entity["id"],
                "triggers": triggers,
                "value": value,
                "priority": entity["priority"],
                "scanDepth": 6,
                "sourceNotes": [f"local:{source}" for source in sources[:8]],
                "reviewNotes": "逐条核对原文、去除推断并压缩后，手工合并到 Canon。",
            }
        )

    document = {
        "draftVersion": 1,
        "reviewStatus": "pending",
        "generatedAt": datetime.now(timezone.utc).isoformat(),
        "sourceRoot": str(parsed_dir),
        "canonicalTarget": str(CANON_PATH),
        "entries": draft_entries,
    }
    output_path.parent.mkdir(parents=True, exist_ok=True)
    output_path.write_text(
        yaml.safe_dump(document, allow_unicode=True, sort_keys=False, width=100),
        encoding="utf-8",
    )
    print(f"[done] wrote {len(draft_entries)} review-only entries to {output_path}")
    print("[authority] PostgreSQL and canonical World Book were not modified")
    return len(draft_entries)


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--parsed-text-dir", type=Path, default=DEFAULT_PARSED_TEXT_DIR)
    parser.add_argument("--output", type=Path, default=DEFAULT_DRAFT_PATH)
    parser.add_argument(
        "--volumes",
        nargs="+",
        default=["学园物语", "番外", "短篇", "短篇集", "正直者的魔法", "学园物语2"],
    )
    return parser.parse_args()


if __name__ == "__main__":
    arguments = parse_args()
    try:
        build_review_draft(
            arguments.parsed_text_dir.resolve(),
            arguments.volumes,
            arguments.output.resolve(),
        )
    except Exception as error:
        print(f"[error] {error}", file=sys.stderr)
        raise SystemExit(1) from error
