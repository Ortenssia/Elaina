import json

from Service.agent.tools import execute_tool, get_agent_tools


def test_agent_tools_exclude_dangerous_tools_by_default(monkeypatch):
    monkeypatch.delenv("ELAINA_ENABLE_DANGEROUS_AGENT_TOOLS", raising=False)

    tool_names = {tool["function"]["name"] for tool in get_agent_tools()}

    assert "web_search" in tool_names
    assert "read_file" in tool_names
    assert "write_file" not in tool_names
    assert "run_terminal_command" not in tool_names


def test_read_file_is_limited_to_approved_project_paths():
    result = execute_tool("read_file", json.dumps({"filepath": "pyproject.toml"}))

    assert "[project]" in result


def test_read_file_rejects_env_file():
    result = execute_tool("read_file", json.dumps({"filepath": ".env"}))

    assert "Error reading file:" in result


def test_dangerous_tools_return_disabled_message(monkeypatch):
    monkeypatch.delenv("ELAINA_ENABLE_DANGEROUS_AGENT_TOOLS", raising=False)

    result = execute_tool("run_terminal_command", json.dumps({"command": "echo hello"}))

    assert "run_terminal_command is disabled" in result
