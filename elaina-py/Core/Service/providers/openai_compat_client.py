from __future__ import annotations

import base64
from pathlib import Path
from typing import Any, Generator
import json

import requests


class OpenAICompatClient:
    def __init__(
        self,
        base_url: str,
        api_key: str,
        timeout_seconds: int = 60,
        max_tokens: int = 96,
        temperature: float = 0.4,
    ) -> None:
        self.base_url = base_url.rstrip("/")
        self.api_key = api_key
        self.timeout_seconds = timeout_seconds
        self.max_tokens = max_tokens
        self.temperature = temperature

    def _validate_url(self) -> str:
        if not self.base_url or not (
            self.base_url.startswith("http://") or self.base_url.startswith("https://")
        ):
            raise ValueError(
                "Provider base_url is empty or invalid. "
                "Set a full URL like https://api.deepseek.com/v1 in .env."
            )
        return f"{self.base_url}/chat/completions"

    def _headers(self) -> dict[str, str]:
        return {
            "Authorization": f"Bearer {self.api_key}",
            "Content-Type": "application/json",
        }

    def chat(self, model: str, system_prompt: str, user_prompt: str) -> str:
        url = self._validate_url()
        payload: dict[str, Any] = {
            "model": model,
            "messages": [
                {"role": "system", "content": system_prompt},
                {"role": "user", "content": user_prompt},
            ],
            "temperature": self.temperature,
            "max_tokens": self.max_tokens,
            "stream": False,
        }
        response = requests.post(
            url,
            json=payload,
            headers=self._headers(),
            timeout=self.timeout_seconds,
        )
        response.raise_for_status()
        return self._extract_text(response.json())

    def chat_agent(self, model: str, system_prompt: str, messages: list[dict[str, Any]], tools: list[dict[str, Any]] | None = None) -> dict[str, Any]:
        """Send a request with full message history and optional tools."""
        url = self._validate_url()
        payload: dict[str, Any] = {
            "model": model,
            "messages": [{"role": "system", "content": system_prompt}] + messages,
            "temperature": self.temperature,
            "max_tokens": self.max_tokens,
            "stream": False,
        }
        if tools:
            payload["tools"] = tools

        response = requests.post(
            url,
            json=payload,
            headers=self._headers(),
            timeout=self.timeout_seconds,
        )
        response.raise_for_status()
        
        choices = response.json().get("choices", [])
        if not choices:
            return {}
        return choices[0].get("message", {})

    def chat_agent_stream(
        self, model: str, system_prompt: str, messages: list[dict[str, Any]]
    ) -> Generator[str, None, None]:
        """Send a streaming request with full message history."""
        url = self._validate_url()
        payload: dict[str, Any] = {
            "model": model,
            "messages": [{"role": "system", "content": system_prompt}] + messages,
            "temperature": self.temperature,
            "max_tokens": self.max_tokens,
            "stream": True,
        }

        response = requests.post(
            url,
            json=payload,
            headers=self._headers(),
            timeout=self.timeout_seconds,
            stream=True,
        )
        response.raise_for_status()

        for line in response.iter_lines():
            if not line:
                continue
            decoded_line = line.decode("utf-8").strip()
            if decoded_line.startswith("data:"):
                data_str = decoded_line[5:].strip()
                if data_str == "[DONE]":
                    break
                try:
                    data = json.loads(data_str)
                    choices = data.get("choices", [])
                    if choices:
                        delta = choices[0].get("delta", {})
                        content = delta.get("content")
                        if content:
                            yield content
                except Exception:
                    pass

    def chat_vision(
        self,
        model: str,
        system_prompt: str,
        user_text: str,
        image_paths: list[str | Path],
    ) -> str:
        """Send multimodal request with images + text.

        Uses OpenAI-compatible vision format:
        content = [text, image_url, image_url, ...]
        """
        url = self._validate_url()

        # Build content array
        content: list[dict[str, Any]] = []
        for img_path in image_paths:
            path = Path(img_path)
            content.append(self._encode_image(path))

        content.append({"type": "text", "text": user_text})

        payload = {
            "model": model,
            "messages": [
                {"role": "system", "content": system_prompt},
                {"role": "user", "content": content},
            ],
            "temperature": 0.2,
            "max_tokens": self.max_tokens,
            "stream": False,
        }
        response = requests.post(
            url,
            json=payload,
            headers=self._headers(),
            timeout=self.timeout_seconds,
        )
        response.raise_for_status()
        return self._extract_text(response.json())

    @staticmethod
    def _encode_image(path: Path) -> dict[str, Any]:
        ext = path.suffix.lower().lstrip(".")
        mime_map = {
            "jpg": "jpeg", "jpeg": "jpeg", "png": "png",
            "gif": "gif", "webp": "webp", "bmp": "bmp",
        }
        mime = mime_map.get(ext, "jpeg")
        data = base64.b64encode(path.read_bytes()).decode("ascii")
        return {
            "type": "image_url",
            "image_url": {"url": f"data:image/{mime};base64,{data}"},
        }

    @staticmethod
    def _extract_text(data: dict[str, Any]) -> str:
        choices = data.get("choices") or []
        if not choices:
            return "[empty response]"

        message = choices[0].get("message") or {}
        content = message.get("content")

        if isinstance(content, str) and content.strip():
            return content.strip()

        if isinstance(content, list):
            parts: list[str] = []
            for item in content:
                if isinstance(item, dict):
                    txt = item.get("text")
                    if isinstance(txt, str) and txt.strip():
                        parts.append(txt.strip())
                elif isinstance(item, str) and item.strip():
                    parts.append(item.strip())
            if parts:
                return "\n".join(parts)

        return "[no final answer returned]"
