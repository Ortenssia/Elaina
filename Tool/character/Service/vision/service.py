from __future__ import annotations

from pathlib import Path

from Loader.config_loader import RuntimeConfig
from Service.providers.client_factory import build_openai_compat_clients


class VisionService:
    def __init__(self, config: RuntimeConfig) -> None:
        self.config = config
        self.clients = build_openai_compat_clients(
            config,
            max_tokens_cap=512,
            temperature_override=0.2,
        )

    def describe(self, user_instruction: str, image_paths: list[str | Path] | None = None) -> str:
        """Describe one or more images using a multimodal vision model.

        If image_paths is empty/None, falls back to text-only mode
        (keeping backward compatibility with placeholder behavior).
        """
        route = self.config.vision_primary
        client = self.clients.get(route.provider)
        if client is None:
            raise ValueError(f"Unsupported provider for vision_primary: {route.provider}")

        system_prompt = (
            "You are a vision-to-text summarizer. "
            "Describe the image content factually and concisely. "
            "Focus on what is visible: people, objects, text, UI elements, scenes. "
            "If there is text in the image, transcribe it accurately."
        )

        if image_paths:
            valid = [p for p in image_paths if Path(p).exists()]
            if valid:
                return client.chat_vision(
                    model=route.model,
                    system_prompt=system_prompt,
                    user_text=user_instruction,
                    image_paths=valid,
                )

        # Text-only fallback
        prompt = (
            "Summarize visual context for a downstream reasoning model. "
            "Keep it factual and concise.\n\n"
            f"User visual request: {user_instruction}"
        )
        return client.chat(
            model=route.model,
            system_prompt=system_prompt,
            user_prompt=prompt,
        )

    def compare_images(
        self,
        image_path_1: str | Path,
        image_path_2: str | Path,
        prompt: str | None = None,
    ) -> str:
        """Compare two images using a multimodal vision model.

        Returns the model's textual analysis/verdict.
        """
        route = self.config.vision_primary
        client = self.clients.get(route.provider)
        if client is None:
            raise ValueError(f"Unsupported provider for vision_primary: {route.provider}")

        p1 = Path(image_path_1)
        p2 = Path(image_path_2)
        if not p1.exists():
            raise FileNotFoundError(f"Image 1 not found: {p1}")
        if not p2.exists():
            raise FileNotFoundError(f"Image 2 not found: {p2}")

        system_prompt = (
            "You are a visual comparison assistant. Analyze the two provided images carefully "
            "and answer the user's comparison request precisely."
        )

        if not prompt:
            prompt = "Compare these two images and describe if they contain the same subject, character, or object."

        return client.chat_vision(
            model=route.model,
            system_prompt=system_prompt,
            user_text=prompt,
            image_paths=[p1, p2],
        )

