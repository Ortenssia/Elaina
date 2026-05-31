#!/usr/bin/env python
# -*- coding: utf-8 -*-
"""Visual-Language Model (VLM) Multi-modal Character Verification.

This script calls Aliyun's Qwen3.5-Omni models via compatible-mode API
to compare a cropped face frame with a reference image of Elaina to verify identity.
"""
import os
import sys
import json
import base64
import argparse
from pathlib import Path
import requests

# Reconfigure stdout/stderr for robust Windows terminal print execution
if sys.platform.startswith("win"):
    sys.stdout.reconfigure(encoding='utf-8', errors='replace')
    sys.stderr.reconfigure(encoding='utf-8', errors='replace')


def load_env_file():
    """Manually parse .env file to avoid external package dependencies."""
    curr = Path(__file__).resolve().parent
    for _ in range(6):
        env_path = curr / ".env"
        if env_path.exists():
            with open(env_path, 'r', encoding='utf-8') as f:
                for line in f:
                    line = line.strip()
                    if not line or line.startswith("#"):
                        continue
                    if "=" in line:
                        k, v = line.split("=", 1)
                        v = v.strip().strip('"').strip("'")
                        os.environ[k.strip()] = v
            break
        curr = curr.parent


# Load environment configuration
load_env_file()

# Determine Aliyun endpoints
DEFAULT_BASE_URL = os.environ.get("MULTIMODELAPI_BASE_URL", os.environ.get("SPEECHAPI_BASE_URL", "https://dashscope.aliyuncs.com/compatible-mode/v1"))
DEFAULT_API_KEY = os.environ.get("MULTIMODELAPI_API_KEY", os.environ.get("SPEECHAPI_API_KEY", ""))
DEFAULT_MODEL = "qwen3.5-omni-plus-2026-03-15"


def encode_image_base64(image_path: Path) -> str:
    """Encode local image file to base64 string."""
    with open(image_path, "rb") as image_file:
        encoded = base64.b64encode(image_file.read()).decode('utf-8')
    # Guess mime type based on extension
    ext = image_path.suffix.lower().replace(".", "")
    mime = "image/jpeg" if ext in ["jpg", "jpeg"] else f"image/{ext}"
    return f"data:{mime};base64,{encoded}"


def extract_json_payload(text: str) -> dict:
    """Robustly extract and parse JSON from LLM/VLM text response."""
    text = text.strip()
    try:
        return json.loads(text)
    except Exception:
        pass
        
    start = text.find('{')
    end = text.rfind('}')
    if start != -1 and end != -1 and end > start:
        json_str = text[start:end+1]
        try:
            return json.loads(json_str)
        except Exception:
            pass
            
    raise ValueError(f"Failed to find valid JSON block in content: {text[:100]}...")


def query_vlm_compare(target_img_path: Path, ref_img_path: Path, api_url: str, api_key: str, model: str) -> dict:
    """Send two images to Qwen Omni/Image model for visual similarity and character matching."""
    try:
        target_b64 = encode_image_base64(target_img_path)
        ref_b64 = encode_image_base64(ref_img_path)
    except Exception as e:
        return {"is_same_character": False, "error": f"Image read error: {e}", "reason": "Failed to load image files."}
        
    prompt = """Compare these two anime character face crops.
Image 1 is a face crop from a dialogue scene.
Image 2 is the reference face of the main character, Elaina (イレイナ) - characterized by long ash-gray hair, purple eyes, and her witch hat or school uniform.

Determine if the character in Image 1 is the same character as in Image 2 (Elaina).
Consider hair color, eye shape/color, and facial features.

You must output your decision in strict JSON format. Do not write any markdown codeblock or extra text.
Format:
{
  "is_same_character": true or false,
  "confidence": 0.0 to 1.0,
  "reason": "Provide a brief structural explanation (e.g. matching hair/eye color, hair style differences)."
}
"""

    headers = {
        "Content-Type": "application/json",
        "Authorization": f"Bearer {api_key}"
    }
    
    # Standard OpenAI Vision API format
    data = {
        "model": model,
        "messages": [
            {
                "role": "user",
                "content": [
                    {"type": "text", "text": prompt},
                    {
                        "type": "image_url",
                        "image_url": {"url": target_b64}
                    },
                    {
                        "type": "image_url",
                        "image_url": {"url": ref_b64}
                    }
                ]
            }
        ],
        "temperature": 0.1,
        "response_format": {"type": "json_object"}
    }
    
    try:
        response = requests.post(api_url, headers=headers, json=data, timeout=40)
        response.raise_for_status()
        result = response.json()
        content = result["choices"][0]["message"]["content"]
        return extract_json_payload(content)
    except Exception as e:
        return {"is_same_character": False, "error": str(e), "reason": "VLM request failed, fallback to False."}


def main():
    parser = argparse.ArgumentParser(description="Verify character identity using Aliyun Qwen Omni/Image vision model.")
    parser.add_argument("target_image", type=str, help="Path to target cropped face image")
    parser.add_argument("ref_image", type=str, help="Path to Elaina reference face image")
    parser.add_argument("--api-url", type=str, default=DEFAULT_BASE_URL, help="Aliyun compatible endpoint url")
    parser.add_argument("--api-key", type=str, default=DEFAULT_API_KEY, help="Aliyun compatible api key")
    parser.add_argument("--model", type=str, default=DEFAULT_MODEL, help="VLM model identifier")
    args = parser.parse_args()
    
    target_path = Path(args.target_image)
    ref_path = Path(args.ref_image)
    
    if not target_path.exists():
        print(f"Error: Target image {target_path} not found!")
        sys.exit(1)
    if not ref_path.exists():
        print(f"Error: Reference image {ref_path} not found!")
        sys.exit(1)
        
    # Enforce valid Aliyun visual models
    valid_vision_models = [
        "qwen3.5-omni-plus-2026-03-15",
        "qwen3.5-omni-plus-realtime",
        "qwen3.5-omni-flash-realtime-2026-03-15",
        "qwen-image-2.0-pro",
        "qwen-image-2.0",
        "qwen3-vl-plus",
        "qwen2.5-vl-32b-instruct"
    ]
    if args.model not in valid_vision_models:
        print(f"Error: Model '{args.model}' is not a validated Aliyun vision model. Choose from: {valid_vision_models}")
        sys.exit(1)
        
    # Format completions url
    base_url = args.api_url
    if base_url.endswith("/v1") or base_url.endswith("/v1/"):
        api_url = f"{base_url.rstrip('/')}/chat/completions"
    else:
        api_url = f"{base_url.rstrip('/')}/v1/chat/completions"
        
    if not args.api_key:
        print("Error: API Key missing in .env configurations!")
        sys.exit(1)
        
    print(f"Verifying face match using VLM model: {args.model}")
    print(f"Target: {target_path.name} | Reference: {ref_path.name}")
    
    decision = query_vlm_compare(target_path, ref_path, api_url, args.api_key, args.model)
    
    print("\n--- Decision Result ---")
    print(json.dumps(decision, ensure_ascii=False, indent=2))



if __name__ == "__main__":
    main()
