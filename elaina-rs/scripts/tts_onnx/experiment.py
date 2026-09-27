"""Isolated CUDA tuning experiment; never changes the selected runtime or assets."""
import argparse
import json
import os
import sys
import time
from pathlib import Path

import numpy as np
import psutil
from scipy.io import wavfile

from runtime import LATENCY_PROFILES, OnnxVoice, configure
from runtime_mode import MODES

TEXTS = [
    "こんにちは。今日はいい天気ですね。",
    "私は旅を続けながら、いろいろな町を訪れています。新しい景色を見るたびに、次の出会いが楽しみになります。",
    "おはようございます。温かいお茶を飲みながら、今日の予定をゆっくり考えましょう。午後には図書館へ行って、気になっていた本を探すつもりです。帰り道に小さなパン屋さんにも寄ってみたいですね。",
]


def usage():
    memory = psutil.Process().memory_info()
    return {name + "_mib": round(getattr(memory, name) / 2**20, 2)
            for name in ("rss", "peak_wset", "private", "peak_pagefile")
            if hasattr(memory, name)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--engine-root", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--model", default="Elaina/Elaina_e100_s41000")
    parser.add_argument("--threads", type=int, default=0)
    parser.add_argument("--no-spinning", action="store_true",
                        help="Let idle ORT workers sleep instead of competing with CUDA dispatch")
    parser.add_argument("--optimization", choices=("disable", "basic", "extended", "all"), default="disable")
    parser.add_argument("--bert", type=Path)
    parser.add_argument("--acoustic", type=Path)
    parser.add_argument("--rounds", type=int, default=3)
    parser.add_argument("--mode", choices=MODES, default="balanced")
    parser.add_argument("--candidate-mode", action="store_true")
    parser.add_argument("--profile", action="store_true")
    parser.add_argument("--stochastic", action="store_true")
    parser.add_argument("--no-acoustic-arena", action="store_true",
                        help="Disable CPU arena and upstream per-call GPU arena shrinkage")
    parser.add_argument("--retain-arena", action="store_true",
                        help="Keep acoustic CPU/GPU arenas between calls in this experiment")
    parser.add_argument("--conv-algorithm", choices=("DEFAULT", "HEURISTIC", "EXHAUSTIVE"), default="DEFAULT")
    parser.add_argument("--workspace", choices=("0", "1"), default="0")
    parser.add_argument("--pad-nc1d", action="store_true")
    parser.add_argument("--tf32", action="store_true")
    parser.add_argument("--acoustic-only-tuning", action="store_true")
    parser.add_argument("--production-profile", choices=("baseline", *LATENCY_PROFILES),
                        help="Use the actual service configuration without session interception")
    args = parser.parse_args()
    if args.candidate_mode and (args.mode != "performance" or not args.production_profile):
        parser.error("--candidate-mode requires --mode performance and --production-profile")
    args.output.mkdir(parents=True, exist_ok=True)
    # The experiment's explicit overrides must remain independent of production selection.
    os.environ["ELAINA_ONNX_PROFILE"] = args.production_profile or "baseline"
    if args.production_profile and (args.bert or args.acoustic or args.profile or args.no_spinning or args.retain_arena):
        parser.error("Production mode cannot override graphs or enable experiment profiling")
    configure(args.engine_root)
    import onnxruntime as ort
    levels = {"disable": ort.GraphOptimizationLevel.ORT_DISABLE_ALL,
              "basic": ort.GraphOptimizationLevel.ORT_ENABLE_BASIC,
              "extended": ort.GraphOptimizationLevel.ORT_ENABLE_EXTENDED,
              "all": ort.GraphOptimizationLevel.ORT_ENABLE_ALL}
    original_session = ort.InferenceSession
    sessions, timings = [], {}

    # This interception is restricted to the disposable experiment process.
    # Production never imports this module or changes the ORT session class.
    class CandidateSession(original_session):
        def __init__(self, path_or_bytes, sess_options=None, providers=None, **kwargs):
            # pyopenjtalk-plus also uses ORT for small CPU reading models.
            # Tuning the voice graph must not alter those independent sessions.
            if "onnx-runtime" not in Path(path_or_bytes).parts:
                self.component = None
                super().__init__(path_or_bytes, sess_options=sess_options, providers=providers, **kwargs)
                return
            self.component = "bert" if Path(path_or_bytes).name == "model_fp16.onnx" else "acoustic"
            path_or_bytes = getattr(args, self.component) or path_or_bytes
            options = sess_options or ort.SessionOptions()
            if self.component == "acoustic" or not args.acoustic_only_tuning:
                options.intra_op_num_threads = args.threads
                options.graph_optimization_level = levels[args.optimization]
                if args.no_spinning:
                    options.add_session_config_entry("session.intra_op.allow_spinning", "0")
            if self.component == "acoustic" and args.no_acoustic_arena:
                options.enable_cpu_mem_arena = False
            providers = [(name, dict(settings,
                          cudnn_conv_algo_search=args.conv_algorithm,
                          cudnn_conv_use_max_workspace=args.workspace,
                          cudnn_conv1d_pad_to_nc1d="1" if args.pad_nc1d else "0",
                          use_tf32="1" if args.tf32 else "0")) for name, settings in providers]
            if args.profile:
                options.enable_profiling = True
                options.profile_file_prefix = str(args.output / self.component)
            started = time.perf_counter()
            super().__init__(str(path_or_bytes), sess_options=options, providers=providers, **kwargs)
            print(json.dumps({"component": self.component, "load_seconds": time.perf_counter() - started,
                              "providers": self.get_providers(), **usage()}), flush=True)
            sessions.append(self)

        def run_with_iobinding(self, *call_args, **call_kwargs):
            if self.component is None:
                return super().run_with_iobinding(*call_args, **call_kwargs)
            started = time.perf_counter()
            if self.component == "acoustic" and args.retain_arena:
                call_kwargs["run_options"] = ort.RunOptions()
            result = super().run_with_iobinding(*call_args, **call_kwargs)
            timings[self.component] = timings.get(self.component, 0) + time.perf_counter() - started
            return result

    if not args.production_profile:
        ort.InferenceSession = CandidateSession
    started = time.perf_counter()
    voice = OnnxVoice(args.engine_root, args.mode, candidate_mode=args.candidate_mode)
    model = voice.load(args.model)
    load_seconds = time.perf_counter() - started
    records = []
    for repeat in range(args.rounds):
        for index, text in enumerate(TEXTS):
            timings.clear()
            started = time.perf_counter()
            sr, audio = model.infer(text=text, language="JP", line_split=False,
                                    style="Neutral", style_weight=1.2,
                                    sdp_ratio=0.2 if args.stochastic else 0,
                                    noise=0.6 if args.stochastic else 0,
                                    noise_w=0.8 if args.stochastic else 0)
            elapsed = time.perf_counter() - started
            assert audio.size and np.isfinite(audio).all() and sr == 44100
            wavfile.write(args.output / f"{repeat}-{index}.wav", sr, audio)
            record = {"round": repeat, "text_index": index, "chars": len(text),
                      "seconds": elapsed, "stages": dict(timings), "frames": len(audio),
                      "audio_seconds": len(audio) / sr, **usage()}
            records.append(record)
            print(json.dumps(record), flush=True)
    profiles = [session.end_profiling() for session in sessions] if args.profile else []
    report = {"options": {key: str(value) if isinstance(value, Path) else value
                           for key, value in vars(args).items()},
              "load_seconds": load_seconds, "runs": records, "profiles": profiles,
              "active_profile": voice.active_profile, "session_profile": voice.session_profile,
              "mode": voice.active_mode, "mode_reason": voice.mode_reason,
              "acoustic_provider_options": model.onnx_session.get_provider_options(),
              "bert_threads": voice.bert.get_session_options().intra_op_num_threads,
              "acoustic_threads": model.onnx_session.get_session_options().intra_op_num_threads,
              "acoustic_spinning": model.onnx_session.get_session_options().get_session_config_entry(
                  "session.intra_op.allow_spinning") if voice.active_profile == "spatial-fp32" else None,
              "torch_imported": "torch" in sys.modules, **usage()}
    (args.output / "result.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
    assert not report["torch_imported"]


if __name__ == "__main__":
    main()
