from __future__ import annotations

from pathlib import Path

from Loader.bootstrap import build_runtime


def _parse_vision_args(raw: str) -> tuple[str, list[Path]]:
    """Parse /vision command arguments.

    Supports:
      /vision <question>                    - text-only vision query
      /vision <image_path> <question>       - image + question
      /vision <image_path>                  - image with default question
    """
    parts = raw.strip().split(maxsplit=1)
    if not parts:
        return "请描述这张图片的内容。", []

    # Check if first argument is a file path
    first = Path(parts[0])
    if first.exists() and first.suffix.lower() in ('.png', '.jpg', '.jpeg', '.gif', '.webp', '.bmp'):
        images = [first]
        question = parts[1] if len(parts) > 1 else "请描述这张图片的内容。"
        return question, images

    # Text-only
    return raw.strip(), []


def main() -> None:
    runtime = build_runtime()
    print("[Elaina] chat ready. commands: /vision [<image>] <question>, /audio <hint>, /exit")
    while True:
        user_text = input("You> ").strip()
        if not user_text:
            continue
        if user_text == "/exit":
            break
        if user_text.startswith("/vision "):
            question, image_paths = _parse_vision_args(user_text[len("/vision "):])
            result = runtime.chat_with_vision(
                user_text="请结合视觉摘要回答用户意图。",
                vision_request=question,
                image_paths=image_paths,
            )
            if result.vision_summary:
                print(f"[Vision] {result.vision_summary}")
            print(f"Elaina> {result.zh_text}")
            if result.ja_text and result.ja_text != result.zh_text:
                print(f"       (日文: {result.ja_text})")
            continue
        if user_text.startswith("/audio "):
            audio_hint = user_text[len("/audio "):].strip()
            result = runtime.chat_with_audio_hint(audio_hint)
            if result.asr_text:
                print(f"[ASR] {result.asr_text}")
            print(f"Elaina> {result.zh_text}")
            if result.ja_text and result.ja_text != result.zh_text:
                print(f"       (日文: {result.ja_text})")
            continue
        result = runtime.chat_text(user_text)
        reply = result.zh_text
        if not reply.strip():
            print("Elaina> [no text returned]")
            continue
        print(f"Elaina> {reply}")
        if result.ja_text and result.ja_text != result.zh_text:
            print(f"       (日文: {result.ja_text})")


if __name__ == "__main__":
    main()
