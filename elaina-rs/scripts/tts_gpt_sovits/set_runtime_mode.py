"""Read or save a validated GPT-SoVITS runtime mode without loading models."""
import argparse
import json
from pathlib import Path

from mode import MODES, save, status


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=MODES, nargs="?")
    parser.add_argument("--engine-root", type=Path, required=True)
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args()
    root = args.engine_root.resolve(strict=True)
    try:
        value = save(root, args.mode) if args.mode else status(root)
    except (ValueError, OSError, KeyError) as error:
        parser.error(str(error))
    print(json.dumps(value, ensure_ascii=False))


if __name__ == "__main__":
    main()
