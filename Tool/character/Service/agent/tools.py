from __future__ import annotations

import json
import html
import os
import re
from pathlib import Path
from typing import Any
from urllib.parse import parse_qs, quote_plus, unquote, urlparse
from urllib.request import Request, urlopen

try:
    from duckduckgo_search import DDGS
except ImportError:  # pragma: no cover - depends on optional runtime package
    DDGS = None


PROJECT_ROOT = Path(__file__).resolve().parents[4]
ALLOW_DANGEROUS_TOOLS_ENV = "ELAINA_ENABLE_DANGEROUS_AGENT_TOOLS"

READABLE_PATHS = {
    PROJECT_ROOT / "elaina-py",
    PROJECT_ROOT / "Config",
    PROJECT_ROOT / "Tool" / "debug",
    PROJECT_ROOT / "Tool" / "docs",
    PROJECT_ROOT / "README.md",
    PROJECT_ROOT / "ARCHITECTURE.md",
    PROJECT_ROOT / "FRAMEWORK.zh-CN.md",
    PROJECT_ROOT / "MANUAL.zh-CN.md",
    PROJECT_ROOT / "pyproject.toml",
}


def get_agent_tools() -> list[dict[str, Any]]:
    """Return the safe tool schema exposed to the model by default, including volume, skin, and todo controls."""
    tools = [
        {
            "type": "function",
            "function": {
                "name": "web_search",
                "description": "Searches the web using DuckDuckGo to get current information.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "query": {"type": "string", "description": "The search query string."}
                    },
                    "required": ["query"],
                    "additionalProperties": False,
                },
            },
        },
        {
            "type": "function",
            "function": {
                "name": "read_file",
                "description": "Reads an approved project text file.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "filepath": {
                            "type": "string",
                            "description": "Path under an approved project source/config/docs/test area.",
                        }
                    },
                    "required": ["filepath"],
                    "additionalProperties": False,
                },
            },
        },
        {
            "type": "function",
            "function": {
                "name": "set_system_volume",
                "description": "Sets the Windows system speaker volume percentage (0 to 100).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "volume_percent": {
                            "type": "integer",
                            "description": "Volume percentage from 0 (mute) to 100 (maximum)."
                        }
                    },
                    "required": ["volume_percent"],
                    "additionalProperties": False,
                },
            },
        },
        {
            "type": "function",
            "function": {
                "name": "change_avatar_skin",
                "description": "Changes Elaina's desktop avatar clothing or visual skin dynamically based on user requests.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "skin_name": {
                            "type": "string",
                            "description": "Name or keyword of the target clothing/skin (e.g. '学院私服', '学院', '私服')."
                        }
                    },
                    "required": ["skin_name"],
                    "additionalProperties": False,
                },
            },
        },
        {
            "type": "function",
            "function": {
                "name": "manage_todos",
                "description": "Manages a local markdown TODO checklist file (TODO.md) in the workspace.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "action": {
                            "type": "string",
                            "description": "The TODO action: 'list', 'add', 'update' (toggles task checkbox), 'remove', 'clear'."
                        },
                        "task_text": {
                            "type": "string",
                            "description": "Optional task text description, required for the 'add' action."
                        },
                        "task_index": {
                            "type": "integer",
                            "description": "Optional 0-indexed task index, required for the 'update' and 'remove' actions."
                        }
                    },
                    "required": ["action"],
                    "additionalProperties": False,
                },
            },
        },
    ]

    if _dangerous_tools_enabled():
        tools.extend(
            [
                {
                    "type": "function",
                    "function": {
                        "name": "write_file",
                        "description": "Disabled unless explicitly enabled for a controlled session.",
                        "parameters": {
                            "type": "object",
                            "properties": {
                                "filepath": {"type": "string"},
                                "content": {"type": "string"},
                            },
                            "required": ["filepath", "content"],
                            "additionalProperties": False,
                        },
                    },
                },
                {
                    "type": "function",
                    "function": {
                        "name": "run_terminal_command",
                        "description": "Disabled unless explicitly enabled for a controlled session.",
                        "parameters": {
                            "type": "object",
                            "properties": {"command": {"type": "string"}},
                            "required": ["command"],
                            "additionalProperties": False,
                        },
                    },
                },
            ]
        )

    return tools


