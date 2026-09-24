"""Line-delimited JSON embedding worker for the local multilingual E5 route.

The model is provisioned separately under Data/Models; Talk never downloads it.
Only protocol JSON is written to stdout.
"""

import json
import sys


def reply(payload):
    sys.stdout.write(json.dumps(payload, ensure_ascii=False, separators=(",", ":")) + "\n")
    sys.stdout.flush()


def main():
    if len(sys.argv) != 2:
        reply({"status": "error", "error": "expected local model directory"})
        return 2

    try:
        import torch
        import torch.nn.functional as functional
        from transformers import AutoModel, AutoTokenizer

        torch.set_num_threads(2)
        tokenizer = AutoTokenizer.from_pretrained(sys.argv[1], local_files_only=True)
        model = AutoModel.from_pretrained(sys.argv[1], local_files_only=True)
        model.eval()
        reply({"status": "ready", "dimension": int(model.config.hidden_size)})
    except Exception as exc:
        reply({"status": "error", "error": str(exc)[:300]})
        return 1

    for line in sys.stdin:
        request = None
        try:
            request = json.loads(line)
            texts = request["texts"]
            if not isinstance(texts, list) or not 1 <= len(texts) <= 64:
                raise ValueError("texts must contain 1-64 entries")
            if any(not isinstance(value, str) or len(value) > 16000 for value in texts):
                raise ValueError("invalid text entry")
            tokens = tokenizer(texts, padding=True, truncation=True, max_length=512, return_tensors="pt")
            with torch.inference_mode():
                hidden = model(**tokens).last_hidden_state
                mask = tokens["attention_mask"].unsqueeze(-1)
                pooled = (hidden * mask).sum(dim=1) / mask.sum(dim=1).clamp(min=1)
                vectors = functional.normalize(pooled, p=2, dim=1).tolist()
            reply({"id": request.get("id"), "embeddings": vectors})
        except Exception as exc:
            reply({"id": request.get("id") if isinstance(request, dict) else None, "error": str(exc)[:300]})
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
