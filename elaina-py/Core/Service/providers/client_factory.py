from __future__ import annotations

from Loader.config_loader import RuntimeConfig
from Service.providers.openai_compat_client import OpenAICompatClient


def build_openai_compat_clients(
    config: RuntimeConfig,
    *,
    max_tokens_cap: int | None = None,
    temperature_override: float | None = None,
) -> dict[str, OpenAICompatClient]:
    clients: dict[str, OpenAICompatClient] = {}
    for name, provider in config.providers.items():
        max_tokens = provider.max_tokens
        if max_tokens_cap is not None:
            max_tokens = min(max_tokens, max_tokens_cap)
        clients[name] = OpenAICompatClient(
            base_url=provider.base_url,
            api_key=provider.api_key,
            timeout_seconds=provider.timeout_seconds,
            max_tokens=max_tokens,
            temperature=provider.temperature
            if temperature_override is None
            else temperature_override,
        )
    return clients