def web_search(query: str, max_results: int = 5) -> str:
    query = str(query or "").strip()
    if not query:
        return "Error executing web search: empty query."

    if DDGS is not None:
        try:
            results = DDGS().text(query, max_results=max_results)
            formatted = _format_search_results(results, max_results)
            if formatted:
                return formatted
        except Exception as exc:
            print(f"[AgentTools] duckduckgo_search failed, falling back to HTML search: {exc}")

    try:
        return _web_search_html(query, max_results=max_results)
    except Exception as exc:
        return f"Error executing web search: {exc}"


def _format_search_results(results, max_results: int) -> str:
    formatted_results = []
    for result in list(results or [])[:max_results]:
        title = result.get("title", "No Title")
        body = result.get("body", result.get("snippet", "No Description"))
        href = result.get("href") or result.get("url") or ""
        line = f"Title: {title}\nSummary: {body}"
        if href:
            line += f"\nURL: {href}"
        formatted_results.append(line)
    return "\n\n".join(formatted_results)


def _web_search_html(query: str, max_results: int = 5) -> str:
    url = f"https://duckduckgo.com/html/?q={quote_plus(query)}"
    req = Request(
        url,
        headers={
            "User-Agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
        },
    )
    with urlopen(req, timeout=15) as resp:
        page = resp.read().decode("utf-8", errors="ignore")

    results = []
    blocks = re.findall(r'<a[^>]+class="result__a"[^>]+href="([^"]+)"[^>]*>(.*?)</a>.*?<a[^>]+class="result__snippet"[^>]*>(.*?)</a>', page, flags=re.S)
    if not blocks:
        blocks = re.findall(r'<a[^>]+class="result__a"[^>]+href="([^"]+)"[^>]*>(.*?)</a>', page, flags=re.S)

    for block in blocks[:max_results]:
        href = _clean_duckduckgo_url(block[0])
        title = _strip_html(block[1])
        snippet = _strip_html(block[2]) if len(block) > 2 else ""
        if title:
            results.append({"title": title, "body": snippet, "href": href})

    formatted = _format_search_results(results, max_results)
    return formatted or "No results found."


def _clean_duckduckgo_url(url: str) -> str:
    cleaned = html.unescape(url)
    parsed = urlparse(cleaned)
    if parsed.path.endswith("/l/"):
        uddg = parse_qs(parsed.query).get("uddg", [""])[0]
        if uddg:
            return unquote(uddg)
    return cleaned


def _strip_html(value: str) -> str:
    value = re.sub(r"<[^>]+>", "", value)
    return html.unescape(value).strip()


def read_file(filepath: str) -> str:
    try:
        path = _resolve_readable_path(filepath)
        return path.read_text(encoding="utf-8")
    except Exception as exc:
        return f"Error reading file: {exc}"


def set_system_volume(volume_percent: int) -> str:
    """Sets the Windows system volume (0-100) using VK keyboard controller simulation (zero-dependency)."""
    try:
        val = int(volume_percent)
        val = max(0, min(100, val))

        # Zero-dependency keyboard keybd_event simulation: VK_VOLUME_DOWN=0xAE, VK_VOLUME_UP=0xAF
        import ctypes

        # 1. Bring volume to absolute zero (send 50 VOLUME_DOWN triggers)
        for _ in range(50):
            ctypes.windll.user32.keybd_event(0xAE, 0, 0, 0)
            ctypes.windll.user32.keybd_event(0xAE, 0, 2, 0)

        # 2. Increase volume to target (each UP increases volume by 2%)
        steps = int(val / 2)
        for _ in range(steps):
            ctypes.windll.user32.keybd_event(0xAF, 0, 0, 0)
            ctypes.windll.user32.keybd_event(0xAF, 0, 2, 0)

        return f"Success: Windows system volume adjusted to approximately {val}%."
    except Exception as e:
        return f"Error setting volume: {e}"


