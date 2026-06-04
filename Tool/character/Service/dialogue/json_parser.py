from __future__ import annotations

import json
import re
from typing import Any


def parse_json_object_response(response_text: str) -> dict[str, Any]:
    """Parse a model JSON object response, tolerating fenced markdown blocks."""
    content = extract_json_object_text(response_text)
    data = json.loads(content)
    if not isinstance(data, dict):
        raise ValueError("Expected a JSON object response.")
    return data


def extract_json_object_text(response_text: str) -> str:
    content = response_text.strip()
    match = re.search(r"```(?:json)?\s*(.*?)\s*```", content, re.DOTALL | re.IGNORECASE)
    if match:
        return match.group(1).strip()
    if content.startswith("```"):
        return content.replace("```", "").strip()
    
    # Robust fallback: extract from the first '{' to the last '}'
    start_idx = content.find("{")
    end_idx = content.rfind("}")
    if start_idx != -1 and end_idx != -1:
        return content[start_idx:end_idx+1].strip()
        
    return content
