#!/usr/bin/env python
# -*- coding: utf-8 -*-
"""LLM-based Dialogue Context Cleaner.

This script parses the extracted voice segments and their Whisper transcripts
chronologically, builds dialogue windows, and uses an LLM (Ollama or OpenAI-compatible API)
to determine whether each line was spoken by 'Elaina' based on character persona and style.
"""
import os
import sys
import json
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
                        # Strip quotes if present
                        v = v.strip().strip('"').strip("'")
                        os.environ[k.strip()] = v
            break
        curr = curr.parent

# Load environment configuration
load_env_file()


def construct_prompt(context_lines: list[dict], target_idx: int) -> str:
    """Build a roleplay dialogue context prompt for the LLM."""
    target_line = context_lines[target_idx]
    
    # Format the dialogue window
    dialogue_str = ""
    for idx, item in enumerate(context_lines):
        speaker_marker = f"[Line {idx}]"
        if idx == target_idx:
            speaker_marker = f"👉 [Line {idx} (Target)]"
        dialogue_str += f"{speaker_marker}: {item['text']}\n"
        
    prompt = f"""You are an expert script analyzer for the anime "Wandering Witch: The Journey of Elaina" (魔女の旅々).
Your task is to analyze the following dialogue transcript segment and determine if the target line (indicated by 👉) is spoken by the main character, Elaina (イレイナ), or by someone else.

Character Profiles for Context:
1. Elaina (イレイナ) [Standard Translation: 伊蕾娜]:
   - Self-Reference pronoun: Almost always refers to herself using "私" (わたし - Watashi).
   - Highly Flexible Speech Styles:
     a) Public / Formal Speech: Speaks politely and formally (uses desu/masu form: 〜です, 〜ます, 〜ですね, 〜でしょうか) when interacting with strangers, villagers, or customers.
     b) Private / Casual Speech: Speaks informally (using plain verb endings, 〜だ, 〜ね, 〜よ) when talking to close friends/mentors (like Saya or Fran), or when showing annoyance, panic, or raw emotion.
     c) Inner Monologue / Narration: Very frequent voiceover/monologue segments. The tone is calm, highly analytical, literary, often sarcastic, and frequently narcissistic (e.g., complimenting her own beauty and talent: "そう、私です！"). These monologues usually use plain or narrative registers.
   - Core Personality: Calm, intelligent, proud, sharp-tongued, occasionally cynical, but deep down empathetic and curious.
   - Voiced by: Kaede Hondo (本渡楓).
2. Other Characters:
   - Saya (サヤ): Speaks enthusiastically, often using informal, hyperactive, or highly emotional tones. Highly attached to Elaina (often refers to Elaina with high affection).
   - Fran (フラン): Elaina's teacher. Speaks gently, often using relaxed, slightly teasing, maternal or mysterious tones.
   - Amnesia (アムネシア): Speaks formally but has a distinct straightforward style.
   - Various villagers/side characters: Speak informally, coarsely, or in distinct non-polite registers.

--- Dialogue Window ---
{dialogue_str}
----------------------

Analyze the target line: "{target_line['text']}"
Consider the dialogue flow: What was said before, what was said after, and the speech style of the target line.
Does it match Elaina's multi-faceted persona, self-referencing pronoun (私) if present, and her public formal / private casual / narrative speech patterns?

You must output your decision in strict JSON format. Do not write any markdown codeblock or extra text.
Format:
{{
  "is_elaina": true or false,
  "reason": "A brief explanation of why this line matches or does not match Elaina's diverse speech patterns."
}}
"""
    return prompt


def query_llm(prompt: str, api_url: str, api_key: str, model: str, verify_tls: bool = True, fail_open: bool = False) -> dict:
    """Query the LLM via OpenAI-compatible API."""
    headers = {
        "Content-Type": "application/json",
        "Authorization": f"Bearer {api_key}"
    }
    data = {
        "model": model,
        "messages": [
            {"role": "system", "content": "You are a precise script analysis assistant. You output strict JSON only."},
            {"role": "user", "content": prompt}
        ],
        "temperature": 0.1,
        "response_format": {"type": "json_object"}
    }
    
    try:
        response = requests.post(api_url, headers=headers, json=data, timeout=30, verify=verify_tls)
        response.raise_for_status()
        result = response.json()
        content = result["choices"][0]["message"]["content"].strip()
        # Clean any markdown code blocks that some models output despite system prompts
        if content.startswith("```json"):
            content = content.split("```json")[1].split("```")[0].strip()
        elif content.startswith("```"):
            content = content.split("```")[1].split("```")[0].strip()
        return json.loads(content)
    except Exception as e:
        return {
            "is_elaina": bool(fail_open),
            "error": str(e),
            "reason": f"Failed to query LLM; fallback is {'KEEP' if fail_open else 'DROP'}.",
        }


