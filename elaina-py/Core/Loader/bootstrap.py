from pathlib import Path

from Loader.config_loader import load_runtime_config
from Loader.env_loader import load_dotenv
from Loader.runtime_paths import get_config_dir, get_project_root
from Service.speech.asr import ASRService
from Loader.runtime_service import RuntimeService
from Service.dialogue.service import DialogueService
from Service.dialogue.task_router import TaskRouter
from Service.speech.tts import TTSService
from Service.vision.service import VisionService


def _get_root_dir() -> Path:
    return get_project_root()


def build_runtime() -> RuntimeService:
    root_dir = _get_root_dir()
    load_dotenv(root_dir / ".env")
    config_dir = get_config_dir()
    runtime_config = load_runtime_config(config_dir)
    reason_service = DialogueService(runtime_config)
    vision_service = VisionService(runtime_config)
    asr_service = ASRService(runtime_config)
    tts_service = TTSService(runtime_config)
    router = TaskRouter(
        reasoner=reason_service,
        vision=vision_service,
        asr=asr_service,
        tts=tts_service,
    )
    service = RuntimeService(task_router=router)
    service.config = runtime_config
    return service
