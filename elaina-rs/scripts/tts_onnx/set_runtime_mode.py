"""Select balanced or validated performance mode for the next voice-service start."""
import argparse
from pathlib import Path

from runtime import acoustic_graph
from runtime_mode import MODES, performance_record, save_mode, select_mode


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=MODES)
    parser.add_argument("--engine-root", type=Path, required=True)
    args = parser.parse_args()
    if args.mode == "performance":
        import onnxruntime as ort
        identity = performance_record(args.engine_root).get("validated_model")
        if not identity:
            parser.error("Performance mode has not passed local acceptance")
        graph, profile = acoustic_graph(args.engine_root, identity, "auto")
        mode, reason = select_mode(args.engine_root, args.mode, identity, profile, graph, ort.__version__)
        if mode != "performance":
            parser.error(reason)
    path = save_mode(args.engine_root, args.mode)
    print(f"Saved {args.mode} in {path}. Restart the voice service to apply.")
    print("Command-line --mode and ELAINA_ONNX_MODE override the saved setting.")


if __name__ == "__main__":
    main()