def change_avatar_skin(skin_name: str) -> str:
    """Dynamically resolves and reloads Elaina's desktop avatar clothing or model skin."""
    try:
        from PySide6.QtWidgets import QApplication
        from Loader.config_loader import save_runtime_config

        companion = None
        for widget in QApplication.topLevelWidgets():
            if widget.__class__.__name__ == "ElainaCompanion":
                companion = widget
                break

        if not companion:
            return "Error: Elaina desktop pet instance not found in running application."

        models_dir = PROJECT_ROOT / "Characters" / "Elaina"
        if not models_dir.exists():
            return "Error: Models directory not found."

        def is_renderable_model(path: Path) -> bool:
            name = path.name.lower()
            if any(part.lower() == "fixing" for part in path.parts):
                return False
            if name.endswith(".bak") or name.endswith("~"):
                return False
            if path.suffix.lower() == ".psd":
                return "_depth" not in path.stem.lower()
            return "model3.json" in name

        def preference_key(path: Path) -> tuple[int, int, str]:
            exact_folder_model = path.stem.lower() == path.parent.name.lower()
            keyword_hit = skin_name.lower() in path.parent.name.lower()
            return (
                0 if keyword_hit else 1,
                0 if exact_folder_model else 1,
                path.as_posix().lower(),
            )

        # Scan for matching renderable PSD skins and model3.json files.
        candidates = []
        for p in models_dir.rglob("*"):
            if p.is_file() and is_renderable_model(p):
                candidates.append(p)

        selected_path = None
        for c in sorted(candidates, key=preference_key):
            if skin_name.lower() in c.as_posix().lower() or skin_name.lower() in c.parent.name.lower():
                selected_path = c
                break

        if not selected_path:
            available_names = [c.parent.name for c in candidates]
            return f"Error: No matching skin found for '{skin_name}'. Available skins: {available_names}"

        # Get relative path under Characters/Elaina
        rel_path = selected_path.relative_to(models_dir).as_posix()

        # Update dynamic settings and persist to disk
        companion.runtime.config.companion.skin = rel_path
        save_runtime_config(PROJECT_ROOT / "Config", companion.runtime.config)

        # Thread-safe reload execution on the main GUI event loop
        from PySide6.QtCore import QTimer
        QTimer.singleShot(0, lambda: companion.runtime_reloader.apply_settings_saved())

        return f"Success: Elaina's clothing/skin successfully updated to '{selected_path.stem}'."
    except Exception as e:
        return f"Error changing avatar skin: {e}"


def manage_todos(action: str, task_text: str = "", task_index: int = -1) -> str:
    """Manages workspace markdown task lists stored in TODO.md."""
    todo_path = PROJECT_ROOT / "TODO.md"
    todos = []

    if todo_path.exists():
        try:
            lines = todo_path.read_text(encoding="utf-8").splitlines()
            for line in lines:
                l_strip = line.strip()
                if l_strip.startswith("- [ ]") or l_strip.startswith("- [x]"):
                    todos.append(l_strip)
        except Exception as e:
            return f"Error reading TODO.md: {e}"

    act = action.lower().strip()
    msg = ""

    if act == "list":
        if not todos:
            return "Task list in TODO.md is currently empty."
        formatted = []
        for idx, t in enumerate(todos):
            formatted.append(f"{idx}: {t}")
        return "Elaina's Task Board:\n" + "\n".join(formatted)

    elif act == "add":
        if not task_text.strip():
            return "Error: task_text is required to add a task."
        new_task = f"- [ ] {task_text.strip()}"
        todos.append(new_task)
        msg = f"Successfully added task: '{task_text.strip()}'"

    elif act == "update":
        if task_index < 0 or task_index >= len(todos):
            return f"Error: invalid task_index {task_index}. Current range: 0 to {len(todos)-1}"
        task = todos[task_index]
        if task.startswith("- [ ]"):
            todos[task_index] = task.replace("- [ ]", "- [x]", 1)
            msg = f"Task {task_index} marked as COMPLETED."
        else:
            todos[task_index] = task.replace("- [x]", "- [ ]", 1)
            msg = f"Task {task_index} marked as ACTIVE."

    elif act == "remove":
        if task_index < 0 or task_index >= len(todos):
            return f"Error: invalid task_index {task_index}."
        removed = todos.pop(task_index)
        msg = f"Successfully removed task: '{removed}'"

    elif act == "clear":
        todos = []
        msg = "All TODO board tasks cleared."

    else:
        return f"Error: unknown action '{action}'."

    # Write back to TODO.md
    try:
        content = "# Elaina's Task Board\n\n"
        if todos:
            content += "\n".join(todos) + "\n"
        else:
            content += "No tasks listed.\n"
        todo_path.write_text(content, encoding="utf-8")
        return msg
    except Exception as e:
        return f"Error writing to TODO.md: {e}"


