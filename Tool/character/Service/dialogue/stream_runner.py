from __future__ import annotations

from typing import Any, Generator

import requests

from Loader.config_loader import RuntimeConfig
from Service.providers.openai_compat_client import OpenAICompatClient


def stream_agent_chat(
    *,
    config: RuntimeConfig,
    clients: dict[str, OpenAICompatClient],
    system_prompt: str,
    messages: list[dict[str, Any]],
) -> Generator[str, None, None]:
    route = config.reason_primary
    client = clients.get(route.provider)
    if client is None:
        raise ValueError(f"Unsupported provider for reason_primary: {route.provider}")

    try:
        yield from client.chat_agent_stream(
            model=route.model,
            system_prompt=system_prompt,
            messages=messages,
        )
    except (requests.ReadTimeout, requests.ConnectionError) as exc:
        backup = config.reason_backup
        backup_client = clients.get(backup.provider)
        if backup_client is None:
            raise RuntimeError(f"Stream request failed: {exc}") from exc

        try:
            yield from backup_client.chat_agent_stream(
                model=backup.model,
                system_prompt=system_prompt,
                messages=messages,
            )
        except requests.RequestException:
            raise RuntimeError(f"Stream request failed: {exc}") from exc
