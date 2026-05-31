#!/usr/bin/env python3
# -*- coding: utf-8 -*-

"""
SeeThrough Character Production Pipeline Panel (角色量产协同面板)
A premium glassmorphic PySide6 dashboard for managing character creation gates.
Includes:
- Stage 1: Concept & Progressive Prompt Generation (DALL-E 3 / Imagen 3)
- Stage 2: Portrait art upload, vertical preview, and visual judging
- Stage 3: Standard voice source pipeline (Demucs + Silero VAD + SpeechBrain)
- Stage 4: Character core + outfit variant SQLite/world-book seeding
- Stage 5: See-through slicing input and PSD alignment execution
- Smart Decision Engine: Dynamically predicts and guides user through the next steps based on real-time feedback.
"""

import sys
import os

# Enable High-DPI font antialiasing and native rendering on Windows
os.environ["QT_ENABLE_HIGHDPI_SCALING"] = "1"
os.environ["QT_SCALE_FACTOR_ROUNDING_POLICY"] = "PassThrough"

import sqlite3
from pathlib import Path

import json

_SINGLE_INSTANCE_HANDLE = None

# Force UTF-8 on Windows
if sys.platform.startswith('win'):
    import io
    try:
        sys.stdout = io.TextIOWrapper(sys.stdout.buffer, encoding='utf-8')
        sys.stderr = io.TextIOWrapper(sys.stderr.buffer, encoding='utf-8')
    except AttributeError:
        pass

from PySide6.QtWidgets import (
    QApplication, QMainWindow, QWidget, QVBoxLayout, QHBoxLayout, 
    QListWidget, QStackedWidget, QLabel, QLineEdit, QTextEdit, 
    QPushButton, QFileDialog, QCheckBox, QGroupBox, QComboBox,
    QListWidgetItem,
    QProgressBar, QScrollArea, QFrame, QTabWidget, QDialog,
    QGraphicsOpacityEffect
)
from PySide6.QtCore import Qt, QSize, Signal, Slot, QUrl, QThread, QPropertyAnimation, QEasingCurve
from PySide6.QtGui import QFont, QPixmap, QDragEnterEvent, QDropEvent, QDesktopServices, QIcon

# Try importing QWebEngineView and proxy classes
WEBENGINE_AVAILABLE = False
try:
    from PySide6.QtWebEngineWidgets import QWebEngineView
    from PySide6.QtWebEngineCore import QWebEngineProfile
    from PySide6.QtNetwork import QNetworkProxy
    WEBENGINE_AVAILABLE = True
except ImportError:
    pass

# Import the database initializer function
if getattr(sys, 'frozen', False):
    PROJ_ROOT = Path(sys.executable).parent
    if not (PROJ_ROOT / "Config").exists() and PROJ_ROOT.parent.joinpath("Config").exists():
        PROJ_ROOT = PROJ_ROOT.parent
else:
    _script_dir = Path(__file__).resolve().parent
    PROJ_ROOT = _script_dir.parents[1]
    if not (PROJ_ROOT / "Config").exists() and _script_dir.parents[2].joinpath("Config").exists():
        PROJ_ROOT = _script_dir.parents[2]
    # Fallback
    if not (PROJ_ROOT / "Config").exists():
        PROJ_ROOT = Path(r"f:\Elaina")

sys.path.insert(0, str(PROJ_ROOT / "elaina-py" / "Core"))
sys.path.insert(0, str(PROJ_ROOT / "Tool" / "character"))

def _acquire_single_instance_lock() -> bool:
    """Prevent duplicate workshop windows when launch is delayed by antivirus scanning."""
    global _SINGLE_INSTANCE_HANDLE
    if sys.platform != "win32":
        return True

    import ctypes
    from ctypes import wintypes

    kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel32.CreateMutexW.argtypes = (wintypes.LPVOID, wintypes.BOOL, wintypes.LPCWSTR)
    kernel32.CreateMutexW.restype = wintypes.HANDLE
    handle = kernel32.CreateMutexW(None, False, "Local\\ElainaCharacterWorkshop")
    if not handle:
        return True

    already_exists = ctypes.get_last_error() == 183
    _SINGLE_INSTANCE_HANDLE = handle
    return not already_exists


if not _acquire_single_instance_lock():
    sys.exit(0)

from Loader.config_loader import load_runtime_config
from Loader.env_loader import load_dotenv
from Service.providers.openai_compat_client import OpenAICompatClient

try:
    from init_character_db import init_db
except ImportError:
    def init_db(char_name: str):
        char_title = char_name.capitalize()
        models_dir = PROJ_ROOT / "Models"
        if models_dir.exists():
            db_path = models_dir / char_title / f"{char_title}_Memory.db"
        else:
            db_path = PROJ_ROOT / "Config" / f"{char_name.lower()}_memory.db"
        db_path.parent.mkdir(parents=True, exist_ok=True)
        conn = sqlite3.connect(str(db_path))
        cursor = conn.cursor()
        cursor.execute("CREATE TABLE IF NOT EXISTS dialogue_history (id INTEGER PRIMARY KEY AUTOINCREMENT, timestamp DATETIME DEFAULT CURRENT_TIMESTAMP, sender TEXT NOT NULL, zh_text TEXT NOT NULL, ja_text TEXT DEFAULT '', mood_state TEXT DEFAULT '');")
        cursor.execute("CREATE TABLE IF NOT EXISTS user_facts (fact_key TEXT PRIMARY KEY, fact_value TEXT NOT NULL, confidence REAL DEFAULT 1.0, updated_at DATETIME DEFAULT CURRENT_TIMESTAMP);")
        cursor.execute("CREATE TABLE IF NOT EXISTS character_state (key TEXT PRIMARY KEY, val_text TEXT DEFAULT '', val_num REAL DEFAULT 0.0, updated_at DATETIME DEFAULT CURRENT_TIMESTAMP);")
        cursor.execute("INSERT OR IGNORE INTO character_state (key, val_text, val_num) VALUES (?, ?, ?)", ("intimacy", "normal", 20.0))
        cursor.execute("INSERT OR IGNORE INTO character_state (key, val_text, val_num) VALUES (?, ?, ?)", ("mood", "Normal", 0.0))
        cursor.execute("CREATE TABLE IF NOT EXISTS world_book (key TEXT PRIMARY KEY, value TEXT NOT NULL, is_active INTEGER DEFAULT 1, source TEXT DEFAULT 'manual');")
        conn.commit()
        conn.close()

# Load prompt templates
try:
    import yaml
    TEMPLATES_PATH = PROJ_ROOT / "Tool" / "skills" / "sprite_generator" / "resources" / "sprite_generation_templates.yaml"
    with open(TEMPLATES_PATH, "r", encoding="utf-8") as f:
        TEMPLATES = yaml.safe_load(f)
except Exception:
    TEMPLATES = {
        "styles": {
            "anime": {
                "name": "Classic Anime Sprite (经典日式立绘)",
                "aspect_ratio": "2:3",
                "imagen_tags": "anime key visual, crisp clean line art, vibrant flat colors, cell shading, highly detailed hair and eyes, studio lighting",
                "dalle_desc": "Crisp and clean anime key visual style, masterfully drawn line art, rich cel shading, highly detailed hair and eyes, uniform studio lighting, vibrant color palette.",
                "isolation_tags": "isolated on a solid flat white background, zero shadows, no floor textures, clean edges, easy to crop",
                "negative_prompt": "realistic, 3d, rendering, sketch, draft, blurry, lowres, dark background, shadows on wall, platform, ground textures"
            },
            "semi_realistic": {
                "name": "Semi-Realistic Digital Art (半写实数码厚涂)",
                "aspect_ratio": "2:3",
                "imagen_tags": "semi-realistic fantasy digital painting, high-end concept art, soft volumetric lighting, intricate fabric textures, smooth skin shading",
                "dalle_desc": "A stunning semi-realistic digital illustration, detailed concept art painting, soft volumetric lighting, intricate details on outfits, delicate skin and hair rendering.",
                "isolation_tags": "isolated on a solid flat neutral gray background, studio lighting, zero floor reflection, sharp clean margins",
                "negative_prompt": "flat cartoon, anime cel shading, sketch, photorealistic, 3d model, shadows on wall, messy borders"
            },
            "chibi": {
                "name": "Chibi SD Character (Cute Q版二头身)",
                "aspect_ratio": "1:1",
                "imagen_tags": "chibi style, 2-headed scale, super deformed, cute adorable expression, big shiny eyes, rounded soft shapes, simple flat colors",
                "dalle_desc": "An adorable chibi style illustration, super-deformed 2-headed scale, extremely cute facial expression, large sparkling eyes, soft shapes, clean outline.",
                "isolation_tags": "isolated on a plain white background, solid background, zero shadows, clean borders",
                "negative_prompt": "tall proportions, realistic, complex textures, complex shading, dark background, shadows"
            },
            "character_sheet": {
                "name": "Concept Art Character Sheet (多视角/三视图)",
                "aspect_ratio": "16:9",
                "imagen_tags": "character design concept sheet, multi-angle view, front view, side view, back view, standing full body, orthographic projection, detailed design turnarounds",
                "dalle_desc": "A character design concept sheet showing multiple views of the same character, including a full-body front view, a full-body side view, and a full-body back view. Arranged in an orthographic character design style.",
                "isolation_tags": "arranged horizontally on a solid flat white background, zero shadows, clean margins",
                "negative_prompt": "perspective view, dynamic poses, background decorations, shadows, realistic photo, sketch"
            }
        }
    }


CONFIG_PATH = PROJ_ROOT / "Config" / "ai_config.json"

def load_ai_config():
    defaults = {
        "openai_web_url": "https://chatgpt.com",
        "gemini_web_url": "https://gemini.google.com",
        "image_generation_url": "http://127.0.0.1:7860",
        "ai_route": "reason_primary",
        "local_ai_model": "local-model",
        "network_proxy": ""
    }
    if CONFIG_PATH.exists():
        try:
            with open(CONFIG_PATH, "r", encoding="utf-8") as f:
                loaded = json.load(f)
                return {**defaults, **{k: v for k, v in loaded.items() if k in defaults}}
        except Exception:
            pass
    return defaults

def save_ai_config(cfg):
    CONFIG_PATH.parent.mkdir(parents=True, exist_ok=True)
    try:
        with open(CONFIG_PATH, "w", encoding="utf-8") as f:
            json.dump(cfg, f, ensure_ascii=False, indent=2)
    except Exception:
        pass



class PromptGrillWorker(QThread):
    finished_signal = Signal(str, bool)

    def __init__(self, chat_history, route_name: str = "reason_primary", local_model: str = "", current_state: dict = None):
        super().__init__()
        self.chat_history = chat_history
        self.route_name = route_name or "reason_primary"
        self.local_model = local_model.strip()
        self.current_state = current_state or {}

    def run(self):
        system_content = ""
        user_turns = []
        for msg in self.chat_history:
            if msg["role"] == "system":
                system_content = msg["content"]
            else:
                user_turns.append({"role": msg["role"], "content": msg["content"]})

        # Inject current UI state context to prompt to ensure model always outputs updated JSON
        if user_turns and user_turns[-1]["role"] == "user":
            state_ctx = (
                f"\n\n[System Context: The current GUI parameters are "
                f"name='{self.current_state.get('name', '')}', "
                f"appearance='{self.current_state.get('appearance', '')}', "
                f"outfit='{self.current_state.get('outfit', '')}', "
                f"pose='{self.current_state.get('pose', '')}'. "
                f"Please update these parameters based on my input and ALWAYS output the full updated JSON code block (enclosed in ```json ... ```) at the end of your response. "
                f"Do not omit the JSON block or any of the 4 keys: 'name', 'appearance', 'outfit', 'pose'.]"
            )
            user_turns[-1]["content"] += state_ctx

        try:
            load_dotenv(PROJ_ROOT / ".env")
            load_dotenv(PROJ_ROOT / "Startup" / ".env")
            runtime_config = load_runtime_config(PROJ_ROOT / "Config")
            route = getattr(runtime_config, self.route_name, runtime_config.reason_primary)
            if self.route_name == "local_lmstudio":
                route = type(route)(provider="LMStudio", model=self.local_model or route.model)
            provider_cfg = runtime_config.providers.get(route.provider)
            if provider_cfg is None:
                raise RuntimeError(f"未找到项目推理模型 provider: {route.provider}")
            if not provider_cfg.api_key or not provider_cfg.base_url:
                raise RuntimeError("项目 MainmodelAPI 未配置 base_url 或 api_key。请先在项目 .env 中配置。")

            client = OpenAICompatClient(
                base_url=provider_cfg.base_url,
                api_key=provider_cfg.api_key,
                timeout_seconds=provider_cfg.timeout_seconds,
                max_tokens=max(provider_cfg.max_tokens, 1200),
                temperature=provider_cfg.temperature,
            )
            message = client.chat_agent(
                model=route.model,
                system_prompt=system_content,
                messages=user_turns,
            )
            ans = str(message.get("content", "")).strip()
            if not ans:
                raise RuntimeError("deepseek-v4-flash 返回了空内容。")
            self.finished_signal.emit(ans, True)
        except Exception as e:
            self.finished_signal.emit(f"Exception raised: {str(e)}", False)


class CommandWorker(QThread):
    finished_signal = Signal(str, bool)

    def __init__(self, command: list[str], cwd: str | Path | None = None):
        super().__init__()
        self.command = command
        self.cwd = str(cwd or PROJ_ROOT)

    def run(self):
        try:
            import subprocess
            import os
            # Clean Python-specific environment variables for PyInstaller frozen app compatibility
            sub_env = os.environ.copy()
            sub_env.pop("PYTHONPATH", None)
            sub_env.pop("PYTHONHOME", None)
            proc = subprocess.run(
                self.command,
                cwd=self.cwd,
                env=sub_env,
                text=True,
                encoding="utf-8",
                errors="replace",
                stdout=subprocess.PIPE,
                stderr=subprocess.STDOUT,
            )
            output = proc.stdout.strip()
            self.finished_signal.emit(output or "(no output)", proc.returncode == 0)
        except Exception as e:
            self.finished_signal.emit(str(e), False)




class GlassFrame(QFrame):

    """A stylish dark glassmorphic container widget."""
    def __init__(self, parent=None):
        super().__init__(parent)
        self.setStyleSheet("""
            GlassFrame {
                background-color: rgba(30, 30, 42, 0.85);
                border: 1px solid rgba(255, 255, 255, 0.12);
                border-radius: 12px;
            }
        """)


class WheelPassthroughTextEdit(QTextEdit):
    """A predictable nested text editor: controlled inner scroll, page scroll at edges."""

    def __init__(self, *args, wheel_lines=3, **kwargs):
        super().__init__(*args, **kwargs)
        self._wheel_lines = wheel_lines
        self.setLineWrapMode(QTextEdit.WidgetWidth)
        self.setHorizontalScrollBarPolicy(Qt.ScrollBarAlwaysOff)

    def _scroll_outer_page(self, event) -> bool:
        parent = self.parent()
        while parent is not None:
            if isinstance(parent, QScrollArea):
                outer_bar = parent.verticalScrollBar()
                if outer_bar.maximum() <= outer_bar.minimum():
                    return False
                pixel_delta = event.pixelDelta().y()
                wheel_delta = event.angleDelta().y()
                step = max(outer_bar.singleStep(), 18) * self._wheel_lines
                amount = -pixel_delta if pixel_delta else -int((wheel_delta / 120) * step)
                outer_bar.setValue(outer_bar.value() + amount)
                event.accept()
                return True
            parent = parent.parent()
        return False

    def wheelEvent(self, event):
        scrollbar = self.verticalScrollBar()
        pixel_delta = event.pixelDelta().y()
        wheel_delta = event.angleDelta().y()
        delta = pixel_delta if pixel_delta else wheel_delta
        if not delta:
            event.accept()
            return

        can_scroll_up = scrollbar.value() > scrollbar.minimum()
        can_scroll_down = scrollbar.value() < scrollbar.maximum()
        can_scroll_inside = (delta > 0 and can_scroll_up) or (delta < 0 and can_scroll_down)

        if can_scroll_inside:
            step = max(scrollbar.singleStep(), 18) * self._wheel_lines
            amount = -pixel_delta if pixel_delta else -int((wheel_delta / 120) * step)
            scrollbar.setValue(scrollbar.value() + amount)
            event.accept()
            return

        if self._scroll_outer_page(event):
            return

        event.accept()