def query_dialogue_context_batch(
    metadata: list[dict],
    api_url: str,
    api_key: str,
    model: str,
    verify_tls: bool = True,
    fail_open: bool = False,
    batch_size: int = 100
) -> list[dict]:
    """
    Process the entire dialogue chronologically, sending large contiguous segments 
    (complete context batches of batch_size) to the LLM at once instead of line-by-line sliding windows.
    """
    results = [None] * len(metadata)
    
    # Prepare batches
    batches = []
    for start_idx in range(0, len(metadata), batch_size):
        end_idx = min(len(metadata), start_idx + batch_size)
        batches.append((start_idx, end_idx))
        
    for start_idx, end_idx in batches:
        print(f"Sending batch {start_idx} to {end_idx - 1} ({end_idx - start_idx} lines) to LLM...")
        batch_items = metadata[start_idx:end_idx]
        
        # Build dialogue string with line IDs, precise timestamps, and voice similarity metrics
        dialogue_lines = []
        for local_idx, item in enumerate(batch_items):
            global_idx = start_idx + local_idx
            
            # Format timestamps to MM:SS.hh
            def fmt_time(sec):
                m = int(sec // 60)
                s = sec % 60
                return f"{m:02d}:{s:05.2f}"
                
            start_str = fmt_time(item.get("start", 0.0))
            end_str = fmt_time(item.get("end", 0.0))
            sim = item.get("similarity", 0.0)
            ref_match = item.get("ref_match", "unknown")
            
            line_prefix = f"[Line ID {global_idx}] [Time: {start_str} - {end_str}] [Voice similarity: {sim:.3f} (Ref: {ref_match})]"
            dialogue_lines.append(f"{line_prefix}: {item['text']}")
        dialogue_str = "\n".join(dialogue_lines)
        prompt = f"""You are an expert script analyzer for the anime "Wandering Witch: The Journey of Elaina" (魔女の旅々).
Your task is to analyze the following chronological dialogue transcript of a scene/episode and identify which lines are spoken by the main character, Elaina (イレイナ).

Character Profiles for Context:
1. Elaina (イレイナ) [Standard Translation: 伊蕾娜]:
   - Self-Reference pronoun: Almost always refers to herself using "私" (わたし - Watashi).
   - Highly Flexible Speech Styles:
     a) Public / Formal Speech: Speaks politely and formally (uses desu/masu form: 〜です, 〜ます, 〜ですね, 〜でしょうか) when interacting with strangers, villagers, or customers.
     b) Private / Casual Speech: Speaks informally (using plain verb endings, 〜だ, 〜ね, 〜よ) when talking to close friends/mentors (like Saya or Fran), or when showing annoyance, panic, or raw emotion.
     c) Inner Monologue / Narration: Very frequent voiceover/monologue segments. The tone is calm, highly analytical, literary, often sarcastic, and frequently narcissistic (e.g., complimenting her own beauty and talent: "そう、私です！"). These monologues usually use plain or narrative registers.
   - Core Personality: Calm, intelligent, proud, sharp-tongued, occasionally cynical, but deep down empathetic and curious.
   - Voiced by: Kaede Hondo (本渡楓).
2. Other Characters:
   - Saya (サヤ): Speaks enthusiastically, often using informal, hyperactive, or highly emotional tones. Highly attached to Elaina.
   - Fran (フラン): Elaina's teacher. Speaks gently, often using relaxed, teasing, maternal or mysterious tones.
   - Amnesia (アムネシア): Speaks formally but has a distinct straightforward style.
   - Various villagers/side characters: Speak informally, coarsely, or in distinct non-polite registers.

--- CHRONOLOGICAL DIALOGUE TRANSCRIPT ---
{dialogue_str}
----------------------------------------

For each Line ID from {start_idx} to {end_idx - 1}, determine if the speaker is Elaina (イレイナ) or not.
Analyze the dialogue flow: consider who spoke before/after, character personalities, self-reference pronouns (like '私'), and speech patterns.

You must output your decisions in strict JSON format. Do not write any markdown codeblock, explanation, or extra text outside the JSON.
Response Format:
{{
  "results": [
    {{
      "line_id": {start_idx},
      "is_elaina": true,
      "reason": "Explain why this matches Elaina's tone or style."
    }},
    ...
  ]
}}
"""
        headers = {
            "Content-Type": "application/json",
            "Authorization": f"Bearer {api_key}"
        }
        data = {
            "model": model,
            "messages": [
                {"role": "system", "content": "You are a precise script analysis assistant. You output strict JSON only matching the requested schema."},
                {"role": "user", "content": prompt}
            ],
            "temperature": 0.1,
            "response_format": {"type": "json_object"}
        }
        
        try:
            response = requests.post(api_url, headers=headers, json=data, timeout=60, verify=verify_tls)
            response.raise_for_status()
            content = response.json()["choices"][0]["message"]["content"].strip()
            # Clean markdown if present
            if content.startswith("```json"):
                content = content.split("```json")[1].split("```")[0].strip()
            elif content.startswith("```"):
                content = content.split("```")[1].split("```")[0].strip()
                
            parsed = json.loads(content)
            batch_results = parsed.get("results", [])
            
            # Map results by line_id
            results_map = {int(item["line_id"]): item for item in batch_results if "line_id" in item}
            
            for global_idx in range(start_idx, end_idx):
                if global_idx in results_map:
                    results[global_idx] = {
                        "is_elaina": bool(results_map[global_idx].get("is_elaina", False)),
                        "reason": str(results_map[global_idx].get("reason", "Parsed from batch."))
                    }
                else:
                    # Fallback if missing from LLM response
                    results[global_idx] = {
                        "is_elaina": bool(fail_open),
                        "reason": f"Line {global_idx} was missing in batch response."
                    }
        except Exception as e:
            print(f"Error processing batch {start_idx}-{end_idx}: {e}")
            for global_idx in range(start_idx, end_idx):
                results[global_idx] = {
                    "is_elaina": bool(fail_open),
                    "reason": f"Batch request failed: {e}"
                }
                
    return results


def filter_metadata(
    metadata_path: Path,
    output_path: Path,
    api_url: str,
    api_key: str,
    model: str,
    window_size: int = 3,
    max_segments: int | None = None,
    workers: int = 4,
    verify_tls: bool = True,
    fail_open: bool = False,
):
    """Scan metadata, construct dialogue windows, and query LLM in chronological batches for verification."""
    print(f"Reading metadata from: {metadata_path}")
    with open(metadata_path, 'r', encoding='utf-8') as f:
        data = json.load(f)
        
    # Sort chronologically by start timestamp
    data.sort(key=lambda x: x['start'])
    if max_segments is not None:
        data = data[:max_segments]
        print(f"Limiting execution to first {len(data)} segments.")
    print(f"Total segments to analyze: {len(data)}")
    
    # Query complete context in batches rather than line-by-line sliding windows
    results = query_dialogue_context_batch(
        data,
        api_url,
        api_key,
        model,
        verify_tls=verify_tls,
        fail_open=fail_open,
        batch_size=100
    )
    
    # Reassemble filtered results based on verdicts
    filtered_data = []
    for i, item in enumerate(data):
        decision = results[i]
        is_elaina = decision.get("is_elaina", True)
        reason = decision.get("reason", "N/A")
        
        enriched_item = item.copy()
        enriched_item["llm_verdict"] = is_elaina
        enriched_item["llm_reason"] = reason
        
        print(f"Segment {i+1}/{len(data)}: \"{data[i]['text']}\" -> {'[KEEP]' if is_elaina else '[DROP]'} ({reason[:80]}...)")
        if is_elaina:
            filtered_data.append(enriched_item)
            
    print(f"\nCompleted! Kept {len(filtered_data)}/{len(data)} segments.")
    print(f"Writing verified metadata to: {output_path}")
    with open(output_path, 'w', encoding='utf-8') as f:
        json.dump(filtered_data, f, ensure_ascii=False, indent=2)


def main():
    parser = argparse.ArgumentParser(description="Clean dataset using DeepSeek or Aliyun Qwen context evaluation.")
    parser.add_argument("metadata", type=str, help="Path to input metadata.json")
    parser.add_argument("--output", type=str, default=None, help="Path to output json file")
    parser.add_argument("--provider", type=str, choices=["deepseek", "aliyun"], default="deepseek", help="API Provider (deepseek or aliyun)")
    parser.add_argument("--model", type=str, default=None, help="LLM model identifier override")
    parser.add_argument("--max-segments", type=int, default=None, help="Process only the first N segments for smoke tests")
    parser.add_argument("--workers", type=int, default=4, help="Concurrent LLM requests")
    parser.add_argument("--fail-open", action="store_true", help="Keep a segment when LLM request fails; default is strict DROP on failure")
    parser.add_argument("--insecure-skip-tls-verify", action="store_true", help="Disable HTTPS certificate verification for debugging only")
    args = parser.parse_args()
    
    meta_path = Path(args.metadata)
    if not meta_path.exists():
        print(f"Error: {meta_path} does not exist!")
        sys.exit(1)
        
    # Provider-specific configuration resolution
    if args.provider == "deepseek":
        base_url = os.environ.get("MAINMODELAPI_BASE_URL", "https://api.deepseek.com")
        api_key = os.environ.get("MAINMODELAPI_API_KEY", "")
        
        # Enforce models for DeepSeek
        valid_models = ["deepseek-v4-flash", "deepseek-v4-pro"]
        model = args.model if args.model else "deepseek-v4-flash"
        if model not in valid_models:
            print(f"Error: DeepSeek model must be one of {valid_models}")
            sys.exit(1)
            
    elif args.provider == "aliyun":
        # Check both MULTIMODELAPI and SPEECHAPI
        base_url = os.environ.get("MULTIMODELAPI_BASE_URL", os.environ.get("SPEECHAPI_BASE_URL", "https://dashscope.aliyuncs.com/compatible-mode/v1"))
        api_key = os.environ.get("MULTIMODELAPI_API_KEY", os.environ.get("SPEECHAPI_API_KEY", ""))
        
        # Enforce models for Aliyun (Qwen)
        valid_models = [
            "qwen3.7-max",
            "qwen3.7-max-2026-05-20",
            "qwen3.6-plus",
            "qwen3.6-max-preview",
            "qwen3.6-plus-2026-04-02",
            "qwen3.5-omni-plus-2026-03-15",
            "qwen3.5-omni-plus-realtime",
            "qwen3.5-omni-flash-realtime-2026-03-15"
        ]
        model = args.model if args.model else "qwen3.6-plus"
        if model not in valid_models:
            print(f"Error: Aliyun model must be one of {valid_models}")
            sys.exit(1)

    # Format the endpoint to OpenAI chat completions path
    if base_url.endswith("/v1") or base_url.endswith("/v1/"):
        api_url = f"{base_url.rstrip('/')}/chat/completions"
    else:
        api_url = f"{base_url.rstrip('/')}/v1/chat/completions"
        
    if not api_key:
        print(f"Error: API Key for provider '{args.provider}' is missing in .env!")
        sys.exit(1)
    verify_tls = not args.insecure_skip_tls_verify
    if not verify_tls:
        requests.packages.urllib3.disable_warnings()  # type: ignore[attr-defined]
        
    print(f"Executing LLM check via provider: {args.provider.upper()}")
    print(f"Endpoint: {api_url}")
    print(f"Model: {model}")
    print(f"TLS Verify: {verify_tls}")
    print(f"Failure Policy: {'KEEP' if args.fail_open else 'DROP'}")
    
    out_path = Path(args.output) if args.output else meta_path.parent / "metadata_llm_filtered.json"
    filter_metadata(
        meta_path,
        out_path,
        api_url,
        api_key,
        model,
        max_segments=args.max_segments,
        workers=args.workers,
        verify_tls=verify_tls,
        fail_open=args.fail_open,
    )


if __name__ == "__main__":
    main()