def write_file(filepath: str, content: str) -> str:
    if not _dangerous_tools_enabled():
        return (
            "Error: write_file is disabled. Enable it only in a controlled session with "
            f"{ALLOW_DANGEROUS_TOOLS_ENV}=1."
        )
    return "Error: write_file is not implemented for model-initiated tool calls."


def run_terminal_command(command: str) -> str:
    if not _dangerous_tools_enabled():
        return (
            "Error: run_terminal_command is disabled. Enable it only in a controlled session with "
            f"{ALLOW_DANGEROUS_TOOLS_ENV}=1."
        )
    return "Error: run_terminal_command is not implemented for model-initiated tool calls."


def execute_tool(tool_name: str, arguments: str) -> str:
    """Execute a model-requested tool by name with JSON string arguments."""
    try:
        args = json.loads(arguments)
    except Exception as exc:
        return f"Error parsing arguments: {exc}"

    if tool_name == "web_search":
        return web_search(str(args.get("query", "")))
    if tool_name == "read_file":
        return read_file(str(args.get("filepath", "")))
    if tool_name == "set_system_volume":
        return set_system_volume(args.get("volume_percent", 50))
    if tool_name == "change_avatar_skin":
        return change_avatar_skin(str(args.get("skin_name", "")))
    if tool_name == "manage_todos":
        return manage_todos(
            action=str(args.get("action", "")),
            task_text=str(args.get("task_text", "")),
            task_index=int(args.get("task_index", -1))
        )
    if tool_name == "write_file":
        return write_file(str(args.get("filepath", "")), str(args.get("content", "")))
    if tool_name == "run_terminal_command":
        return run_terminal_command(str(args.get("command", "")))

    return f"Unknown tool: {tool_name}"


def _dangerous_tools_enabled() -> bool:
    return os.getenv(ALLOW_DANGEROUS_TOOLS_ENV, "").strip().lower() in {"1", "true", "yes", "on"}


def _resolve_readable_path(filepath: str) -> Path:
    if not filepath.strip():
        raise ValueError("empty filepath")

    raw_path = Path(filepath)
    if not raw_path.is_absolute():
        raw_path = PROJECT_ROOT / raw_path

    path = raw_path.resolve()
    if not path.exists():
        raise FileNotFoundError(f"file '{filepath}' does not exist")
    if not path.is_file():
        raise ValueError(f"'{filepath}' is not a file")
    if path.suffix.lower() not in {".py", ".md", ".txt", ".yaml", ".yml", ".toml", ".json"}:
        raise ValueError(f"file type '{path.suffix}' is not readable by this tool")
    if not _is_under_readable_path(path):
        raise PermissionError(f"file '{filepath}' is outside approved readable project areas")

    return path


def _is_under_readable_path(path: Path) -> bool:
    for allowed in READABLE_PATHS:
        allowed_path = allowed.resolve()
        if allowed_path.is_file() and path == allowed_path:
            return True
        if allowed_path.is_dir() and (path == allowed_path or allowed_path in path.parents):
            return True
    return False