class ImageDropZone(QLabel):
    """An interactive drag-and-drop zone that renders imported images."""
    file_dropped = Signal(str)

    def __init__(self, parent=None):
        super().__init__(parent)
        self.setAlignment(Qt.AlignCenter)
        self.setText("📸 拖拽立绘图片至此，或点击下方的【导入文件】")
        self.setAcceptDrops(True)
        self.setStyleSheet("""
            QLabel {
                border: 2px dashed rgba(255, 255, 255, 0.2);
                border-radius: 10px;
                background-color: rgba(20, 20, 30, 0.6);
                color: rgba(255, 255, 255, 0.6);
                padding: 30px;
            }
            QLabel:hover {
                border-color: #3b82f6;
                background-color: rgba(59, 130, 246, 0.05);
                color: #ffffff;
            }
        """)

    def dragEnterEvent(self, event: QDragEnterEvent):
        if event.mimeData().hasUrls():
            event.acceptProposedAction()

    def dropEvent(self, event: QDropEvent):
        urls = event.mimeData().urls()
        if urls:
            path = urls[0].toLocalFile()
            self.file_dropped.emit(path)


class CharacterProductionWindow(QMainWindow):
    """Main dashboard window with decision logs and 5 pipeline steps."""
    def __init__(self):
        super().__init__()
        self.setWindowTitle("魔女の工坊")
        icon_candidates = [
            Path(sys.executable).resolve().parent / "魔女の工坊.ico",
            Path(sys.executable).resolve().parent.parent / "魔女の工坊.ico",
            PROJ_ROOT / "Tool" / "build" / "assets" / "魔女の工坊.ico",
            PROJ_ROOT / "魔女の工坊.ico",
            PROJ_ROOT.parent / "魔女の工坊.ico",
        ]
        if not getattr(sys, "frozen", False):
            icon_candidates.append(Path(__file__).resolve().parents[2] / "Tool" / "build" / "assets" / "魔女の工坊.ico")
        for icon_path in dict.fromkeys(icon_candidates):
            if icon_path.exists():
                self.setWindowIcon(QIcon(str(icon_path)))
                break
        self.resize(1450, 850)
        self.setMinimumSize(1120, 700)
        
        # State Tracking
        self.char_name = ""
        self.appearance_txt = ""
        self.outfit_txt = ""
        self.pose_txt = ""
        
        self.prompt_generated = False
        self.sprite_path = ""
        self.sprite_approved = False
        self.voice_path = ""
        self.voice_paths = []
        self.voice_approved = False
        self.db_initialized = False
        self.live2d_tested = False

        self.ai_cfg = load_ai_config()
        self.chat_worker = None
        self.grill_chat_history = []
        self.grill_worker = None
        self.outfit_lore_worker = None
        self.library_ai_worker = None
        self.grill_system_prompt = (
            "你是一个专业的二次元动漫角色立绘设定师。你的目标是通过细致、温和、递进式的一问一答（Grill Me 模式），"
            "从用户给出的不完善的概念中，一步步挖掘出完善的角色设定。\n\n"
            "【工作流程与递进步骤】：\n"
            "1. 【气氛奠定阶段】：用户会首先给出一些情绪、氛围气氛词、大致的轮廓或色彩基调（例如：'神秘幽暗的星空，冰冷高洁的紫色调'）。"
            "在第一轮回复中，你必须首先对该基调进行温和而有见地的深度确认，并给出一个明确的配色设计建议（主色调、副色调、强调色），帮助奠定立绘的总体走向。\n"
            "2. 【Live2D 身体结构与拆件推进阶段】：当色彩与氛围基调敲定后，接下来你需要按照一个 Live2D 角色立绘所涉及的各个身体部分和拆分层级，"
            "每次回复只提出【一个】部分，并引导用户确认细节。提问的系统顺序如下：\n"
            "  - 头部与发型（如：发色、发发分层、辫子、刘海设计，是否包含特殊头饰或兽耳等）\n"
            "  - 五官与表情（如：眼形、瞳色、泪痣、眼睫毛分层，以及 Live2D 的默认嘴角起伏表情）\n"
            "  - 服装设计（如：上衣外套、内衬、袖套、下半身裙摆/裤子、腰带。须注意图层前后遮挡，以便于 Live2D 后期贴图切割拆件）\n"
            "  - 动作站姿（如：双腿自然并拢、手臂微张对称或微曲、手指微张等利于骨骼绑定的 T-pose/A-pose，配合手持道具的悬垂飘动）\n"
            "  - 专属道具与飘件（如：飘带、披风、饰品等拥有独立物理摆动的部件）\n"
            "3. 【交互式选项设计】：在提出每个部分的设计问题时，你【必须】提供 3 个各具特色、充满创意的选项（例如：'A. 选项A设计'，'B. 选项B设计'，'C. 选项C设计'）。"
            "同时，你需要明确向用户声明：'您既可以直接打字回复字母 A/B/C 来选用对应方案，也可以在此基础上做任何微调，或者完全自定义地描述您的想法！'\n\n"
            "【输出格式与约束】：\n"
            "1. 在你每次回复的正文末尾，你【必须且只能】附带一个 JSON 代码块，用来表示当前已经提取和确定的角色核心属性。"
            "JSON 的键必须是：'name', 'appearance', 'outfit', 'pose'。对于尚未确定的属性，请用空字符串 \"\" 表示。已经确定的属性，请使用流利、精简、利于 AI 生图的【英文】描述。\n"
            "2. 回复正文使用中文，用温暖、有灵气、高水平策划水准的中文跟用户探讨，体现对二次元文化的深度理解。\n\n"
            "【JSON 示例结构】：\n"
            "```json\n"
            "{\n"
            "  \"name\": \"Saya\",\n"
            "  \"appearance\": \"short messy charcoal-black hair, energetic purple eyes, cheerful expression\",\n"
            "  \"outfit\": \"dark grey witch robe, large bright yellow collar bow, pointed black witch hat\",\n"
            "  \"pose\": \"standing pose, holding a wooden magic broom in one hand, waving happily\"\n"
            "}\n"
            "```"
        )

        self.init_ui()
        self.populate_config_ui()
        self.update_decision_engine()
        self.reset_grill_chat()

    def _ai_route_choices(self) -> list[tuple[str, str]]:
        choices = [
            ("reason_primary", "主推理模型"),
            ("reason_backup", "备用推理模型"),
            ("vision_primary", "主视觉模型"),
        ]
        try:
            runtime_config = load_runtime_config(PROJ_ROOT / "Config")
            filtered = []
            for key, label in choices:
                route = getattr(runtime_config, key, None)
                provider = runtime_config.providers.get(route.provider) if route else None
                if route and provider and provider.base_url:
                    filtered.append((key, f"{route.model} ({label})"))
            choices = filtered or choices
            lmstudio = runtime_config.providers.get("LMStudio")
            if lmstudio and lmstudio.base_url:
                choices.append(("local_lmstudio", "LMStudio (本地 AI)"))
        except Exception:
            pass
        return choices

    def get_existing_characters(self) -> list[str]:
        chars = set()
        config_dir = PROJ_ROOT / "Config"
        if config_dir.exists():
            for f in config_dir.glob("*_memory.db"):
                slug = f.stem.replace("_memory", "").lower().strip()
                if slug:
                    chars.add(slug)
            persona_dir = config_dir / "persona"
            if persona_dir.exists():
                for f in persona_dir.glob("*.yaml"):
                    slug = f.stem.lower().strip()
                    if slug:
                        chars.add(slug)
        models_dir = PROJ_ROOT / "Models"
        if models_dir.exists():
            for d in models_dir.iterdir():
                if d.is_dir():
                    char_title = d.name
                    db_file = d / f"{char_title}_Memory.db"
                    if db_file.exists():
                        chars.add(char_title.lower())
                    p_dir = d / "Persona"
                    if p_dir.exists():
                        for yaml_f in p_dir.glob("*.yaml"):
                            chars.add(yaml_f.stem.lower().strip())
        if not chars:
            chars.add("elaina")
        return sorted(list(chars))

    def refresh_character_dropdowns(self):
        chars = self.get_existing_characters()
        curr_char_4 = self.in_character_slug.currentText().strip() if hasattr(self, "in_character_slug") else "elaina"
        curr_char_7 = self.in_library_character.currentText().strip() if hasattr(self, "in_library_character") else "elaina"
        
        if hasattr(self, "in_character_slug"):
            self.in_character_slug.blockSignals(True)
            self.in_character_slug.clear()
            self.in_character_slug.addItems(chars)
            self.in_character_slug.setCurrentText(curr_char_4)
            self.in_character_slug.blockSignals(False)
            
        if hasattr(self, "in_library_character"):
            self.in_library_character.blockSignals(True)
            self.in_library_character.clear()
            self.in_library_character.addItems(chars)
            self.in_library_character.setCurrentText(curr_char_7)
            self.in_library_character.blockSignals(False)

    def selected_ai_route(self) -> tuple[str, str]:
        combo = getattr(self, "cb_ai_route", None)
        route_name = combo.currentData() if combo else "reason_primary"
        local_model = getattr(self, "in_local_ai_model", None)
        return route_name or "reason_primary", (local_model.text().strip() if local_model else "")

    def configure_persistent_web_login(self):
        """Persist WebEngine cookies/local storage so image sites stay logged in."""
        if not WEBENGINE_AVAILABLE:
            return
        profile_root = PROJ_ROOT / "Config" / "workshop_web_profile"
        cache_root = PROJ_ROOT / "Config" / "workshop_web_cache"
        profile_root.mkdir(parents=True, exist_ok=True)
        cache_root.mkdir(parents=True, exist_ok=True)

        profile = QWebEngineProfile.defaultProfile()
        profile.setPersistentStoragePath(str(profile_root))
        profile.setCachePath(str(cache_root))
        profile.setPersistentCookiesPolicy(QWebEngineProfile.PersistentCookiesPolicy.ForcePersistentCookies)
        if hasattr(QWebEngineProfile, "PersistentPermissionsPolicy"):
            profile.setPersistentPermissionsPolicy(
                QWebEngineProfile.PersistentPermissionsPolicy.StoreOnDisk
            )
        self.web_profile_dir = profile_root

    def populate_config_ui(self):
        self.refresh_character_dropdowns()

    def save_and_apply_config(self):
        self.ai_cfg["image_generation_url"] = self.in_image_generation_url.text().strip()
        self.ai_cfg["local_ai_model"] = self.in_local_ai_model.text().strip()
        save_ai_config(self.ai_cfg)

    def init_ui(self):
        # Premium dark glassmorphic styling
        self.setStyleSheet("""
            QMainWindow {
                background-color: #0b0f19;
            }
            QWidget#CentralWidget {
                background-color: #0b0f19;
            }
            QLabel, QComboBox, QCheckBox, QPushButton {
                color: #f1f5f9;
                font-family: 'Microsoft YaHei UI', 'Segoe UI', 'PingFang SC', sans-serif;
                font-size: 13px;
            }
            QLineEdit {
                background-color: rgba(15, 23, 42, 0.8);
                border: 1px solid rgba(255, 255, 255, 0.15);
                border-radius: 6px;
                color: #f8fafc;
                padding: 8px;
                font-family: 'Microsoft YaHei UI', 'Segoe UI', 'PingFang SC', sans-serif;
                font-size: 13px;
            }
            QLineEdit:focus {
                border-color: #3b82f6;
                background-color: rgba(15, 23, 42, 0.95);
            }
            QTextEdit {
                background-color: rgba(15, 23, 42, 0.8);
                border: 1px solid rgba(255, 255, 255, 0.15);
                border-radius: 6px;
                color: #f8fafc;
                padding: 8px;
                font-family: 'Microsoft YaHei UI', 'Segoe UI', 'PingFang SC', sans-serif;
                font-size: 13px;
            }
            QTextEdit:focus {
                border-color: #3b82f6;
                background-color: rgba(15, 23, 42, 0.95);
            }
            QComboBox {
                background-color: rgba(15, 23, 42, 0.8);
                border: 1px solid rgba(255, 255, 255, 0.15);
                border-radius: 6px;
                color: #f8fafc;
                padding: 6px;
            }
            QPushButton {
                background-color: rgba(59, 130, 246, 0.15);
                border: 1px solid rgba(59, 130, 246, 0.4);
                border-radius: 6px;
                color: #60a5fa;
                padding: 8px 16px;
                font-weight: bold;
            }
            QPushButton:hover {
                background-color: rgba(59, 130, 246, 0.3);
                border-color: #60a5fa;
                color: #ffffff;
            }
            QPushButton:pressed {
                background-color: rgba(59, 130, 246, 0.5);
            }
            QPushButton#PrimaryActionBtn {
                background-color: #2563eb;
                border: 1px solid #3b82f6;
                color: #ffffff;
            }
            QPushButton#PrimaryActionBtn:hover {
                background-color: #1d4ed8;
            }
            QListWidget {
                background-color: transparent;
                border: none;
            }
            QListWidget::item {
                background-color: rgba(255, 255, 255, 0.03);
                border: 1px solid rgba(255, 255, 255, 0.05);
                border-radius: 8px;
                padding: 12px;
                margin-bottom: 8px;
                color: rgba(255, 255, 255, 0.6);
            }
            QListWidget::item:hover {
                background-color: rgba(255, 255, 255, 0.08);
                color: #ffffff;
            }
            QListWidget::item:selected {
                background-color: rgba(59, 130, 246, 0.2);
                border: 1px solid rgba(59, 130, 246, 0.5);
                color: #3b82f6;
                font-weight: bold;
            }
            QCheckBox {
                color: #cbd5e1;
                spacing: 8px;
            }
            QCheckBox::indicator {
                width: 18px;
                height: 18px;
                border: 1px solid rgba(255, 255, 255, 0.2);
                border-radius: 4px;
                background-color: rgba(15, 23, 42, 0.8);
            }
            QCheckBox::indicator:checked {
                background-color: #10b981;
                border-color: #34d399;
                image: url(C:/Windows/Cursors/arrow_m.cur); /* basic tick trick or empty since we check color */
            }
            QProgressBar {
                border: 1px solid rgba(255, 255, 255, 0.1);
                border-radius: 4px;
                text-align: center;
                background-color: rgba(15, 23, 42, 0.8);
                color: #ffffff;
            }
            QProgressBar::chunk {
                background-color: qlineargradient(x1:0, y1:0, x2:1, y2:0, stop:0 #3b82f6, stop:1 #10b981);
                border-radius: 3px;
            }
        """)

        central_widget = QWidget(self)
        central_widget.setObjectName("CentralWidget")
        self.setCentralWidget(central_widget)

        main_layout = QHBoxLayout(central_widget)
        main_layout.setContentsMargins(15, 15, 15, 15)
        main_layout.setSpacing(15)

        # ----------------- 1. LEFT SIDEBAR: STAGE NAVIGATION -----------------
        sidebar_frame = GlassFrame(self)
        sidebar_frame.setFixedWidth(250)
        sidebar_layout = QVBoxLayout(sidebar_frame)
        sidebar_layout.setContentsMargins(12, 12, 12, 12)

        title_lbl = QLabel("🎭 SeeThrough\n角色量产面板")
        title_lbl.setFont(QFont("Microsoft YaHei", 16, QFont.Bold))
        title_lbl.setStyleSheet("color: #60a5fa; line-height: 1.2;")
        sidebar_layout.addWidget(title_lbl)
        
        div1 = QFrame()
        div1.setFrameShape(QFrame.HLine)
        div1.setStyleSheet("background-color: rgba(255, 255, 255, 0.1);")
        sidebar_layout.addWidget(div1)

        sidebar_layout.addWidget(QLabel("AI 助手后端:"))
        self.cb_ai_route = QComboBox()
        for route_key, label in self._ai_route_choices():
            self.cb_ai_route.addItem(label, route_key)
        sidebar_layout.addWidget(self.cb_ai_route)
        self.in_local_ai_model = QLineEdit(self.ai_cfg.get("local_ai_model", "local-model"))
        self.in_local_ai_model.setPlaceholderText("本地模型名，例如 local-model")
        sidebar_layout.addWidget(self.in_local_ai_model)

        self.stage_list = QListWidget(self)
        self.stage_list.addItem("🔸 1. 概念设计 & 提示词")
        self.stage_list.addItem("🔸 2. 立绘资产 & AI视检")
        self.stage_list.addItem("🔸 3. 标准声音来源")
        self.stage_list.addItem("🔸 4. 角色/服装数据库")
        self.stage_list.addItem("🔸 5. See-through PSD")
        self.stage_list.addItem("🎨 6. 生图执行台")
        self.stage_list.addItem("📚 7. 角色/服装库管理")
        self.stage_list.setCurrentRow(0)
        self.stage_list.currentRowChanged.connect(self.switch_tab)
        self.stage_list.setVerticalScrollBarPolicy(Qt.ScrollBarAlwaysOff)
        self.stage_list.setHorizontalScrollBarPolicy(Qt.ScrollBarAlwaysOff)
        self.stage_list.setFixedHeight(500)
        sidebar_layout.addWidget(self.stage_list)

        self.progress_bar = QProgressBar(self)
        self.progress_bar.setValue(0)
        self.progress_bar.setFixedHeight(18)
        sidebar_layout.addWidget(self.progress_bar)
        sidebar_layout.addStretch()

        main_layout.addWidget(sidebar_frame, stretch=16)

        # ----------------- 2. CENTER STACK: STAGE FORMS -----------------
        self.stage_stack = QStackedWidget(self)

        # --- Tab 1: Prompts Generator ---
        t1_widget = QWidget()
        t1_layout = QVBoxLayout(t1_widget)
        t1_layout.setContentsMargins(0, 0, 0, 0)
        
        t1_scroll = QScrollArea(t1_widget)
        self.t1_scroll = t1_scroll
        t1_scroll.setWidgetResizable(True)
        t1_scroll.setHorizontalScrollBarPolicy(Qt.ScrollBarAlwaysOff)
        t1_scroll.setVerticalScrollBarPolicy(Qt.ScrollBarAsNeeded)
        t1_scroll.setStyleSheet("QScrollArea { background: transparent; border: none; }")
        
        t1_scroll_content = QWidget()
        t1_scroll_content.setStyleSheet("background: transparent;")
        t1_scroll_content_layout = QVBoxLayout(t1_scroll_content)
        t1_scroll_content_layout.setContentsMargins(0, 0, 0, 0)
        t1_scroll_content_layout.setSpacing(18)
        
        # Main Panel: AI Grill Me
        left_frame = GlassFrame(self)
        left_layout = QVBoxLayout(left_frame)
        left_layout.setContentsMargins(18, 18, 18, 18)
        
        lbl_t1 = QLabel("💬 AI 联想设定策划师 (Grill Me) — 交互式概念演进")
        lbl_t1.setFont(QFont("Microsoft YaHei UI", 12, QFont.Bold))
        lbl_t1.setStyleSheet("color: #60a5fa;")
        left_layout.addWidget(lbl_t1)

        lbl_t1_hint = QLabel("先把想法讲给策划师，选择 A/B/C 或继续补充细节；确认后下方会自动生成可用于生图的最终提示词。")
        lbl_t1_hint.setWordWrap(True)
        lbl_t1_hint.setStyleSheet("color: #94a3b8; font-size: 12px;")
        left_layout.addWidget(lbl_t1_hint)
        
        # Message scrollback view
        self.in_grill_chat = WheelPassthroughTextEdit(wheel_lines=2)
        self.in_grill_chat.setReadOnly(True)
        self.in_grill_chat.setMinimumHeight(560)
        self.in_grill_chat.setStyleSheet("""
            QTextEdit {
                background-color: rgba(10, 10, 15, 0.9);
                border: 1px solid rgba(255, 255, 255, 0.08);
                border-radius: 10px;
                color: #cbd5e1;
                font-family: 'Microsoft YaHei UI', 'Segoe UI', 'PingFang SC', sans-serif;
                font-size: 15px;
                padding: 14px;
                selection-background-color: rgba(96, 165, 250, 0.45);
            }
            QScrollBar:vertical {
                width: 12px;
                background: rgba(15, 23, 42, 0.65);
                border-radius: 6px;
                margin: 4px 2px 4px 2px;
            }
            QScrollBar::handle:vertical {
                background: rgba(96, 165, 250, 0.7);
                border-radius: 5px;
                min-height: 56px;
            }
            QScrollBar::handle:vertical:hover {
                background: rgba(147, 197, 253, 0.9);
            }
            QScrollBar::add-line:vertical, QScrollBar::sub-line:vertical {
                height: 0px;
            }
        """)
        left_layout.addWidget(self.in_grill_chat, stretch=1)
        
        # Input row
        grill_in_row = QHBoxLayout()
        self.in_grill_input = QLineEdit()
        self.in_grill_input.setPlaceholderText("在此打字输入您的大致概念，或者直接回复 A/B/C 来选用AI推荐的细节选项...")
        self.in_grill_input.returnPressed.connect(self.send_grill_message)
        grill_in_row.addWidget(self.in_grill_input, stretch=1)
        
        self.btn_grill_send = QPushButton("💬 发送并引导设定")
        self.btn_grill_send.clicked.connect(self.send_grill_message)
        grill_in_row.addWidget(self.btn_grill_send, stretch=0)
        
        self.btn_grill_reset = QPushButton("🔄 重置")
        self.btn_grill_reset.clicked.connect(self.reset_grill_chat)
        grill_in_row.addWidget(self.btn_grill_reset, stretch=0)
        left_layout.addLayout(grill_in_row)
        
        # Status row
        self.lbl_grill_status = QLabel("🟢 准备就绪：输入灵感即可开始！")
        self.lbl_grill_status.setStyleSheet("color: #60a5fa; font-size: 11px;")
        left_layout.addWidget(self.lbl_grill_status)
        
        t1_scroll_content_layout.addWidget(left_frame)
        
        # Output Panel: final prompts and controls
        right_frame = GlassFrame(self)
        right_layout = QVBoxLayout(right_frame)
        right_layout.setContentsMargins(18, 18, 18, 18)
        
        lbl_r1 = QLabel("📋 最终提示词输出区 — 给第 6 关生图执行台使用")
        lbl_r1.setFont(QFont("Microsoft YaHei UI", 12, QFont.Bold))
        lbl_r1.setStyleSheet("color: #10b981;")
        right_layout.addWidget(lbl_r1)

        lbl_r1_hint = QLabel("这个区域不是聊天框：它会把上方讨论出的角色设定整理成可复制到任意生图工具的主提示词与标签式备用提示词。")
        lbl_r1_hint.setWordWrap(True)
        lbl_r1_hint.setStyleSheet("color: #94a3b8; font-size: 12px;")
        right_layout.addWidget(lbl_r1_hint)
        
        # Output Cards (main descriptive prompt & tag-style prompt)
        card_dalle = QVBoxLayout()
        card_dalle.addWidget(QLabel("主提示词（富描述版）/ 实时同步中:"))
        self.txt_dalle = WheelPassthroughTextEdit()
        self.txt_dalle.setReadOnly(True)
        self.txt_dalle.setMaximumHeight(130)
        self.txt_dalle.setStyleSheet("background-color: rgba(15, 23, 42, 0.7); color: #cbd5e1; font-family: 'Consolas', 'Cascadia Code', 'Courier New', monospace; font-size: 12px; padding: 6px;")
        card_dalle.addWidget(self.txt_dalle)
        self.btn_copy_dalle = QPushButton("复制主提示词")
        self.btn_copy_dalle.clicked.connect(lambda: self.copy_to_clipboard(self.txt_dalle.toPlainText()))
        card_dalle.addWidget(self.btn_copy_dalle)
        right_layout.addLayout(card_dalle)
        
        card_imagen = QVBoxLayout()
        card_imagen.addWidget(QLabel("备用提示词（标签/权重版）/ 实时同步中:"))
        self.txt_imagen = WheelPassthroughTextEdit()
        self.txt_imagen.setReadOnly(True)
        self.txt_imagen.setMaximumHeight(130)
        self.txt_imagen.setStyleSheet("background-color: rgba(15, 23, 42, 0.7); color: #cbd5e1; font-family: 'Consolas', 'Cascadia Code', 'Courier New', monospace; font-size: 12px; padding: 6px;")
        card_imagen.addWidget(self.txt_imagen)
        self.btn_copy_imagen = QPushButton("复制备用提示词")
        self.btn_copy_imagen.clicked.connect(lambda: self.copy_to_clipboard(self.txt_imagen.toPlainText()))
        card_imagen.addWidget(self.btn_copy_imagen)
        right_layout.addLayout(card_imagen)
        
        # Toggle Advanced Settings Button
        self.btn_toggle_advanced = QPushButton("⚙️ 展开高级手动参数微调")
        self.btn_toggle_advanced.clicked.connect(self.toggle_advanced_panel)
        self.btn_toggle_advanced.setStyleSheet("""
            QPushButton {
                background-color: rgba(148, 163, 184, 0.1);
                border: 1px solid rgba(148, 163, 184, 0.3);
                color: #cbd5e1;
                font-weight: normal;
            }
            QPushButton:hover {
                background-color: rgba(148, 163, 184, 0.2);
                color: #ffffff;
            }
        """)
        right_layout.addWidget(self.btn_toggle_advanced)
        
        # Collapsible Advanced Settings Panel
        self.advanced_panel = QWidget()
        adv_layout = QVBoxLayout(self.advanced_panel)
        adv_layout.setContentsMargins(0, 5, 0, 0)
        adv_layout.setSpacing(8)
        
        # Fields
        f_layout = QHBoxLayout()
        f_left = QVBoxLayout()
        f_left.addWidget(QLabel("角色名称 (Name):"))
        self.in_name = QLineEdit("Saya")
        f_left.addWidget(self.in_name)
        
        f_left.addWidget(QLabel("画风选择 (Style Category):"))
        self.cb_style = QComboBox()
        self.cb_style.addItem("经典日式立绘 (anime)", "anime")
        self.cb_style.addItem("半写实数码厚涂 (semi_realistic)", "semi_realistic")
        self.cb_style.addItem("Cute Q版二头身 (chibi)", "chibi")
        self.cb_style.addItem("三视图设定图 (character_sheet)", "character_sheet")
        f_left.addWidget(self.cb_style)
        f_layout.addLayout(f_left, stretch=40)
        
        f_right = QVBoxLayout()
        f_right.addWidget(QLabel("五步递进校验阶段 (5-Stage Checking):"))
        self.chk_s1 = QCheckBox("Stage 1 锁死骨骼/发色/眸色")
        self.chk_s2 = QCheckBox("Stage 2 服装分层设计与主配色")
        self.chk_s3 = QCheckBox("Stage 3 站姿比例与手持道具校验")
        self.chk_s4 = QCheckBox("Stage 4 注入纯色背景隔离标签")
        self.chk_s1.setChecked(True)
        self.chk_s2.setChecked(True)
        self.chk_s3.setChecked(True)
        self.chk_s4.setChecked(True)
        f_right.addWidget(self.chk_s1)
        f_right.addWidget(self.chk_s2)
        f_right.addWidget(self.chk_s3)
        f_right.addWidget(self.chk_s4)
        f_layout.addLayout(f_right, stretch=60)
        adv_layout.addLayout(f_layout)
        
        adv_layout.addWidget(QLabel("外貌特征细节 (Appearance Details):"))
        self.in_appear = WheelPassthroughTextEdit("short messy charcoal-black hair, energetic purple eyes, cheerful expression")
        self.in_appear.setMaximumHeight(74)
        self.in_appear.setTabChangesFocus(True)
        adv_layout.addWidget(self.in_appear)
        
        adv_layout.addWidget(QLabel("服装与配饰设计 (Outfit & Layers):"))
        self.in_outfit = WheelPassthroughTextEdit("dark grey witch robe, large bright yellow collar bow, pointed black witch hat with ribbon")
        self.in_outfit.setMaximumHeight(74)
        self.in_outfit.setTabChangesFocus(True)
        adv_layout.addWidget(self.in_outfit)

        adv_layout.addWidget(QLabel("站姿动作/道具 (Pose & Action):"))
        self.in_pose = WheelPassthroughTextEdit("holding a wooden magic broom in one hand, waving happily with the other")
        self.in_pose.setMaximumHeight(74)
        self.in_pose.setTabChangesFocus(True)
        adv_layout.addWidget(self.in_pose)

        btn_gen = QPushButton("✨ 手动重新组装提示词")
        btn_gen.setObjectName("PrimaryActionBtn")
        btn_gen.clicked.connect(self.trigger_prompt_generation)
        adv_layout.addWidget(btn_gen)
        
        # Connect textChanged signals to auto-update in real-time
        self.in_name.textChanged.connect(self.trigger_prompt_generation)
        self.cb_style.currentIndexChanged.connect(self.trigger_prompt_generation)
        self.in_appear.textChanged.connect(self.trigger_prompt_generation)
        self.in_outfit.textChanged.connect(self.trigger_prompt_generation)
        self.in_pose.textChanged.connect(self.trigger_prompt_generation)

        right_layout.addWidget(self.advanced_panel)
        self.advanced_panel.setVisible(False) # Hidden by default on load

        right_layout.addStretch()

        t1_scroll_content_layout.addWidget(right_frame)

        t1_scroll.setWidget(t1_scroll_content)
        t1_layout.addWidget(t1_scroll)
        self.stage_stack.addWidget(t1_widget)

        # --- Tab 2: Visual Review ---
        t2_widget = QWidget()
        t2_layout = QVBoxLayout(t2_widget)
        t2_layout.setContentsMargins(0, 0, 0, 0)

        t2_frame = GlassFrame(self)
        t2_frame_layout = QVBoxLayout(t2_frame)
        t2_frame_layout.setSpacing(14)

        lbl_t2 = QLabel("第 2 关: 立绘资产 & AI 视觉评审")
        lbl_t2.setFont(QFont("Microsoft YaHei", 12, QFont.Bold))
        t2_frame_layout.addWidget(lbl_t2)

        t2_hint = QLabel("目标是竖向全身立绘：透明/纯色背景、完整头发到鞋底、边缘干净、适合后续 see-through 分割与 PSD 拆层。右侧由 AI 视觉判定员给出通过/返工建议。")
        t2_hint.setWordWrap(True)
        t2_hint.setStyleSheet("color: #94a3b8;")
        t2_frame_layout.addWidget(t2_hint)

        t2_body = QHBoxLayout()
        t2_body.setSpacing(14)

        preview_panel = QVBoxLayout()
        self.drop_zone = ImageDropZone(self)
        self.drop_zone.file_dropped.connect(self.load_sprite_image)
        self.drop_zone.setFixedHeight(96)
        preview_panel.addWidget(self.drop_zone)

        btn_select_img = QPushButton("📂 导入竖向立绘图片 (.png/.jpg)")
        btn_select_img.clicked.connect(self.select_sprite_dialog)
        preview_panel.addWidget(btn_select_img)

        self.lbl_img_preview = QLabel("📷 暂无图片载入\n\n这里会按竖向人物立绘预览，不再横向拉扁。")
        self.lbl_img_preview.setAlignment(Qt.AlignCenter)
        self.lbl_img_preview.setMinimumHeight(560)
        self.lbl_img_preview.setStyleSheet("border: 1px solid rgba(255,255,255,0.08); background: rgba(0,0,0,0.22); border-radius: 10px; color: #94a3b8;")
        preview_panel.addWidget(self.lbl_img_preview, stretch=1)
        t2_body.addLayout(preview_panel, stretch=58)

        judge_panel = QVBoxLayout()
        self.lbl_visual_metrics = QLabel("📐 未载入图片：等待尺寸、纵横比、透明度/背景检测。")
        self.lbl_visual_metrics.setWordWrap(True)
        self.lbl_visual_metrics.setStyleSheet("background: rgba(15,23,42,0.65); padding: 10px; border-radius: 8px; color: #cbd5e1;")
        judge_panel.addWidget(self.lbl_visual_metrics)

        btn_visual_judge = QPushButton("🤖 运行 AI 视觉判定员")
        btn_visual_judge.clicked.connect(self.run_visual_judge)
        judge_panel.addWidget(btn_visual_judge)

        self.txt_visual_report = WheelPassthroughTextEdit(wheel_lines=2)
        self.txt_visual_report.setReadOnly(True)
        self.txt_visual_report.setMinimumHeight(360)
        self.txt_visual_report.setText("判定标准：\n1. 竖向全身人物，头发、手、鞋底完整。\n2. 背景透明或纯色，边缘便于抠图。\n3. 服装、飘带、头发层次清晰，适合拆层。\n4. 没有地面平台、复杂透视、强阴影和遮挡。")
        judge_panel.addWidget(self.txt_visual_report, stretch=1)

        rev_box = QHBoxLayout()
        self.btn_pass_sprite = QPushButton("💚 判定通过，进入声音链路")
        self.btn_pass_sprite.setObjectName("PrimaryActionBtn")
        self.btn_pass_sprite.clicked.connect(self.approve_sprite)
        self.btn_reject_sprite = QPushButton("❌ 返工：回第 1/6 关修提示词或重生图")
        self.btn_reject_sprite.clicked.connect(self.reject_sprite)
        rev_box.addWidget(self.btn_pass_sprite)
        rev_box.addWidget(self.btn_reject_sprite)
        judge_panel.addLayout(rev_box)
        t2_body.addLayout(judge_panel, stretch=42)

        t2_frame_layout.addLayout(t2_body, stretch=1)
        t2_layout.addWidget(t2_frame)
        self.stage_stack.addWidget(t2_widget)

        # --- Tab 3: Auditory Review ---
        t3_widget = QWidget()
        t3_layout = QVBoxLayout(t3_widget)
        t3_layout.setContentsMargins(0, 0, 0, 0)

        t3_frame = GlassFrame(self)
        t3_frame_layout = QVBoxLayout(t3_frame)
        t3_frame_layout.setSpacing(12)

        lbl_t3 = QLabel("第 3 关: 标准声音来源三段式流水线")
        lbl_t3.setFont(QFont("Microsoft YaHei", 12, QFont.Bold))
        t3_frame_layout.addWidget(lbl_t3)

        t3_hint = QLabel("这里不是单纯导入一段 WAV。标准流程拆成三段：1) 从动漫/游戏/剧集音频中清洗并分离人声；2) 用 Silero VAD 切句，再用 SpeechBrain ECAPA 按音色聚类成候选说话人，由用户试听并选择角色；3) 从选定角色片段生成 GPT-SoVITS 参考音频并验收。")
        t3_hint.setWordWrap(True)
        t3_hint.setStyleSheet("color: #94a3b8;")
        t3_frame_layout.addWidget(t3_hint)

        # Step 1: source import + Demucs cleanup.
        t3_frame_layout.addWidget(QLabel("① 原始音频来源（动漫/游戏/剧集音频；WAV 可直接处理，其他格式会尝试用 ffmpeg 转为 ep00.wav）:"))
        self.in_voice_path = QLineEdit()
        self.in_voice_path.setReadOnly(True)
        h_voice = QHBoxLayout()
        h_voice.addWidget(self.in_voice_path, stretch=1)
        btn_sel_voice = QPushButton("📂 选择原始音频")
        btn_sel_voice.clicked.connect(self.select_voice_dialog)
        h_voice.addWidget(btn_sel_voice)
        t3_frame_layout.addLayout(h_voice)

        clean_row = QHBoxLayout()
        btn_clean_voice = QPushButton("① 清洗/分离: Demucs 人声提取")
        btn_clean_voice.setObjectName("PrimaryActionBtn")
        btn_clean_voice.clicked.connect(self.run_voice_cleaning)
        clean_row.addWidget(btn_clean_voice)
        self.lbl_voice_clean_status = QLabel("等待原始音频。")
        self.lbl_voice_clean_status.setWordWrap(True)
        self.lbl_voice_clean_status.setStyleSheet("color: #94a3b8;")
        clean_row.addWidget(self.lbl_voice_clean_status, stretch=1)
        t3_frame_layout.addLayout(clean_row)

        # Step 2: VAD + speaker clustering and human selection.
        match_row = QHBoxLayout()
        btn_match_voice = QPushButton("② 按音色分类: Silero VAD + SpeechBrain ECAPA")
        btn_match_voice.clicked.connect(self.run_voice_matching)
        match_row.addWidget(btn_match_voice)
        self.lbl_voice_match_status = QLabel("等待 vocals.wav。")
        self.lbl_voice_match_status.setWordWrap(True)
        self.lbl_voice_match_status.setStyleSheet("color: #94a3b8;")
        match_row.addWidget(self.lbl_voice_match_status, stretch=1)
        t3_frame_layout.addLayout(match_row)

        self.voice_candidate_list = QListWidget()
        self.voice_candidate_list.setMinimumHeight(120)
        self.voice_candidate_list.setStyleSheet("background-color: rgba(15, 23, 42, 0.7); color: #e5e7eb; border: 1px solid rgba(59,130,246,0.35); border-radius: 8px;")
        self.voice_candidate_list.itemDoubleClicked.connect(self.play_selected_voice_candidate)
        t3_frame_layout.addWidget(self.voice_candidate_list)

        speaker_actions = QHBoxLayout()
        btn_refresh_speakers = QPushButton("刷新音色分类列表")
        btn_refresh_speakers.clicked.connect(self.load_voice_candidate_manifest)
        speaker_actions.addWidget(btn_refresh_speakers)
        btn_play_speaker = QPushButton("试听选中音色")
        btn_play_speaker.clicked.connect(self.play_selected_voice_candidate)
        speaker_actions.addWidget(btn_play_speaker)
        btn_choose_speaker = QPushButton("选为角色声音来源")
        btn_choose_speaker.setObjectName("PrimaryActionBtn")
        btn_choose_speaker.clicked.connect(self.choose_voice_speaker)
        speaker_actions.addWidget(btn_choose_speaker)
        t3_frame_layout.addLayout(speaker_actions)

        # Step 3: reference generation and acceptance.
        ref_row = QHBoxLayout()
        btn_build_ref = QPushButton("③ 生成参考音频并对比")
        btn_build_ref.clicked.connect(self.build_voice_reference)
        ref_row.addWidget(btn_build_ref)
        self.lbl_voice_ref_status = QLabel("等待高相似度片段。")
        self.lbl_voice_ref_status.setWordWrap(True)
        self.lbl_voice_ref_status.setStyleSheet("color: #94a3b8;")
        ref_row.addWidget(self.lbl_voice_ref_status, stretch=1)
        t3_frame_layout.addLayout(ref_row)

        self.lbl_voice_status = QLabel("🔊 总状态：未导入音频。")
        self.lbl_voice_status.setWordWrap(True)
        self.lbl_voice_status.setStyleSheet("color: #f59e0b;")
        t3_frame_layout.addWidget(self.lbl_voice_status)

        self.txt_voice_report = WheelPassthroughTextEdit(wheel_lines=2)
        self.txt_voice_report.setReadOnly(True)
        self.txt_voice_report.setMinimumHeight(390)
        self.txt_voice_report.setText("通过标准：\n- 清洗阶段：Demucs 产出 Voice/Elaina/demucs/ep00/vocals.wav。\n- 分类阶段：Silero VAD 切出有效语音段，SpeechBrain ECAPA 提取音色 embedding，并聚类到 Voice/Elaina/speaker_candidates/ep00/speaker_XX。\n- 人工确认：双击或点击试听候选音色，选择“谁是角色”，系统会把该音色片段写入 Voice/Elaina/segments/ep00。\n- 参考阶段：build_ref_audio 最终生成 Voice/Elaina/ref/Elaina_best.wav。")
        t3_frame_layout.addWidget(self.txt_voice_report, stretch=1)

        self.btn_pass_voice = QPushButton("💚 标准链路产物存在，声音来源通过")
        self.btn_pass_voice.setObjectName("PrimaryActionBtn")
        self.btn_pass_voice.clicked.connect(self.approve_voice)
        t3_frame_layout.addWidget(self.btn_pass_voice)

        t3_layout.addWidget(t3_frame)
        self.stage_stack.addWidget(t3_widget)

        # --- Tab 4: Database Sandbox ---
        t4_widget = QWidget()
        t4_layout = QVBoxLayout(t4_widget)
        t4_layout.setContentsMargins(0, 0, 0, 0)

        t4_frame = GlassFrame(self)
        t4_frame_layout = QVBoxLayout(t4_frame)
        t4_frame_layout.setSpacing(12)

        lbl_t4 = QLabel("第 4 关: 角色核心设定 + 服装变体数据库")
        lbl_t4.setFont(QFont("Microsoft YaHei", 12, QFont.Bold))
        t4_frame_layout.addWidget(lbl_t4)

        t4_hint = QLabel("这一关负责把角色资料落库。核心设定 core 保存角色永久不变的身份、性格和关系基调；服装变体 outfit 保存当前服装的由来、适用场景、视觉符号和互动口吻，可由 AI 助手根据前面提示词自动撰写。")
        t4_hint.setWordWrap(True)
        t4_hint.setStyleSheet("color: #94a3b8;")
        t4_frame_layout.addWidget(t4_hint)

        row_ids = QHBoxLayout()
        self.in_character_slug = QComboBox()
        self.in_character_slug.setEditable(True)
        self.in_character_slug.lineEdit().setPlaceholderText("角色ID，例如 elaina")
        row_ids.addWidget(QLabel("角色ID:"))
        row_ids.addWidget(self.in_character_slug, stretch=1)
        self.in_outfit_slug = QLineEdit("modern_urban_night")
        self.in_outfit_slug.setPlaceholderText("服装ID，例如 modern_urban_night")
        row_ids.addWidget(QLabel("服装ID:"))
        row_ids.addWidget(self.in_outfit_slug, stretch=1)
        t4_frame_layout.addLayout(row_ids)

        self.lbl_db_path = QLabel("📦 目标路径：等待角色ID与服装ID...")
        self.lbl_db_path.setStyleSheet("color: #cbd5e1; font-weight: bold; background: rgba(0,0,0,0.3); padding: 10px; border-radius: 6px;")
        t4_frame_layout.addWidget(self.lbl_db_path)

        db_texts = QHBoxLayout()
        left_db = QVBoxLayout()
        left_db.addWidget(QLabel("核心设定 core（角色永久不变部分）:"))
        self.txt_core_lore = WheelPassthroughTextEdit(wheel_lines=2)
        self.txt_core_lore.setMinimumHeight(260)
        self.txt_core_lore.setText("灰之魔女伊蕾娜：银灰长发、紫色眼眸、年轻而自信的旅行魔女。性格自恋但有人情味，热爱旅行、金钱、美食与观察世界。")
        left_db.addWidget(self.txt_core_lore)
        db_texts.addLayout(left_db, stretch=1)

        right_db = QVBoxLayout()
        right_db.addWidget(QLabel("服装变体 outfit（当前皮肤/服装扩展）:"))
        self.txt_outfit_lore = WheelPassthroughTextEdit(wheel_lines=2)
        self.txt_outfit_lore.setMinimumHeight(260)
        self.txt_outfit_lore.setText("现代都市夜行服装：深夜蓝主色，香槟金细节，保留紫色灵魂点缀；适合都市夜晚、霓虹与玻璃反光场景。")
        right_db.addWidget(self.txt_outfit_lore)
        btn_ai_outfit_lore = QPushButton("🤖 AI 助手撰写服装背景")
        btn_ai_outfit_lore.clicked.connect(self.generate_outfit_lore)
        right_db.addWidget(btn_ai_outfit_lore)
        db_texts.addLayout(right_db, stretch=1)
        t4_frame_layout.addLayout(db_texts, stretch=1)

        self.lbl_db_seeding = QLabel("将写入 world_book: core/<角色ID> 与 outfit/<角色ID>/<服装ID>。")
        self.lbl_db_seeding.setWordWrap(True)
        self.lbl_db_seeding.setStyleSheet("color: #94a3b8;")
        t4_frame_layout.addWidget(self.lbl_db_seeding)

        self.btn_mount_db = QPushButton("⚡ 初始化/更新角色服装数据库")
        self.btn_mount_db.setObjectName("PrimaryActionBtn")
        self.btn_mount_db.clicked.connect(self.run_db_sandbox_mounting)
        t4_frame_layout.addWidget(self.btn_mount_db)

        t4_layout.addWidget(t4_frame)
        self.stage_stack.addWidget(t4_widget)

        # --- Tab 5: See-through PSD Preparation ---
        t5_widget = QWidget()
        t5_layout = QVBoxLayout(t5_widget)
        t5_layout.setContentsMargins(0, 0, 0, 0)

        t5_frame = GlassFrame(self)
        t5_frame_layout = QVBoxLayout(t5_frame)
        t5_frame_layout.setSpacing(12)

        lbl_t5 = QLabel("第 5 关: See-through 分割与 PSD 输入执行")
        lbl_t5.setFont(QFont("Microsoft YaHei", 12, QFont.Bold))
        t5_frame_layout.addWidget(lbl_t5)

        t5_hint = QLabel("这里不再校对 Live2D 手势。目标是把第 2 关通过的生成图片送入 see-through 分割/切片流程，并用 Tool/image/psd/align_and_create_psd.py 对齐切片生成 PSD 输入。")
        t5_hint.setWordWrap(True)
        t5_hint.setStyleSheet("color: #94a3b8;")
        t5_frame_layout.addWidget(t5_hint)

        img_row = QHBoxLayout()
        self.in_psd_source = QLineEdit()
        self.in_psd_source.setPlaceholderText("默认使用第 2 关通过的立绘，也可手动选择")
        img_row.addWidget(QLabel("源立绘:"))
        img_row.addWidget(self.in_psd_source, stretch=1)
        btn_psd_img = QPushButton("选择")
        btn_psd_img.clicked.connect(self.select_psd_source_dialog)
        img_row.addWidget(btn_psd_img)
        t5_frame_layout.addLayout(img_row)

        slice_row = QHBoxLayout()
        self.in_slice_dir = QLineEdit(str(Path.home() / "Pictures" / "Elaina" / "Live2D" / "Slices_分层图"))
        slice_row.addWidget(QLabel("切片目录:"))
        slice_row.addWidget(self.in_slice_dir, stretch=1)
        btn_slice_dir = QPushButton("选择")
        btn_slice_dir.clicked.connect(self.select_slice_dir_dialog)
        slice_row.addWidget(btn_slice_dir)
        t5_frame_layout.addLayout(slice_row)

        out_row = QHBoxLayout()
        self.in_psd_output = QLineEdit(str(Path.home() / "Pictures" / "Elaina" / "Live2D" / "see_through_output.psd"))
        out_row.addWidget(QLabel("输出PSD:"))
        out_row.addWidget(self.in_psd_output, stretch=1)
        t5_frame_layout.addLayout(out_row)

        psd_actions = QHBoxLayout()
        btn_prepare_psd = QPushButton("🧩 准备 see-through 输入文件")
        btn_prepare_psd.clicked.connect(self.prepare_see_through_inputs)
        psd_actions.addWidget(btn_prepare_psd)
        btn_run_psd = QPushButton("⚙️ 执行切片对齐生成 PSD")
        btn_run_psd.setObjectName("PrimaryActionBtn")
        btn_run_psd.clicked.connect(self.run_psd_alignment)
        psd_actions.addWidget(btn_run_psd)
        t5_frame_layout.addLayout(psd_actions)

        self.txt_psd_report = WheelPassthroughTextEdit(wheel_lines=2)
        self.txt_psd_report.setReadOnly(True)
        self.txt_psd_report.setMinimumHeight(390)
        self.txt_psd_report.setText("执行标准：\n1. 源立绘复制为 Live2D 工作目录下的 立绘.png。\n2. see-through 产出的切片目录存在，并包含 PNG 分层图。\n3. align_and_create_psd.py 将切片对齐到源立绘画布，输出 PSD。")
        t5_frame_layout.addWidget(self.txt_psd_report, stretch=1)

        self.btn_test_comp = QPushButton("💚 PSD 输入产物已生成，完成工坊流程")
        self.btn_test_comp.setObjectName("PrimaryActionBtn")
        self.btn_test_comp.clicked.connect(self.finish_production)
        t5_frame_layout.addWidget(self.btn_test_comp)

        t5_layout.addWidget(t5_frame)
        self.stage_stack.addWidget(t5_widget)

        # --- Tab 6: Image Generation Workspace ---
        t6_widget = QWidget()
        t6_layout = QVBoxLayout(t6_widget)
        t6_layout.setContentsMargins(0, 0, 0, 0)
        
        t6_frame = GlassFrame(self)
        t6_frame_layout = QVBoxLayout(t6_frame)
        
        lbl_t6 = QLabel("第 6 关: 生图执行台 (Prompt-to-Image Launchpad)")
        lbl_t6.setFont(QFont("Microsoft YaHei", 12, QFont.Bold))
        t6_frame_layout.addWidget(lbl_t6)

        t6_desc = QLabel("这里不再做网页聊天或内嵌浏览器。它只负责承接第 1 关得到的提示词，打开你指定的外部生图工具链接，并把生成后的图片送回第 2 关视检。")
        t6_desc.setWordWrap(True)
        t6_desc.setStyleSheet("color: #cbd5e1;")
        t6_frame_layout.addWidget(t6_desc)

        # Image prompt launchpad only. External web tabs were removed because the
        # workshop should not behave like a browser; it only hands off to a chosen image tool.
        image_launch_body = QHBoxLayout()
        image_launch_body.setContentsMargins(0, 0, 0, 0)
        image_launch_body.setSpacing(12)

        prompt_frame = QFrame()
        prompt_frame.setStyleSheet("background: rgba(10, 10, 15, 0.5); border: 1px solid rgba(255,255,255,0.06); border-radius: 8px;")
        prompt_layout = QVBoxLayout(prompt_frame)
        prompt_layout.setContentsMargins(12, 12, 12, 12)
        prompt_layout.addWidget(QLabel("🧾 生图提示词交付区"))

        prompt_layout.addWidget(QLabel("主提示词（复制到你实际使用的生图网页/本地 WebUI）:"))
        self.txt_stage6_dalle = WheelPassthroughTextEdit()
        self.txt_stage6_dalle.setStyleSheet("background-color: rgba(15, 23, 42, 0.7); color: #cbd5e1; font-family: Consolas, 'Courier New', monospace; font-size: 12px;")
        prompt_layout.addWidget(self.txt_stage6_dalle)

        prompt_layout.addWidget(QLabel("备用/标签式提示词:"))
        self.txt_stage6_imagen = WheelPassthroughTextEdit()
        self.txt_stage6_imagen.setStyleSheet("background-color: rgba(15, 23, 42, 0.7); color: #cbd5e1; font-family: Consolas, 'Courier New', monospace; font-size: 12px;")
        prompt_layout.addWidget(self.txt_stage6_imagen)

        prompt_actions = QHBoxLayout()
        btn_refresh_prompts = QPushButton("同步第 1 关提示词")
        btn_refresh_prompts.clicked.connect(self.refresh_generation_prompts)
        prompt_actions.addWidget(btn_refresh_prompts)
        btn_copy_stage6_dalle = QPushButton("复制主提示词")
        btn_copy_stage6_dalle.clicked.connect(lambda: self.copy_to_clipboard(self.txt_stage6_dalle.toPlainText()))
        prompt_actions.addWidget(btn_copy_stage6_dalle)
        btn_copy_stage6_imagen = QPushButton("复制备用提示词")
        btn_copy_stage6_imagen.clicked.connect(lambda: self.copy_to_clipboard(self.txt_stage6_imagen.toPlainText()))
        prompt_actions.addWidget(btn_copy_stage6_imagen)
        prompt_layout.addLayout(prompt_actions)

        image_launch_body.addWidget(prompt_frame, stretch=3)

        action_frame = QFrame()
        action_frame.setStyleSheet("background: rgba(15, 23, 42, 0.4); border: 1px solid rgba(255,255,255,0.06); border-radius: 8px;")
        action_layout = QVBoxLayout(action_frame)
        action_layout.setContentsMargins(12, 12, 12, 12)
        action_layout.addWidget(QLabel("外部生图入口"))
        action_layout.addWidget(QLabel("这里不再内嵌 GPT/Gemini 网页。保存你真正使用的生图地址，然后用系统浏览器打开。"))

        self.in_image_generation_url = QLineEdit()
        self.in_image_generation_url.setPlaceholderText("例如 http://127.0.0.1:7860 或你的在线生图工具链接")
        action_layout.addWidget(self.in_image_generation_url)

        btn_save_web_cfg = QPushButton("保存生图入口链接")
        btn_save_web_cfg.clicked.connect(self.save_and_apply_config)
        action_layout.addWidget(btn_save_web_cfg)

        btn_open_image_link = QPushButton("打开生图链接")
        btn_open_image_link.setObjectName("PrimaryActionBtn")
        btn_open_image_link.clicked.connect(self.open_image_generation_link)
        action_layout.addWidget(btn_open_image_link)

        btn_import_generated = QPushButton("导入生成图片到第 2 关")
        btn_import_generated.clicked.connect(self.select_sprite_dialog)
        action_layout.addWidget(btn_import_generated)

        btn_go_stage2 = QPushButton("切到第 2 关视检")
        btn_go_stage2.clicked.connect(lambda: self.stage_list.setCurrentRow(1))
        action_layout.addWidget(btn_go_stage2)

        self.lbl_generation_status = QLabel("生图执行台准备就绪：复制提示词，打开外部生图链接，生成后导入第 2 关。")
        self.lbl_generation_status.setWordWrap(True)
        self.lbl_generation_status.setStyleSheet("color: #10b981;")
        action_layout.addWidget(self.lbl_generation_status)
        action_layout.addStretch()
        image_launch_body.addWidget(action_frame, stretch=1)

        t6_frame_layout.addLayout(image_launch_body)
        t6_layout.addWidget(t6_frame)
        self.stage_stack.addWidget(t6_widget)

        # --- Tab 7: Character / Outfit Library Manager ---
        t7_widget = QWidget()
        t7_layout = QVBoxLayout(t7_widget)
        t7_layout.setContentsMargins(0, 0, 0, 0)

        t7_frame = GlassFrame(self)
        t7_frame_layout = QVBoxLayout(t7_frame)
        t7_frame_layout.setSpacing(12)

        lbl_t7 = QLabel("第 7 功能: 角色库与服装库管理")
        lbl_t7.setFont(QFont("Microsoft YaHei", 12, QFont.Bold))
        t7_frame_layout.addWidget(lbl_t7)

        t7_hint = QLabel("这里用于维护已存在角色与服装资产：角色基础提示词、服装专属提示词、世界书条目和后续生图/对话复用资料。它不算流程关卡，是长期资料库。")
        t7_hint.setWordWrap(True)
        t7_hint.setStyleSheet("color: #94a3b8;")
        t7_frame_layout.addWidget(t7_hint)

        lib_top = QHBoxLayout()
        self.library_list = QListWidget()
        self.library_list.setMinimumWidth(260)
        self.library_list.itemClicked.connect(self.load_library_entry)
        lib_top.addWidget(self.library_list, stretch=1)

        lib_editor = QVBoxLayout()
        id_row = QHBoxLayout()
        self.in_library_character = QComboBox()
        self.in_library_character.setEditable(True)
        self.in_library_character.lineEdit().setPlaceholderText("角色ID，例如 elaina")
        self.in_library_outfit = QLineEdit("modern_urban_night")
        self.in_library_outfit.setPlaceholderText("服装ID，例如 modern_urban_night")
        id_row.addWidget(QLabel("角色ID:"))
        id_row.addWidget(self.in_library_character, stretch=1)
        id_row.addWidget(QLabel("服装ID:"))
        id_row.addWidget(self.in_library_outfit, stretch=1)
        lib_editor.addLayout(id_row)

        lib_editor.addWidget(QLabel("角色基础提示词（跨服装复用）:"))
        self.txt_library_core_prompt = WheelPassthroughTextEdit(wheel_lines=2)
        self.txt_library_core_prompt.setMinimumHeight(170)
        lib_editor.addWidget(self.txt_library_core_prompt)

        lib_editor.addWidget(QLabel("服装专属提示词（当前服装/皮肤扩展）:"))
        self.txt_library_outfit_prompt = WheelPassthroughTextEdit(wheel_lines=2)
        self.txt_library_outfit_prompt.setMinimumHeight(170)
        lib_editor.addWidget(self.txt_library_outfit_prompt)

        lib_editor.addWidget(QLabel("资料备注 / 世界书摘要:"))
        self.txt_library_notes = WheelPassthroughTextEdit(wheel_lines=2)
        self.txt_library_notes.setMinimumHeight(150)
        lib_editor.addWidget(self.txt_library_notes)

        lib_actions = QHBoxLayout()
        btn_refresh_library = QPushButton("刷新角色库")
        btn_refresh_library.clicked.connect(self.refresh_library_items)
        lib_actions.addWidget(btn_refresh_library)
        btn_save_library = QPushButton("保存到角色/服装库")
        btn_save_library.setObjectName("PrimaryActionBtn")
        btn_save_library.clicked.connect(self.save_library_entry)
        lib_actions.addWidget(btn_save_library)
        btn_ai_library = QPushButton("AI 助手整理提示词")
        btn_ai_library.clicked.connect(self.generate_library_prompts)
        lib_actions.addWidget(btn_ai_library)
        lib_editor.addLayout(lib_actions)

        self.lbl_library_status = QLabel("准备就绪：刷新后可读取 Config/*_memory.db 中的 core/outfit/prompt 条目。")
        self.lbl_library_status.setWordWrap(True)
        self.lbl_library_status.setStyleSheet("color: #60a5fa;")
        lib_editor.addWidget(self.lbl_library_status)

        lib_top.addLayout(lib_editor, stretch=3)
        t7_frame_layout.addLayout(lib_top, stretch=1)
        t7_layout.addWidget(t7_frame)
        self.stage_stack.addWidget(t7_widget)

        main_layout.addWidget(self.stage_stack, stretch=74)

        # ----------------- 3. RIGHT SIDEBAR: LOGS & NEXT STEP -----------------
        engine_frame = GlassFrame(self)
        engine_frame.setMaximumWidth(230)
        engine_layout = QVBoxLayout(engine_frame)
        engine_layout.setContentsMargins(12, 12, 12, 12)

        lbl_eng_t = QLabel("💡 智能量产决策引擎")
        lbl_eng_t.setFont(QFont("Microsoft YaHei", 11, QFont.Bold))
        lbl_eng_t.setStyleSheet("color: #10b981;")
        engine_layout.addWidget(lbl_eng_t)

        div2 = QFrame()
        div2.setFrameShape(QFrame.HLine)
        div2.setStyleSheet("background-color: rgba(255, 255, 255, 0.1);")
        engine_layout.addWidget(div2)

        engine_layout.addWidget(QLabel("量产阶段决策日志 (Decision Engine Logs):"))
        self.txt_decisions = WheelPassthroughTextEdit()
        self.txt_decisions.setReadOnly(True)
        self.txt_decisions.setStyleSheet("background-color: rgba(10, 10, 15, 0.9); border-color: rgba(255,255,255,0.05); color: #a7f3d0;")
        engine_layout.addWidget(self.txt_decisions)

        engine_layout.addWidget(QLabel("下一步执行建议 (Next Action Suggestion):"))
        self.lbl_suggestion = QLabel("下一步：")
        self.lbl_suggestion.setWordWrap(True)
        self.lbl_suggestion.setStyleSheet("background-color: rgba(59, 130, 246, 0.1); border: 1px solid rgba(59,130,246,0.3); color: #93c5fd; padding: 12px; border-radius: 8px; font-weight: bold; line-height: 1.4;")
        engine_layout.addWidget(self.lbl_suggestion)

        main_layout.addWidget(engine_frame, stretch=10)

    def switch_tab(self, index):
        self.stage_stack.setCurrentIndex(index)
        self.update_decision_engine()
        
        # Smooth fade-in transition
        widget = self.stage_stack.currentWidget()
        if widget:
            opacity_effect = QGraphicsOpacityEffect(widget)
            widget.setGraphicsEffect(opacity_effect)
            
            self.page_fade_anim = QPropertyAnimation(opacity_effect, b"opacity")
            self.page_fade_anim.setDuration(220)
            self.page_fade_anim.setStartValue(0.0)
            self.page_fade_anim.setEndValue(1.0)
            self.page_fade_anim.finished.connect(lambda w=widget: w.setGraphicsEffect(None))
            self.page_fade_anim.start()

    def update_decision_engine(self):
        """Core state machine logic that recalculates progress and predicts the next step."""
        # Calculate progress
        completed_gates = 0
        if self.prompt_generated:
            completed_gates += 1
        if self.sprite_approved:
            completed_gates += 1
        if self.voice_approved:
            completed_gates += 1
        if self.db_initialized:
            completed_gates += 1
        if self.live2d_tested:
            completed_gates += 1
            
        progress_val = int((completed_gates / 5.0) * 100)
        self.progress_bar.setValue(progress_val)

        # Update lists display
        for idx in range(7):
            item = self.stage_list.item(idx)
            if not item:
                continue
            text = item.text().replace("🔸", "").replace("✅", "").replace("⏳", "").replace("🤖", "").replace("🎨", "").replace("📚", "").strip()
            if idx == 0 and self.prompt_generated:
                item.setText(f"✅ {text}")
            elif idx == 1 and self.sprite_approved:
                item.setText(f"✅ {text}")
            elif idx == 2 and self.voice_approved:
                item.setText(f"✅ {text}")
            elif idx == 3 and self.db_initialized:
                item.setText(f"✅ {text}")
            elif idx == 4 and self.live2d_tested:
                item.setText(f"✅ {text}")
            elif idx in (5, 6):
                # Stage 6/7 are persistent utility workspace tabs
                if self.stage_list.currentRow() == idx:
                    item.setText(f"⏳ {text}")
                elif idx == 6:
                    item.setText(f"📚 {text}")
                else:
                    item.setText(f"🎨 {text}")
            else:
                if self.stage_list.currentRow() == idx:
                    item.setText(f"⏳ {text}")
                else:
                    item.setText(f"🔸 {text}")

        # Update DB SANDBOX Path UI dynamically
        slug_widget = getattr(self, "in_character_slug", self.in_name)
        char_slug = (slug_widget.currentText() if hasattr(slug_widget, "currentText") else slug_widget.text()).strip().lower().replace(" ", "_")
        outfit_widget = getattr(self, "in_outfit_slug", self.in_name)
        outfit_slug = (outfit_widget.currentText() if hasattr(outfit_widget, "currentText") else outfit_widget.text()).strip().lower().replace(" ", "_")
        if char_slug and hasattr(self, "lbl_db_path") and not self.db_initialized:
            models_dir = PROJ_ROOT / "Models"
            if models_dir.exists():
                char_title = char_slug.capitalize()
                db_rel_path = f"Models/{char_title}/{char_title}_Memory.db"
                db_abs_path = models_dir / char_title / f"{char_title}_Memory.db"
            else:
                db_rel_path = f"Config/{char_slug}_memory.db"
                db_abs_path = PROJ_ROOT / "Config" / f"{char_slug}_memory.db"
            self.lbl_db_path.setText(f"📦 目标路径：{db_rel_path}\n核心：core/{char_slug}\n服装：outfit/{char_slug}/{outfit_slug or 'default'}\n({db_abs_path})")

        # Build Decision Decision Logs and Suggestion
        logs = []
        logs.append(f"[SYSTEM LOG] Active Character: {self.in_name.text().strip()}")
        logs.append(f"[SYSTEM LOG] Pipeline Progress: {progress_val}%")
        
        if self.prompt_generated:
            logs.append("[PASSED] Gate 1: Concept & AI prompts calibrated.")
        else:
            logs.append("[PENDING] Gate 1: Design prompts required.")

        if self.sprite_approved:
            logs.append(f"[PASSED] Gate 2: Portrait art judged and approved. Path: {Path(self.sprite_path).name}")
        elif self.sprite_path:
            logs.append("[REVIEWING] Gate 2: Image loaded; run visual judge.")
        else:
            logs.append("[PENDING] Gate 2: Awaiting image file.")

        if self.voice_approved:
            logs.append(f"[PASSED] Gate 3: Standard voice source verified. Ref: {Path(self.voice_path).name}")
        elif self.voice_path:
            logs.append("[REVIEWING] Gate 3: Source audio loaded; run cleanup -> timbre matching -> ref build.")
        else:
            logs.append("[PENDING] Gate 3: Awaiting anime/game/episode source audio.")

        if self.db_initialized:
            logs.append("[PASSED] Gate 4: Core + outfit database initialized.")
        else:
            logs.append("[PENDING] Gate 4: Core/outfit DB required.")

        if self.live2d_tested:
            logs.append("[PASSED] Gate 5: See-through PSD input generated.")
        else:
            logs.append("[PENDING] Gate 5: See-through slicing + PSD output required.")

        self.txt_decisions.setText("\n".join(logs))

        # Suggestion Logic State-Machine
        if self.stage_list.currentRow() == 6:
            self.lbl_suggestion.setText(
                "📚 【角色/服装库管理】\n这里用于长期维护角色基础提示词、服装专属提示词和世界书摘要。选中条目后可手动编辑，或用当前选择的 AI 助手整理后保存。"
            )
        elif self.stage_list.currentRow() == 5:
            self.lbl_suggestion.setText(
                "🎨 【生图执行台】\n这里用于把第 1 关得到的提示词真正送去生图。先同步提示词，再打开你保存的外部生图链接；生成完成后导入第 2 关视检。"
            )
        elif not self.prompt_generated:
            self.lbl_suggestion.setText(
                "💡 【第 1 关进行中】\n下一步建议：请在左侧概念设计页面中填入角色的发色、眼球颜色、服装设计和动作姿态，然后点击【AI 灵感组装提示词】按钮以生成专用的绘图提示词卡片。"
            )
        elif not self.sprite_path:
            self.lbl_suggestion.setText(
                "💡 【第 2 关进行中】\n下一步建议：去第 6 关复制主提示词或备用提示词，打开你自己的生图工具生成竖向人物立绘。生图完成后，把图片拖拽或导入到第 2 关。"
            )
        elif not self.sprite_approved:
            self.lbl_suggestion.setText(
                "💡 【第 2 关评审中】\n下一步建议：先运行 AI 视觉判定员，重点看竖向全身、透明/纯色背景、边缘是否适合拆层。通过后再进入声音链路。"
            )
        elif not self.voice_path:
            self.lbl_suggestion.setText(
                "💡 【第 3 关进行中】\n下一步建议：导入动漫/游戏/剧集来源音频。第 ① 段会清洗并分离人声；第 ② 段用主角参考声纹筛选片段；第 ③ 段生成 GPT-SoVITS 参考音频。"
            )
        elif not self.voice_approved:
            self.lbl_suggestion.setText(
                "💡 【第 3 关处理中】\n下一步建议：按 ① 清洗/分离、② 主角声色识别、③ 参考音频生成的顺序走。只有 Elaina_best.wav 存在时才能通过。"
            )
        elif not self.db_initialized:
            self.lbl_suggestion.setText(
                "💡 【第 4 关进行中】\n下一步建议：填写角色ID与服装ID，把永久核心设定和当前服装扩展分别写入 world_book。"
            )
        elif not self.live2d_tested:
            self.lbl_suggestion.setText(
                "💡 【第 5 关进行中】\n下一步建议：准备 see-through 输入图，等待分割 PNG 切片后执行 PSD 对齐脚本，生成后才算工坊闭环。"
            )
        else:
            self.lbl_suggestion.setText(
                "🎉 【工坊流程闭环】\n提示词、立绘、声音来源、角色/服装数据库和 see-through PSD 输入都已完成。"
            )


    @Slot()
    def toggle_advanced_panel(self):
        is_visible = self.advanced_panel.isVisible()
        if is_visible:
            # Smoothly shrink to 0 height
            self.adv_anim = QPropertyAnimation(self.advanced_panel, b"maximumHeight")
            self.adv_anim.setDuration(250)
            self.adv_anim.setStartValue(self.advanced_panel.height())
            self.adv_anim.setEndValue(0)
            self.adv_anim.finished.connect(lambda: self.advanced_panel.setVisible(False))
            self.adv_anim.start()
            self.btn_toggle_advanced.setText("⚙️ 展开高级手动参数微调")
        else:
            self.advanced_panel.setVisible(True)
            self.advanced_panel.setMaximumHeight(0)
            target_h = self.advanced_panel.sizeHint().height()
            
            # Smoothly grow to sizeHint height
            self.adv_anim = QPropertyAnimation(self.advanced_panel, b"maximumHeight")
            self.adv_anim.setDuration(250)
            self.adv_anim.setStartValue(0)
            self.adv_anim.setEndValue(target_h)
            self.adv_anim.finished.connect(lambda: self.advanced_panel.setMaximumHeight(10000))
            self.adv_anim.start()
            self.btn_toggle_advanced.setText("⚙️ 收起高级手动参数微调")

    @Slot()
    def reset_grill_chat(self):
        self.grill_chat_history = [{"role": "system", "content": self.grill_system_prompt}]
        if hasattr(self, 'in_grill_chat'):
            self.in_grill_chat.clear()
            welcome_text = (
                "你好！我是您的 AI 立绘设定策划师。让我们从零开始，一步步定制适合 Live2D 拆件的完美立绘设定！\n\n"
                "💡 <b>第一步：气氛奠定</b><br/>"
                "请在下方输入您对角色的<b>氛围气氛词、色彩基调或最基础的大致轮廓设想</b><br/>"
                "（例如：'神秘幽暗的星空，冰冷高洁的深蓝与月光银色调'，或者 '阳光温暖的春日樱花林，活泼粉色与纯白基调'），我将为您确认并开启设计推进！"
            )
            self.in_grill_chat.append(f"<span style='color:#10b981; font-weight:bold;'>AI 策划师:</span> {welcome_text}\n")
            self.grill_chat_history.append({"role": "assistant", "content": welcome_text})

    @Slot()
    def send_grill_message(self):
        user_text = self.in_grill_input.text().strip()
        if not user_text:
            return

        self.in_grill_chat.append(f"<span style='color:#60a5fa; font-weight:bold;'>旅行者 (User):</span> {user_text}\n")
        self.grill_chat_history.append({"role": "user", "content": user_text})
        self.in_grill_input.clear()

        self.lbl_grill_status.setText("⏳ AI 正在思考与分析特征，请稍候...")
        self.lbl_grill_status.setStyleSheet("color: #f59e0b;")
        self.btn_grill_send.setEnabled(False)

        route_name, local_model = self.selected_ai_route()
        current_state = {
            "name": self.in_name.text().strip(),
            "appearance": self.in_appear.toPlainText().strip(),
            "outfit": self.in_outfit.toPlainText().strip(),
            "pose": self.in_pose.toPlainText().strip(),
        }
        self.grill_worker = PromptGrillWorker(
            chat_history=self.grill_chat_history,
            route_name=route_name,
            local_model=local_model,
            current_state=current_state,
        )
        self.grill_worker.finished_signal.connect(self.on_grill_worker_finished)
        self.grill_worker.start()

    def on_grill_worker_finished(self, text, success):
        self.btn_grill_send.setEnabled(True)
        if success:
            self.lbl_grill_status.setText("🟢 收到回复，已实时同步人设蓝图")
            self.lbl_grill_status.setStyleSheet("color: #10b981;")
            self.grill_chat_history.append({"role": "assistant", "content": text})

            # Clean and display AI message
            cleaned_text = text
            json_block = ""
            
            import re
            m = re.search(r"```json\s*(.*?)\s*```", text, re.DOTALL | re.IGNORECASE)
            if m:
                json_block = m.group(1).strip()
                cleaned_text = text.replace(m.group(0), "").strip()

            self.in_grill_chat.append(f"<span style='color:#10b981; font-weight:bold;'>AI 策划师:</span> {cleaned_text}\n")

            # Auto Scroll to end
            self.in_grill_chat.verticalScrollBar().setValue(
                self.in_grill_chat.verticalScrollBar().maximum()
            )

            # Parse JSON block and automatically update the fields
            if json_block:
                try:
                    import json
                    data = json.loads(json_block)
                    if isinstance(data, dict):
                        # Update main form edit boxes directly in real-time
                        if data.get("name"):
                            self.in_name.setText(str(data["name"]).strip())
                        if data.get("appearance"):
                            self.in_appear.setText(str(data["appearance"]).strip())
                        if data.get("outfit"):
                            self.in_outfit.setText(str(data["outfit"]).strip())
                        if data.get("pose"):
                            self.in_pose.setText(str(data["pose"]).strip())
                            
                        # Re-assemble prompt outputs in real-time
                        self.trigger_prompt_generation()
                except Exception:
                    pass
        else:
            self.in_grill_chat.append(f"<span style='color:#ef4444; font-weight:bold;'>[ERROR]:</span> {text}\n")
            self.lbl_grill_status.setText("❌ 网络请求出错，请检查接口配置和网络代理后重试")
            self.lbl_grill_status.setStyleSheet("color: #ef4444;")


    @Slot()
    def trigger_prompt_generation(self):
        self.char_name = self.in_name.text().strip()
        self.appearance_txt = self.in_appear.toPlainText().strip()
        self.outfit_txt = self.in_outfit.toPlainText().strip()
        self.pose_txt = self.in_pose.toPlainText().strip()
        
        style_key = self.cb_style.currentData()
        style = TEMPLATES["styles"].get(style_key, TEMPLATES["styles"]["anime"])
        
        # Build prompts
        dalle_prompt = (
            f"A masterfully drawn full-body sprite of {self.char_name}. {self.appearance_txt}. {self.outfit_txt}. "
            f"The character is in a {self.pose_txt}. Style: {style['dalle_desc']} "
            f"Background: The character is completely {style['isolation_tags']}."
        )
        
        if style_key == "character_sheet":
            imagen_prompt = (
                f"character design concept sheet, multi-angle view, front view, side view, back view, "
                f"standing full body, orthographic turnaround, {self.char_name}, {self.appearance_txt}, "
                f"{self.outfit_txt}, {style['imagen_tags']}, {style['isolation_tags']} --ar {style['aspect_ratio']}"
            )
        else:
            imagen_prompt = (
                f"full body sprite, {self.char_name}, {self.appearance_txt}, {self.outfit_txt}, "
                f"{self.pose_txt}, {style['imagen_tags']}, {style['isolation_tags']} --ar {style['aspect_ratio']}"
            )

        self.txt_dalle.setText(dalle_prompt)
        self.txt_imagen.setText(imagen_prompt)
        if hasattr(self, "txt_stage6_dalle"):
            self.refresh_generation_prompts()
        
        self.prompt_generated = True
        self.update_decision_engine()

    def copy_to_clipboard(self, text):
        if text:
            clipboard = QApplication.clipboard()
            clipboard.setText(text)

    def refresh_generation_prompts(self):
        self.txt_stage6_dalle.setText(self.txt_dalle.toPlainText())
        self.txt_stage6_imagen.setText(self.txt_imagen.toPlainText())
        self.lbl_generation_status.setText("🟢 已同步第 1 关提示词。复制后粘贴到你指定的外部生图工具即可。")
        self.lbl_generation_status.setStyleSheet("color: #10b981;")

    def _normalize_web_url(self, raw_url: str, fallback: str) -> str:
        url = raw_url.strip() or fallback
        if not url.startswith(("http://", "https://")):
            url = "https://" + url
        return url

    def load_web_url(self, view_attr: str, line_edit: QLineEdit):
        fallback = "https://chatgpt.com" if "openai" in view_attr else "https://gemini.google.com"
        url = self._normalize_web_url(line_edit.text(), fallback)
        line_edit.setText(url)
        view = getattr(self, view_attr, None)
        if WEBENGINE_AVAILABLE and view is not None:
            view.setUrl(QUrl(url))
        else:
            QDesktopService.openUrl(QUrl(url))

    def open_saved_web(self, key: str):
        fallback = "https://chatgpt.com" if key == "openai_web_url" else "https://gemini.google.com"
        url = self._normalize_web_url(self.ai_cfg.get(key, fallback), fallback)
        QDesktopService.openUrl(QUrl(url))

    @Slot()
    def open_image_generation_link(self):
        fallback = "http://127.0.0.1:7860"
        url = self._normalize_web_url(self.in_image_generation_url.text(), fallback)
        self.in_image_generation_url.setText(url)
        self.ai_cfg["image_generation_url"] = url
        save_ai_config(self.ai_cfg)
        QDesktopService.openUrl(QUrl(url))
        self.lbl_generation_status.setText(f"↗ 已打开外部生图链接：{url}")
        self.lbl_generation_status.setStyleSheet("color: #60a5fa;")

    def select_sprite_dialog(self):
        file_path, _ = QFileDialog.getOpenFileName(
            self, "导入角色立绘", "", "Image Files (*.png *.jpg *.jpeg)"
        )
        if file_path:
            self.load_sprite_image(file_path)

    def load_sprite_image(self, file_path):
        self.sprite_path = file_path
        self.sprite_approved = False
        if hasattr(self, "in_psd_source"):
            self.in_psd_source.setText(file_path)
        pixmap = QPixmap(file_path)
        scaled_pixmap = pixmap.scaled(
            self.lbl_img_preview.width() or 640,
            self.lbl_img_preview.height() or 720,
            Qt.KeepAspectRatio,
            Qt.SmoothTransformation,
        )
        self.lbl_img_preview.setPixmap(scaled_pixmap)
        self.drop_zone.setText(f"✔️ 已导入：{Path(file_path).name}")
        self._update_visual_metrics(file_path)
        self.update_decision_engine()

    def _update_visual_metrics(self, file_path: str):
        try:
            pixmap = QPixmap(file_path)
            w, h = pixmap.width(), pixmap.height()
            ratio = h / max(w, 1)
            suffix = Path(file_path).suffix.lower()
            verdict = []
            verdict.append(f"尺寸：{w} x {h}，纵横比 H/W={ratio:.2f}")
            verdict.append("构图：" + ("竖向人物立绘合格" if ratio >= 1.25 else "偏横向/方图，建议重生竖向全身立绘"))
            verdict.append("格式：" + ("PNG，适合透明背景" if suffix == ".png" else "非 PNG，后续抠图/透明度可能变差"))
            self.lbl_visual_metrics.setText("📐 " + "\n".join(verdict))
        except Exception as e:
            self.lbl_visual_metrics.setText(f"📐 图片指标读取失败：{e}")

    def run_visual_judge(self):
        if not self.sprite_path:
            self.txt_visual_report.setText("⚠️ 请先导入立绘图片。")
            return
        pixmap = QPixmap(self.sprite_path)
        w, h = pixmap.width(), pixmap.height()
        ratio = h / max(w, 1)
        notes = ["🤖 AI 视觉判定员报告（本地规则预审 + 可对接 vision_primary）："]
        score = 0
        if ratio >= 1.25:
            score += 30
            notes.append("[PASS] 画布是竖向，符合人物立绘基础构图。")
        else:
            notes.append("[FAIL] 画布偏横向/方形，人物全身立绘应优先竖向长图。")
        if h >= 900:
            score += 20
            notes.append("[PASS] 纵向分辨率足够后续切片和 PSD 对齐。")
        else:
            notes.append("[WARN] 分辨率偏低，建议至少 900px 高以上。")
        if Path(self.sprite_path).suffix.lower() == ".png":
            score += 20
            notes.append("[PASS] PNG 输入更适合透明背景与边缘检查。")
        else:
            notes.append("[WARN] JPG 会损失透明度，建议用 PNG。")
        notes.append("[CHECK] 人物完整性：请确认头发、手指、裙摆/衣角、鞋底没有被裁切。")
        notes.append("[CHECK] 拆层可行性：头发、脸、眼睛、衣领、袖子、裙摆、飘带/道具应边界清楚。")
        notes.append(f"\n预审分：{score}/70。达到 50 分以上可进入人工确认；低于 50 建议回第 1/6 关改提示词重生。")
        self.txt_visual_report.setText("\n".join(notes))

    @Slot()
    def approve_sprite(self):
        if self.sprite_path:
            self.sprite_approved = True
            if hasattr(self, "in_psd_source"):
                self.in_psd_source.setText(self.sprite_path)
            self.stage_list.setCurrentRow(2)
            self.update_decision_engine()

    @Slot()
    def reject_sprite(self):
        self.sprite_path = ""
        self.sprite_approved = False
        self.lbl_img_preview.setPixmap(QPixmap())
        self.lbl_img_preview.setText("📷 暂无图片载入\n\n这里会按竖向人物立绘预览，不再横向拉扁。")
        self.drop_zone.setText("📸 拖拽立绘图片至此，或点击下方的【导入文件】")
        self.lbl_visual_metrics.setText("📐 未载入图片：等待尺寸、纵横比、透明度/背景检测。")
        self.txt_visual_report.setText("已退回。建议去第 1 关修改提示词，或去第 6 关重新生图。")
        self.stage_list.setCurrentRow(0)
        self.update_decision_engine()

    def select_voice_dialog(self):
        file_paths, _ = QFileDialog.getOpenFileNames(
            self,
            "导入原始声音/剧集/游戏音频（支持多选）",
            "",
            "Audio/Video Files (*.wav *.mp3 *.flac *.m4a *.aac *.ogg *.mp4 *.mkv *.webm);;All Files (*)",
        )
        if file_paths:
            self.voice_paths = file_paths
            self.voice_path = file_paths[0]
            self.voice_approved = False
            
            if len(file_paths) == 1:
                self.in_voice_path.setText(file_paths[0])
                self.lbl_voice_status.setText(f"🔊 已导入 {Path(file_paths[0]).name}，请按 ①→②→③ 分段执行。")
            else:
                self.in_voice_path.setText("; ".join(file_paths))
                self.lbl_voice_status.setText(f"🔊 已导入 {len(file_paths)} 个音频 file，请按 ①→②→③ 分段执行。")
                
            if hasattr(self, "lbl_voice_clean_status"):
                self.lbl_voice_clean_status.setText("已载入来源，下一步运行 Demucs 清洗/人声分离。")
                self.lbl_voice_clean_status.setStyleSheet("color: #60a5fa;")
            if hasattr(self, "lbl_voice_match_status"):
                self.lbl_voice_match_status.setText("等待清洗后的 vocals.wav。")
                self.lbl_voice_match_status.setStyleSheet("color: #94a3b8;")
            if hasattr(self, "lbl_voice_ref_status"):
                self.lbl_voice_ref_status.setText("等待高相似度片段。")
                self.lbl_voice_ref_status.setStyleSheet("color: #94a3b8;")
            self.lbl_voice_status.setStyleSheet("color: #60a5fa;")
            self.update_decision_engine()

    def _cosy_python(self) -> str:
        """Get the Python executable path for the CosyVoice3 environment."""
        p = PROJ_ROOT / ".conda" / "envs" / "CosyVoice3" / "python.exe"
        if not p.exists():
            import os
            env_p = os.environ.get("COSYVOICE_PYTHON")
            if env_p and Path(env_p).exists():
                return env_p
            return sys.executable
        return str(p)

    @Slot()
    def build_voice_reference(self):
        try:
            self.lbl_voice_status.setText("⚙️ 正在执行第 ③ 段：智能筛选并合成纯净参考音频 (Elaina_best)...")
            self.lbl_voice_status.setStyleSheet("color: #f59e0b;")
            if hasattr(self, "lbl_voice_ref_status"):
                self.lbl_voice_ref_status.setText("运行中：正在扫描高相似度切片，并通过 noisereduce 进行除噪合成...")
                self.lbl_voice_ref_status.setStyleSheet("color: #f59e0b;")
                
            cmd = [
                self._cosy_python(),
                str(PROJ_ROOT / "Tool" / "voice" / "build_ref_audio.py"),
            ]
            self.voice_ref_worker = CommandWorker(cmd, cwd=PROJ_ROOT)
            self.voice_ref_worker.finished_signal.connect(self.on_voice_ref_finished)
            self.voice_ref_worker.start()
        except Exception as e:
            self.lbl_voice_status.setText(f"❌ 参考音频生成启动失败：{e}")
            self.lbl_voice_status.setStyleSheet("color: #ef4444;")

    def on_voice_ref_finished(self, output: str, success: bool):
        self.txt_voice_report.setText(output[-6000:])
        ref_wav = PROJ_ROOT / "Voice" / "Elaina" / "ref" / "Elaina_best.wav"
        transcript_txt = PROJ_ROOT / "Voice" / "Elaina" / "ref" / "Elaina_best_transcript.txt"
        
        if success and ref_wav.exists():
            prompt_text = ""
            if transcript_txt.exists():
                try:
                    prompt_text = transcript_txt.read_text(encoding="utf-8").strip()
                except Exception:
                    pass
            
            if hasattr(self, "lbl_voice_ref_status"):
                self.lbl_voice_ref_status.setText(f"✅ 完成：Elaina_best.wav 已生成！")
                self.lbl_voice_ref_status.setStyleSheet("color: #10b981;")
            
            self.lbl_voice_status.setText("✅ 第 ③ 段完成！声音参考音频已成功合成并提取 Prompt。")
            self.lbl_voice_status.setStyleSheet("color: #10b981;")
            
            self.voice_path = str(ref_wav)
            report_msg = f"✅ 参考音频已生成！\n路径：{ref_wav}\n"
            if prompt_text:
                report_msg += f"转写 Prompt：\"{prompt_text}\"\n"
            report_msg += "\n您可以点击下方的【💚 标准链路产物存在，声音来源通过】来批准这一阶段！"
            self.txt_voice_report.setText(report_msg)
            self.update_decision_engine()
        else:
            if hasattr(self, "lbl_voice_ref_status"):
                self.lbl_voice_ref_status.setText("❌ 失败：合成参考音频出错，请检查日志。")
                self.lbl_voice_ref_status.setStyleSheet("color: #ef4444;")
            self.lbl_voice_status.setText("❌ 第 ③ 段生成失败，请检查日志。")
            self.lbl_voice_status.setStyleSheet("color: #ef4444;")

    @Slot()
    def approve_voice(self):
        ref_wav = PROJ_ROOT / "Voice" / "Elaina" / "ref" / "Elaina_best.wav"
        if not ref_wav.exists():
            self.lbl_voice_status.setText("⚠️ 未检测到 Elaina_best.wav，请先执行第 ③ 段生成参考音频！")
            self.lbl_voice_status.setStyleSheet("color: #ef4444;")
            self.voice_approved = False
            return
            
        self.voice_path = str(ref_wav)
        self.voice_approved = True
        self.lbl_voice_status.setText("✅ 声音来源认证成功！已批准通过 Stage 3。")
        self.lbl_voice_status.setStyleSheet("color: #10b981;")
        if hasattr(self, "lbl_voice_ref_status"):
            self.lbl_voice_ref_status.setText("✅ 声音来源已通过审核。")
            self.lbl_voice_ref_status.setStyleSheet("color: #10b981;")
            
        self.stage_list.setCurrentRow(3)
        self.update_decision_engine()

    @Slot()
    def run_voice_cleaning(self):
        if not hasattr(self, "voice_paths") or not self.voice_paths:
            if self.voice_path:
                self.voice_paths = [self.voice_path]
            else:
                self.lbl_voice_status.setText("⚠️ 请先导入原始音频。")
                self.lbl_voice_status.setStyleSheet("color: #ef4444;")
                return
        try:
            self.lbl_voice_status.setText("⚙️ 正在执行第 ① 段：来源标准化 + Demucs 人声分离...")
            self.lbl_voice_status.setStyleSheet("color: #f59e0b;")
            if hasattr(self, "lbl_voice_clean_status"):
                self.lbl_voice_clean_status.setText("运行中：复制/转码/合并为 ep00.wav，然后提取 vocals.wav。")
                self.lbl_voice_clean_status.setStyleSheet("color: #f59e0b;")
            self.txt_voice_report.setText("正在执行第 ① 段：\n- 将来源音频合并标准化到 Voice/Elaina/raw/ep00.wav\n- 对 ep00.wav 执行 Demucs two-stems=vocals\n- 产出 Voice/Elaina/demucs/ep00/vocals.wav\n\n如果来源不是 WAV，需要系统能调用 ffmpeg。")
            cmd = [
                self._cosy_python(),
                str(PROJ_ROOT / "Tool" / "voice" / "workshop_voice_clean.py"),
                "--source",
            ]
            for p in self.voice_paths:
                cmd.append(p)
            cmd.extend(["--episode", "0"])
            self.voice_clean_worker = CommandWorker(cmd, cwd=PROJ_ROOT)
            self.voice_clean_worker.finished_signal.connect(self.on_voice_clean_finished)
            self.voice_clean_worker.start()
        except Exception as e:
            self.lbl_voice_status.setText(f"❌ 清洗链路启动失败：{e}")
            self.lbl_voice_status.setStyleSheet("color: #ef4444;")

    def on_voice_clean_finished(self, output: str, success: bool):
        self.txt_voice_report.setText(output[-6000:])
        vocals = PROJ_ROOT / "Voice" / "Elaina" / "demucs" / "ep00" / "vocals.wav"
        if not vocals.exists():
            vocals = PROJ_ROOT / "Voice" / "Elaina" / "demucs" / "htdemucs_ft" / "ep00" / "vocals.wav"
        if not vocals.exists():
            vocals = PROJ_ROOT / "Voice" / "Elaina" / "demucs" / "htdemucs" / "ep00" / "vocals.wav"
        raw = PROJ_ROOT / "Voice" / "Elaina" / "raw" / "ep00.wav"
        if success:
            if hasattr(self, "lbl_voice_clean_status"):
                self.lbl_voice_clean_status.setText(f"完成：{vocals.name if vocals.exists() else raw.name} 已准备。")
                self.lbl_voice_clean_status.setStyleSheet("color: #10b981;")
            if hasattr(self, "lbl_voice_match_status"):
                self.lbl_voice_match_status.setText("可继续第 ② 段：切句并匹配主角声色。")
                self.lbl_voice_match_status.setStyleSheet("color: #60a5fa;")
            self.lbl_voice_status.setText("✅ 第 ① 段完成。请继续运行主角声色识别。")
            self.lbl_voice_status.setStyleSheet("color: #10b981;")
        else:
            if hasattr(self, "lbl_voice_clean_status"):
                self.lbl_voice_clean_status.setText("失败：请查看日志，常见原因是 Demucs/ffmpeg 环境不可用。")
                self.lbl_voice_clean_status.setStyleSheet("color: #ef4444;")
            self.lbl_voice_status.setText("❌ 第 ① 段清洗失败，请查看日志。")
            self.lbl_voice_status.setStyleSheet("color: #ef4444;")
        self.update_decision_engine()

    @Slot()
    def run_voice_matching(self):
        vocals = PROJ_ROOT / "Voice" / "Elaina" / "demucs" / "ep00" / "vocals.wav"
        if not vocals.exists():
            vocals = PROJ_ROOT / "Voice" / "Elaina" / "demucs" / "htdemucs_ft" / "ep00" / "vocals.wav"
        if not vocals.exists():
            vocals = PROJ_ROOT / "Voice" / "Elaina" / "demucs" / "htdemucs" / "ep00" / "vocals.wav"
        if not vocals.exists():
            self.lbl_voice_status.setText("⚠️ 未找到 Voice/Elaina/demucs/ep00/vocals.wav。请先运行第 ① 段清洗/分离。")
            self.lbl_voice_status.setStyleSheet("color: #ef4444;")
            return
        self.lbl_voice_status.setText("🧠 正在执行第 ② 段：Silero VAD 切句 + SpeechBrain ECAPA 按音色分类...")
        self.lbl_voice_status.setStyleSheet("color: #f59e0b;")
        if hasattr(self, "lbl_voice_match_status"):
            self.lbl_voice_match_status.setText("运行中：正在把 vocals.wav 分成候选说话人。")
            self.lbl_voice_match_status.setStyleSheet("color: #f59e0b;")
        self.txt_voice_report.setText("正在执行第 ② 段：\n- 读取 Demucs 产出的 vocals.wav\n- Silero VAD 切出有效语音段\n- SpeechBrain ECAPA 提取每段音色 embedding\n- 按相似度自动聚类到 speaker_01、speaker_02 ...\n- 生成 Models/Elaina/Voice/speaker_candidates/ep00/manifest.json\n\n完成后请在列表中试听并选择“谁是角色”。")
        cmd = [self._cosy_python(), str(PROJ_ROOT / "Tool" / "voice" / "workshop_voice_cluster.py"), "--episode", "0"]
        self.voice_worker = CommandWorker(cmd, cwd=PROJ_ROOT)
        self.voice_worker.finished_signal.connect(self.on_voice_pipeline_finished)
        self.voice_worker.start()

    @Slot()
    def run_voice_pipeline(self):
        # Backward-compatible hook kept for older buttons/build artifacts.
        self.run_voice_matching()

    def on_voice_pipeline_finished(self, output: str, success: bool):
        self.txt_voice_report.setText(output[-6000:])
        if success:
            self.load_voice_candidate_manifest()
            if hasattr(self, "lbl_voice_match_status"):
                self.lbl_voice_match_status.setText("完成：候选音色已分组。请试听并选择角色。")
                self.lbl_voice_match_status.setStyleSheet("color: #10b981;")
            if hasattr(self, "lbl_voice_ref_status"):
                self.lbl_voice_ref_status.setText("等待你选定角色音色后再生成参考音频。")
                self.lbl_voice_ref_status.setStyleSheet("color: #94a3b8;")
            self.lbl_voice_status.setText("✅ 第 ② 段完成。请试听候选音色并选择角色。")
            self.lbl_voice_status.setStyleSheet("color: #10b981;")
        else:
            if hasattr(self, "lbl_voice_match_status"):
                self.lbl_voice_match_status.setText("失败：请查看日志，常见原因是模型环境不可用或无有效语音片段。")
                self.lbl_voice_match_status.setStyleSheet("color: #ef4444;")
            self.lbl_voice_status.setText("❌ 第 ② 段音色分类失败，请查看日志。")
            self.lbl_voice_status.setStyleSheet("color: #ef4444;")
        self.update_decision_engine()

    def load_voice_candidate_manifest(self):
        if not hasattr(self, "voice_candidate_list"):
            return
        self.voice_candidate_list.clear()
        manifest_path = PROJ_ROOT / "Voice" / "Elaina" / "speaker_candidates" / "ep00" / "manifest.json"
        if not manifest_path.exists():
            self.voice_candidate_list.addItem("尚无音色分类结果。请先运行第 ② 段。")
            return
        try:
            data = json.loads(manifest_path.read_text(encoding="utf-8"))
            for speaker in data.get("speakers", []):
                item = QListWidgetItem(
                    f"{speaker['id']} | {speaker.get('segments', 0)} 段 | {speaker.get('duration', 0):.1f}s | 双击试听"
                )
                item.setData(Qt.UserRole, speaker)
                self.voice_candidate_list.addItem(item)
            if self.voice_candidate_list.count() == 0:
                self.voice_candidate_list.addItem("未生成候选说话人。")
        except Exception as e:
            self.voice_candidate_list.addItem(f"读取音色分类失败：{e}")

    @Slot()
    def play_selected_voice_candidate(self, item=None):
        if not hasattr(self, "voice_candidate_list"):
            return
        item = self.voice_candidate_list.currentItem()
        if item is None:
            self.lbl_voice_status.setText("⚠️ 请先选中一个音色分类。")
            self.lbl_voice_status.setStyleSheet("color: #ef4444;")
            return
        speaker = item.data(Qt.UserRole)
        if not isinstance(speaker, dict):
            return
        samples = speaker.get("samples") or []
        if not samples:
            self.lbl_voice_status.setText("⚠️ 这个音色分类没有可试听样本。")
            self.lbl_voice_status.setStyleSheet("color: #ef4444;")
            return
        sample_path = Path(samples[0])
        QDesktopService.openUrl(QUrl.fromLocalFile(str(sample_path)))
        self.lbl_voice_status.setText(f"▶️ 正在用系统播放器试听：{speaker.get('id', 'speaker')} 的样本。")
        self.lbl_voice_status.setStyleSheet("color: #60a5fa;")

    @Slot()
    def choose_voice_speaker(self):
        item = self.voice_candidate_list.currentItem() if hasattr(self, "voice_candidate_list") else None
        if item is None:
            self.lbl_voice_status.setText("⚠️ 请先选中一个候选音色。")
            self.lbl_voice_status.setStyleSheet("color: #ef4444;")
            return
        speaker = item.data(Qt.UserRole)
        if not isinstance(speaker, dict):
            self.lbl_voice_status.setText("⚠️ 当前条目不是有效候选音色。")
            self.lbl_voice_status.setStyleSheet("color: #ef4444;")
            return
        try:
            import shutil
            import wave
            src_dir = Path(speaker["path"])
            wavs = sorted(src_dir.glob("*.wav"))
            if not wavs:
                raise RuntimeError("候选音色目录没有 wav 文件。")
            out_dir = PROJ_ROOT / "Voice" / "Elaina" / "segments" / "ep00"
            out_dir.mkdir(parents=True, exist_ok=True)
            for old in out_dir.glob("ep00_seg*.wav"):
                old.unlink()
            metadata = []
            for idx, wav in enumerate(wavs):
                out = out_dir / f"ep00_seg{idx:04d}_sim0.99.wav"
                shutil.copy2(wav, out)
                try:
                    with wave.open(str(out), "rb") as wf:
                        duration = wf.getnframes() / float(wf.getframerate())
                except Exception:
                    duration = 0.0
                metadata.append({
                    "episode": "ep00",
                    "path": str(out.relative_to(PROJ_ROOT)),
                    "similarity": 0.99,
                    "duration": duration,
                    "speaker_cluster": speaker.get("id", ""),
                    "text": "",
                })
            (out_dir / "metadata.json").write_text(json.dumps(metadata, ensure_ascii=False, indent=2), encoding="utf-8")
            if hasattr(self, "lbl_voice_ref_status"):
                self.lbl_voice_ref_status.setText(f"已选择 {speaker.get('id')}，可继续第 ③ 段生成参考音频。")
                self.lbl_voice_ref_status.setStyleSheet("color: #60a5fa;")
            self.lbl_voice_status.setText(f"✅ 已将 {speaker.get('id')} 设为角色声音来源，共 {len(wavs)} 段。")
            self.lbl_voice_status.setStyleSheet("color: #10b981;")
            self.txt_voice_report.setText(f"已选择角色音色：{speaker.get('id')}\n来源目录：{src_dir}\n已写入：{out_dir}\n\n下一步：点击第 ③ 段生成 Elaina_best.wav。")
            self.update_decision_engine()
        except Exception as e:
            self.lbl_voice_status.setText(f"❌ 引入候选音色失败：{e}")
            self.lbl_voice_status.setStyleSheet("color: #ef4444;")

    @Slot()
    def generate_outfit_lore(self):
        char_name = self.in_name.text().strip() or "未命名角色"
        char_slug = self.in_character_slug.currentText().strip() if hasattr(self, "in_character_slug") else "character"
        outfit_slug = self.in_outfit_slug.text().strip() if hasattr(self, "in_outfit_slug") else "default"
        prompt_context = ""
        if hasattr(self, "txt_prompt_preview"):
            prompt_context = self.txt_prompt_preview.toPlainText().strip()
        system = (
            "你是角色量产工坊的服装世界书助手。请根据角色核心设定、当前服装ID和生图提示词，"
            "撰写可直接写入 world_book 的服装变体背景。要求：中文，具体，克制，不要空泛；"
            "包含服装来源/象征、适合场景、角色穿上它时的状态与互动口吻、可触发的话题。"
        )
        user = (
            f"角色名：{char_name}\n"
            f"角色ID：{char_slug}\n"
            f"服装ID：{outfit_slug}\n"
            f"核心设定：\n{self.txt_core_lore.toPlainText().strip()}\n\n"
            f"当前服装草稿：\n{self.txt_outfit_lore.toPlainText().strip()}\n\n"
            f"前面生成的生图提示词/视觉设定：\n{prompt_context}\n"
        )
        self.lbl_db_seeding.setText("⏳ AI 助手正在撰写服装背景...")
        self.lbl_db_seeding.setStyleSheet("color: #f59e0b;")
        route_name, local_model = self.selected_ai_route()
        self.outfit_lore_worker = PromptGrillWorker([
            {"role": "system", "content": system},
            {"role": "user", "content": user},
        ], route_name=route_name, local_model=local_model)
        self.outfit_lore_worker.finished_signal.connect(self.on_outfit_lore_finished)
        self.outfit_lore_worker.start()

    def on_outfit_lore_finished(self, text: str, success: bool):
        if success:
            self.txt_outfit_lore.setText(text.strip())
            self.lbl_db_seeding.setText("✅ AI 助手已生成服装背景，可继续写入角色/服装数据库。")
            self.lbl_db_seeding.setStyleSheet("color: #10b981;")
        else:
            self.lbl_db_seeding.setText(f"❌ AI 服装背景生成失败：{text}")
            self.lbl_db_seeding.setStyleSheet("color: #ef4444;")

    def _library_db_path(self, char_slug: str) -> Path:
        char_title = char_slug.capitalize()
        models_dir = PROJ_ROOT / "Models"
        if models_dir.exists():
            return models_dir / char_title / f"{char_title}_Memory.db"
        return PROJ_ROOT / "Config" / f"{char_slug.lower().replace(' ', '_')}_memory.db"

    def _ensure_world_book(self, db_path: Path):
        db_path.parent.mkdir(parents=True, exist_ok=True)
        conn = sqlite3.connect(str(db_path))
        cur = conn.cursor()
        cur.execute("CREATE TABLE IF NOT EXISTS world_book (key TEXT PRIMARY KEY, value TEXT NOT NULL, is_active INTEGER DEFAULT 1, source TEXT DEFAULT 'manual', created_at DATETIME DEFAULT CURRENT_TIMESTAMP)")
        conn.commit()
        return conn

    @Slot()
    def refresh_library_items(self):
        if not hasattr(self, "library_list"):
            return
        self.library_list.clear()
        dbs = []
        config_dir = PROJ_ROOT / "Config"
        if config_dir.exists():
            dbs.extend(sorted(config_dir.glob("*_memory.db")))
        models_dir = PROJ_ROOT / "Models"
        if models_dir.exists():
            model_dbs = []
            for d in models_dir.iterdir():
                if d.is_dir():
                    db_file = d / f"{d.name}_Memory.db"
                    if db_file.exists():
                        model_dbs.append(db_file)
            dbs.extend(sorted(model_dbs))
        if not dbs:
            self.library_list.addItem("暂无角色库数据库。可先在第 4 关初始化。")
            return
        for db_path in dbs:
            if db_path.parent.parent.name == "Models":
                char_slug = db_path.parent.name.lower()
            else:
                char_slug = db_path.stem.replace("_memory", "").lower()
            try:
                conn = self._ensure_world_book(db_path)
                cur = conn.cursor()
                cur.execute("SELECT key FROM world_book WHERE key LIKE 'outfit/%' OR key LIKE 'prompt/outfit/%' ORDER BY key")
                outfit_keys = [row[0] for row in cur.fetchall()]
                conn.close()
                outfit_ids = set()
                for key in outfit_keys:
                    parts = key.split("/")
                    if len(parts) >= 3:
                        outfit_ids.add(parts[-1])
                if outfit_ids:
                    for outfit_id in sorted(outfit_ids):
                        item = QListWidgetItem(f"{char_slug} / {outfit_id}")
                        item.setData(Qt.UserRole, {"character": char_slug, "outfit": outfit_id})
                        self.library_list.addItem(item)
                else:
                    item = QListWidgetItem(f"{char_slug} / default")
                    item.setData(Qt.UserRole, {"character": char_slug, "outfit": "default"})
                    self.library_list.addItem(item)
            except Exception as e:
                self.library_list.addItem(f"{char_slug}: 读取失败 {e}")
        self.lbl_library_status.setText("已刷新角色/服装库。")
        self.lbl_library_status.setStyleSheet("color: #10b981;")
        self.refresh_character_dropdowns()

    @Slot()
    def load_library_entry(self, item=None):
        item = self.library_list.currentItem() if hasattr(self, "library_list") else None
        if not item:
            return
        data = item.data(Qt.UserRole)
        if not isinstance(data, dict):
            return
        char_slug = data.get("character", "")
        outfit_slug = data.get("outfit", "default")
        self.in_library_character.setCurrentText(char_slug)
        self.in_library_outfit.setText(outfit_slug)
        db_path = self._library_db_path(char_slug)
        try:
            conn = self._ensure_world_book(db_path)
            cur = conn.cursor()
            keys = {
                "core_prompt": f"prompt/core/{char_slug}",
                "outfit_prompt": f"prompt/outfit/{char_slug}/{outfit_slug}",
                "core_lore": f"core/{char_slug}",
                "outfit_lore": f"outfit/{char_slug}/{outfit_slug}",
            }
            values = {}
            for name, key in keys.items():
                cur.execute("SELECT value FROM world_book WHERE key=?", (key,))
                row = cur.fetchone()
                values[name] = row[0] if row else ""
            conn.close()
            self.txt_library_core_prompt.setText(values["core_prompt"] or values["core_lore"])
            self.txt_library_outfit_prompt.setText(values["outfit_prompt"])
            self.txt_library_notes.setText(values["outfit_lore"] or values["core_lore"])
            self.lbl_library_status.setText(f"已载入：{char_slug} / {outfit_slug}")
            self.lbl_library_status.setStyleSheet("color: #60a5fa;")
        except Exception as e:
            self.lbl_library_status.setText(f"❌ 载入失败：{e}")
            self.lbl_library_status.setStyleSheet("color: #ef4444;")

    @Slot()
    def save_library_entry(self):
        char_slug = self.in_library_character.currentText().strip().lower().replace(" ", "_")
        outfit_slug = self.in_library_outfit.text().strip().lower().replace(" ", "_") or "default"
        if not char_slug:
            self.lbl_library_status.setText("⚠️ 请填写角色ID。")
            self.lbl_library_status.setStyleSheet("color: #ef4444;")
            return
        try:
            db_path = self._library_db_path(char_slug)
            conn = self._ensure_world_book(db_path)
            cur = conn.cursor()
            entries = {
                f"prompt/core/{char_slug}": self.txt_library_core_prompt.toPlainText().strip(),
                f"prompt/outfit/{char_slug}/{outfit_slug}": self.txt_library_outfit_prompt.toPlainText().strip(),
                f"library/notes/{char_slug}/{outfit_slug}": self.txt_library_notes.toPlainText().strip(),
            }
            for key, value in entries.items():
                cur.execute("INSERT OR REPLACE INTO world_book (key, value, is_active, source) VALUES (?, ?, 1, 'workshop_library')", (key, value))
            conn.commit()
            conn.close()
            self.lbl_library_status.setText(f"✅ 已保存角色库条目：{char_slug} / {outfit_slug}")
            self.lbl_library_status.setStyleSheet("color: #10b981;")
            self.refresh_library_items()
        except Exception as e:
            self.lbl_library_status.setText(f"❌ 保存失败：{e}")
            self.lbl_library_status.setStyleSheet("color: #ef4444;")

    @Slot()
    def generate_library_prompts(self):
        char_slug = self.in_library_character.currentText().strip() or "character"
        outfit_slug = self.in_library_outfit.text().strip() or "default"
        system = (
            "你是角色资产库维护助手。请把用户给出的角色资料整理成可长期复用的提示词。"
            "输出必须包含三个明确字段：角色基础提示词、服装专属提示词、资料备注。"
            "角色基础提示词只写跨服装不变内容；服装专属提示词只写当前服装/皮肤；资料备注写设计意图、可触发话题和注意事项。"
        )
        user = (
            f"角色ID：{char_slug}\n服装ID：{outfit_slug}\n\n"
            f"现有角色基础提示词：\n{self.txt_library_core_prompt.toPlainText().strip()}\n\n"
            f"现有服装专属提示词：\n{self.txt_library_outfit_prompt.toPlainText().strip()}\n\n"
            f"备注/世界书摘要：\n{self.txt_library_notes.toPlainText().strip()}\n"
        )
        route_name, local_model = self.selected_ai_route()
        self.lbl_library_status.setText("⏳ AI 助手正在整理角色库提示词...")
        self.lbl_library_status.setStyleSheet("color: #f59e0b;")
        self.library_ai_worker = PromptGrillWorker([
            {"role": "system", "content": system},
            {"role": "user", "content": user},
        ], route_name=route_name, local_model=local_model)
        self.library_ai_worker.finished_signal.connect(self.on_library_prompts_finished)
        self.library_ai_worker.start()

    def on_library_prompts_finished(self, text: str, success: bool):
        if not success:
            self.lbl_library_status.setText(f"❌ AI 整理失败：{text}")
            self.lbl_library_status.setStyleSheet("color: #ef4444;")
            return
        import re
        cleaned = text.strip()
        def section(name: str) -> str:
            pattern = rf"{name}[：:]\s*(.*?)(?=\n\s*(?:角色基础提示词|服装专属提示词|资料备注)[：:]|\Z)"
            m = re.search(pattern, cleaned, flags=re.S)
            return m.group(1).strip() if m else ""
        core = section("角色基础提示词")
        outfit = section("服装专属提示词")
        notes = section("资料备注")
        if core:
            self.txt_library_core_prompt.setText(core)
        if outfit:
            self.txt_library_outfit_prompt.setText(outfit)
        self.txt_library_notes.setText(notes or cleaned)
        self.lbl_library_status.setText("✅ AI 已整理资料。请检查后点击保存到角色/服装库。")
        self.lbl_library_status.setStyleSheet("color: #10b981;")

    @Slot()
    def run_db_sandbox_mounting(self):
        char_slug = self.in_character_slug.text().strip().lower().replace(" ", "_") or self.in_name.text().strip().lower().replace(" ", "_")
        outfit_slug = self.in_outfit_slug.text().strip().lower().replace(" ", "_") or "default"
        if not char_slug:
            self.lbl_db_seeding.setText("⚠️ 请先填写角色ID。")
            self.lbl_db_seeding.setStyleSheet("color: #ef4444;")
            return
        try:
            init_db(char_slug)
            db_path = PROJ_ROOT / "Config" / f"{char_slug}_memory.db"
            conn = sqlite3.connect(str(db_path))
            cur = conn.cursor()
            cur.execute("CREATE TABLE IF NOT EXISTS world_book (key TEXT PRIMARY KEY, value TEXT NOT NULL, is_active INTEGER DEFAULT 1, source TEXT DEFAULT 'manual', created_at DATETIME DEFAULT CURRENT_TIMESTAMP)")
            core_key = f"core/{char_slug}"
            outfit_key = f"outfit/{char_slug}/{outfit_slug}"
            cur.execute("INSERT OR REPLACE INTO world_book (key, value, is_active, source) VALUES (?, ?, 1, 'workshop_core')", (core_key, self.txt_core_lore.toPlainText().strip()))
            cur.execute("INSERT OR REPLACE INTO world_book (key, value, is_active, source) VALUES (?, ?, 1, 'workshop_outfit')", (outfit_key, self.txt_outfit_lore.toPlainText().strip()))
            conn.commit()
            conn.close()
            self.db_initialized = True
            self.lbl_db_path.setText(f"📦 目标路径：Config/{char_slug}_memory.db\n核心：{core_key}\n服装：{outfit_key}")
            self.lbl_db_seeding.setText("✅ 已写入角色核心设定与当前服装扩展设定。")
            self.lbl_db_seeding.setStyleSheet("color: #10b981;")
            self.stage_list.setCurrentRow(4)
            self.update_decision_engine()
        except Exception as e:
            self.lbl_db_seeding.setText(f"⚠️ 数据库挂载失败: {e}")
            self.lbl_db_seeding.setStyleSheet("color: #ef4444;")

    def select_psd_source_dialog(self):
        file_path, _ = QFileDialog.getOpenFileName(self, "选择 see-through 源立绘", "", "Image Files (*.png *.jpg *.jpeg)")
        if file_path:
            self.in_psd_source.setText(file_path)

    def select_slice_dir_dialog(self):
        directory = QFileDialog.getExistingDirectory(self, "选择 see-through 切片目录")
        if directory:
            self.in_slice_dir.setText(directory)

    @Slot()
    def prepare_see_through_inputs(self):
        src = Path(self.in_psd_source.text().strip() or self.sprite_path)
        if not src.exists():
            self.txt_psd_report.setText("⚠️ 源立绘不存在。请先在第 2 关导入并通过立绘，或手动选择源图。")
            return
        try:
            import shutil
            work_dir = Path.home() / "Pictures" / "Elaina" / "Live2D"
            work_dir.mkdir(parents=True, exist_ok=True)
            target = work_dir / "立绘.png"
            shutil.copy2(src, target)
            self.in_psd_source.setText(str(target))
            self.txt_psd_report.setText(
                f"✅ 已准备 see-through 输入：\n源图：{target}\n\n下一步：使用 see-through 对该图片进行分割，输出 PNG 切片到：\n{self.in_slice_dir.text()}\n\n之后点击“执行切片对齐生成 PSD”。"
            )
        except Exception as e:
            self.txt_psd_report.setText(f"❌ 准备输入失败：{e}")

    @Slot()
    def run_psd_alignment(self):
        slice_dir = Path(self.in_slice_dir.text().strip())
        output_psd = Path(self.in_psd_output.text().strip())
        if not slice_dir.exists():
            self.txt_psd_report.setText("⚠️ 切片目录不存在。请先通过 see-through 生成分层 PNG 切片。")
            return
        if not any(slice_dir.glob("*.png")):
            self.txt_psd_report.setText("⚠️ 切片目录中没有 PNG 文件，无法对齐生成 PSD。")
            return
        self.txt_psd_report.setText("⚙️ 正在执行 PSD 对齐脚本...")
        cmd = [sys.executable, str(PROJ_ROOT / "Tool" / "image" / "psd" / "align_and_create_psd.py"), "--source", self.in_psd_source.text().strip(), "--slices", str(slice_dir), "--output", str(output_psd)]
        self.psd_worker = CommandWorker(cmd, cwd=PROJ_ROOT)
        self.psd_worker.finished_signal.connect(self.on_psd_finished)
        self.psd_worker.start()

    def on_psd_finished(self, output: str, success: bool):
        self.txt_psd_report.setText(output[-6000:])
        if success and Path(self.in_psd_output.text().strip()).exists():
            self.live2d_tested = True
            self.txt_psd_report.append("\n✅ PSD 已生成，see-through 输入链路通过。")
        else:
            self.live2d_tested = False
            self.txt_psd_report.append("\n❌ PSD 未生成，请检查切片目录和源图路径。")
        self.update_decision_engine()

    @Slot()
    def update_live2d_state(self):
        # Backward-compatible hook; Stage 5 is now driven by PSD output existence.
        output_text = self.in_psd_output.text().strip() if hasattr(self, "in_psd_output") else ""
        self.live2d_tested = bool(output_text) and Path(output_text).exists()
        self.update_decision_engine()

    @Slot()
    def finish_production(self):
        if self.live2d_tested and self.db_initialized and self.voice_approved and self.sprite_approved:
            self.txt_decisions.append("\n👑 [SUCCESS] 角色工坊流程闭环：提示词、立绘、声音、数据库、PSD 输入均已通过。")
            self.lbl_suggestion.setText("🎉 工坊流程完成：现在已经有可进入 SeeThrough/PSD 后续绑定的角色资产包。")
            self.lbl_suggestion.setStyleSheet("background-color: rgba(16, 185, 129, 0.15); border: 1px solid rgba(16, 185, 129, 0.4); color: #a7f3d0;")
        else:
            self.lbl_suggestion.setText("⚠️ 仍有环节未通过：请确认立绘、声音参考、角色/服装数据库与 PSD 输出均完成。")

    def populate_config_ui(self):
        if hasattr(self, "cb_ai_route"):
            saved_route = self.ai_cfg.get("ai_route", "reason_primary")
            idx = self.cb_ai_route.findData(saved_route)
            if idx >= 0:
                self.cb_ai_route.setCurrentIndex(idx)
        if hasattr(self, "in_local_ai_model"):
            self.in_local_ai_model.setText(self.ai_cfg.get("local_ai_model", "local-model"))
        if hasattr(self, "in_image_generation_url"):
            self.in_image_generation_url.setText(self.ai_cfg.get("image_generation_url", "http://127.0.0.1:7860"))
        if hasattr(self, "library_list"):
            self.refresh_library_items()
        self.refresh_generation_prompts()

    def apply_proxy_to_webengine(self, proxy_str):
        if WEBENGINE_AVAILABLE and proxy_str.strip():
            try:
                p_url = QUrl(proxy_str.strip())
                proxy = QNetworkProxy()
                
                scheme = p_url.scheme().lower()
                if "socks" in scheme:
                    proxy.setType(QNetworkProxy.Socks5Proxy)
                else:
                    proxy.setType(QNetworkProxy.HttpProxy)
                    
                proxy.setHostName(p_url.host())
                proxy.setPort(p_url.port())
                QNetworkProxy.setApplicationProxy(proxy)
            except Exception as e:
                print(f"[PROXY WARN] Failed to apply proxy to WebEngine: {e}")

    @Slot()
    def save_and_apply_config(self):
        if hasattr(self, "in_image_generation_url"):
            self.ai_cfg["image_generation_url"] = self._normalize_web_url(
                self.in_image_generation_url.text(),
                "http://127.0.0.1:7860",
            )
        if hasattr(self, "cb_ai_route"):
            self.ai_cfg["ai_route"] = self.cb_ai_route.currentData() or "reason_primary"
        if hasattr(self, "in_local_ai_model"):
            self.ai_cfg["local_ai_model"] = self.in_local_ai_model.text().strip() or "local-model"
        save_ai_config(self.ai_cfg)
        if hasattr(self, "lbl_generation_status"):
            self.lbl_generation_status.setText("✔️ 生图入口链接与 AI 助手后端选择已保存。")
            self.lbl_generation_status.setStyleSheet("color: #10b981;")

def main():
    app = QApplication(sys.argv)
    window = CharacterProductionWindow()
    window.show()
    sys.exit(app.exec())


if __name__ == "__main__":
    main()

