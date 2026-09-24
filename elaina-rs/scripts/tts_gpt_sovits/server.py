"""Run the bundled GPT-SoVITS API with bounded reference-speaker reuse."""
import argparse
import inspect
import json
import os
from pathlib import Path
import runpy
import sys

from runtime import install_speaker_cache
from mode import MODES, status
from cleanup import RequestCleanup


def main():
    parser = argparse.ArgumentParser(description=__doc__, add_help=False)
    parser.add_argument("--engine-root", type=Path, required=True)
    parser.add_argument("--mode", choices=MODES)
    parser.add_argument("--candidate-graph", action="store_true", help="Isolated validation only; bypass local acceptance marker")
    args, upstream_args = parser.parse_known_args()
    root = args.engine_root.resolve(strict=True)
    api = root / "api_v2.py"
    if not api.is_file():
        parser.error(f"GPT-SoVITS API is missing: {api}")
    os.chdir(root)
    sys.path[:0] = [str(root), str(root / "GPT_SoVITS")]
    import sv

    method = getattr(sv.SV, "compute_embedding3", None)
    supported = callable(method) and tuple(inspect.signature(method).parameters) == ("self", "wav")
    if supported:
        class CachedSpeaker(sv.SV):
            def __init__(self, *args, **kwargs):
                super().__init__(*args, **kwargs)
                if hasattr(self, "embedding_model") and hasattr(self, "is_half"):
                    install_speaker_cache(self)
                    print("Elaina GPT-SoVITS: bounded speaker cache enabled", flush=True)
                else:
                    print("Elaina GPT-SoVITS: unsupported speaker interface; original computation", flush=True)

        sv.SV = CachedSpeaker
    else:
        print("Elaina GPT-SoVITS: speaker cache unsupported; original computation", flush=True)

    from GPT_SoVITS.TTS_infer_pack import TTS as pipeline_module
    from graph_decoder import GraphTransformer
    import torch
    import uvicorn

    selected = status(root, args.mode)
    requested = "performance" if args.candidate_graph else selected["requested_mode"]
    health = {"runtime": "gpt-sovits-cuda", "mode": "balanced", "mode_reason": None}
    original_run = pipeline_module.TTS.run

    def run(pipeline, inputs):
        if not hasattr(pipeline, "_elaina_cleanup"):
            pipeline._elaina_cleanup = RequestCleanup(pipeline.empty_cache, torch.cuda.empty_cache)
            pipeline.empty_cache = pipeline._elaina_cleanup
        cleanup = pipeline._elaina_cleanup
        model = pipeline.t2s_model.model
        original = model.t2s_transformer
        state = (id(model), id(pipeline.vits_model), str(pipeline.configs.device), pipeline.configs.is_half,
                 pipeline.configs.t2s_weights_path, pipeline.configs.vits_weights_path)
        if requested == "performance" and getattr(pipeline, "_elaina_graph_model_state", None) != state:
            cleanup.full()
            pipeline._elaina_graph_model_state = state
            if isinstance(original, GraphTransformer):
                original = original.original
                model.t2s_transformer = original
            config = pipeline.configs.update_configs()
            accepted = args.candidate_graph or status(root, requested, config)["effective_mode"] == "performance"
            if accepted and str(pipeline.configs.device).startswith("cuda") and pipeline.configs.is_half:
                try:
                    if not args.candidate_graph:
                        marker = json.loads((root / "gpt-runtime/graph-validated.json").read_text(encoding="utf-8"))
                        if marker.get("gpu") != torch.cuda.get_device_name(pipeline.configs.device):
                            raise ValueError("CUDA device differs from local graph validation")
                    model.t2s_transformer = GraphTransformer(original)
                    health.update(mode="performance", mode_reason=None)
                    print("Elaina GPT-SoVITS: bounded CUDA graph enabled", flush=True)
                except (RuntimeError, ValueError, AttributeError) as error:
                    health.update(mode="balanced", mode_reason=str(error))
            else:
                health.update(mode="balanced", mode_reason="Model/device has no matching CUDA graph validation")
        try:
            def eligible():
                current = model.t2s_transformer
                return (health["mode"] == "performance" and isinstance(current, GraphTransformer)
                        and current.active and not current.failure and not inputs.get("streaming_mode")
                        and not inputs.get("return_fragment") and not pipeline.stop_flag)

            yield from cleanup.wrap(original_run(pipeline, inputs), eligible, pipeline.configs.sampling_rate)
        finally:
            current = getattr(getattr(pipeline.t2s_model, "model", None), "t2s_transformer", None)
            if isinstance(current, GraphTransformer) and current.failure:
                health.update(mode="balanced", mode_reason=current.failure)

    pipeline_module.TTS.run = run
    serve = uvicorn.run

    def serve_with_health(*a, **kwargs):
        app = kwargs["app"]
        if requested == "performance" and selected["effective_mode"] == "performance":
            health.update(mode="performance")
        elif requested == "performance" and not args.candidate_graph:
            health.update(mode_reason=selected["reason"])
        app.get("/health")(lambda: dict(health))
        return serve(*a, **kwargs)

    uvicorn.run = serve_with_health
    sys.argv = [str(api), *upstream_args]
    runpy.run_path(str(api), run_name="__main__")


if __name__ == "__main__":
    main()
