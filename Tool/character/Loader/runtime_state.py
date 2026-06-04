from dataclasses import dataclass


@dataclass
class RuntimeState:
    mode: str = "standard"
    vision_enabled: bool = True
