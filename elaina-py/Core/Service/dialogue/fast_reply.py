import yaml
from pathlib import Path
import re
from typing import Optional, Tuple

class FastReplyManager:
    """Manages fast replies for high-frequency phrases to bypass the LLM and provide instant responses."""
    
    def __init__(self, config_path: str | Path):
        self.config_path = Path(config_path)
        self.replies: list[dict] = []
        self._load_config()

    def _load_config(self):
        """Load fast replies from YAML config."""
        if not self.config_path.exists():
            return
            
        try:
            with open(self.config_path, "r", encoding="utf-8") as f:
                data = yaml.safe_load(f)
                if data and "fast_replies" in data:
                    self.replies = data["fast_replies"]
        except Exception as e:
            print(f"[FastReplyManager] Failed to load config: {e}")

    def get_fast_reply(self, user_text: str) -> Optional[Tuple[str, str, Optional[str]]]:
        """
        Check if the user's text matches a fast reply trigger.
        Returns a tuple of (zh_text, ja_text, audio_path) if matched, otherwise None.
        """
        if not self.replies or not user_text:
            return None
            
        # Clean up punctuation for simpler matching
        clean_text = re.sub(r'[^\w\s]', '', user_text).strip()
        
        for item in self.replies:
            triggers = item.get("triggers", [])
            for trigger in triggers:
                if trigger in clean_text:
                    zh_reply = item.get("reply_zh", "")
                    ja_reply = item.get("reply_ja", "")
                    audio_path = item.get("audio_path", None)
                    return (zh_reply, ja_reply, audio_path)
                    
        return None
