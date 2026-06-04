from __future__ import annotations

from typing import Any, Callable

import requests

from Loader.config_loader import RuntimeConfig
from Service.providers.openai_compat_client import OpenAICompatClient
from Service.agent.tools import execute_tool, get_agent_tools


MAX_AGENT_ITERATIONS = 3


def run_agent_chat_with_tools(
    *,
    config: RuntimeConfig,
    clients: dict[str, OpenAICompatClient],
    system_prompt: str,
    messages: list[dict[str, Any]],
    tools: list[dict[str, Any]] | None = None,
    execute_tool_func: Callable[[str, str], str] = execute_tool,
    max_iterations: int = MAX_AGENT_ITERATIONS,
) -> dict[str, Any]:
    """Run a non-streaming chat turn, resolving model tool calls before returning."""
    route = config.reason_primary
    client = clients.get(route.provider)
    if client is None:
        raise ValueError(f"Unsupported provider for reason_primary: {route.provider}")

    active_tools = get_agent_tools() if tools is None else tools
    response_msg: dict[str, Any] | None = None

    for _ in range(max_iterations):
        response_msg = _request_agent_message(
            config=config,
            client=client,
            model=route.model,
            provider_name=route.provider,
            clients=clients,
            system_prompt=system_prompt,
            messages=messages,
            tools=active_tools,
        )
        if not response_msg:
            return {}

        messages.append(response_msg)
        tool_calls = response_msg.get("tool_calls")
        if not tool_calls:
            return response_msg

        for tool_call in tool_calls:
            tool_name = tool_call["function"]["name"]
            arguments = tool_call["function"]["arguments"]
            tool_result = execute_tool_func(tool_name, arguments)
            messages.append(
                {
                    "role": "tool",
                    "tool_call_id": tool_call["id"],
                    "name": tool_name,
                    "content": tool_result,
                }
            )

    return messages[-1] if messages else (response_msg or {})


def _request_agent_message(
    *,
    config: RuntimeConfig,
    client: OpenAICompatClient,
    model: str,
    provider_name: str,
    clients: dict[str, OpenAICompatClient],
    system_prompt: str,
    messages: list[dict[str, Any]],
    tools: list[dict[str, Any]],
) -> dict[str, Any]:
    try:
        return client.chat_agent(
            model=model,
            system_prompt=system_prompt,
            messages=messages,
            tools=tools,
        )
    except (requests.ReadTimeout, requests.ConnectionError) as exc:
        backup = config.reason_backup
        backup_client = clients.get(backup.provider)
        if backup_client is not None:
            try:
                return backup_client.chat_agent(
                    model=backup.model,
                    system_prompt=system_prompt,
                    messages=messages,
                    tools=tools,
                )
            except requests.RequestException:
                pass
        raise RuntimeError(f"Model request failed: {exc}") from exc
    except requests.HTTPError as exc:
        status = exc.response.status_code if exc.response is not None else "unknown"
        raise RuntimeError(f"Provider '{provider_name}' returned HTTP {status}.") from exc
    except requests.RequestException as exc:
        raise RuntimeError(f"Provider request failed unexpectedly: {exc}") from exc
