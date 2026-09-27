"""Select balanced or validated performance mode for the next voice-service start."""
import argparse
import json
import os
from pathlib import Path

from runtime import acoustic_graph
from runtime_mode import MODES, performance_record, read_settings, requested_mode, save_mode, select_mode


def mode_status(engine):
    """Report the saved and next-start policy without loading CUDA or a model."""
    saved = requested_mode(engine, read_settings(engine).get("mode", "balanced"))
    requested = requested_mode(engine)
    identity = performance_record(engine).get("validated_model")
    performance, reason = "balanced", "Performance mode has not passed local acceptance"
    if isinstance(identity, str):
        import onnxruntime as ort
        try:
            graph, profile = acoustic_graph(engine, identity)
            performance, reason = select_mode(engine, "performance", identity, profile, graph, ort.__version__)
        except (ValueError, RuntimeError) as error:
            reason = str(error)
    return {"saved_mode": saved, "requested_mode": requested,
            "effective_mode": performance if requested == "performance" else "balanced",
            "performance_available": performance == "performance", "reason": reason,
            "override_mode": os.environ.get("ELAINA_ONNX_MODE")}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=MODES, nargs="?", help="Omit to inspect current settings")
    parser.add_argument("--engine-root", type=Path, required=True)
    parser.add_argument("--json", action="store_true", help="Machine-readable status for application settings")
    args = parser.parse_args()
    if args.mode:
        if args.mode == "performance":
            status = mode_status(args.engine_root)
            if not status["performance_available"]:
                parser.error(status["reason"])
        path = save_mode(args.engine_root, args.mode)
        if not args.json:
            print(f"Saved {args.mode} in {path}. Restart the voice service to apply.")
            print("Command-line --mode and ELAINA_ONNX_MODE override the saved setting.")
    if args.json or not args.mode:
        print(json.dumps(mode_status(args.engine_root)))


if __name__ == "__main__":
    main()
