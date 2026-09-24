"""Measure warm CUDA GPT-SoVITS inference using an isolated engine configuration."""
from __future__ import annotations

import argparse
import gc
import hashlib
import json
import os
from pathlib import Path
import shutil
import sys
import time


TEXTS = {
    "short": "こんにちは。今日はいい天気ですね。",
    "middle": "今日はどこへ行きましょうか。旅の途中で見つけた小さなお店で、少し休んでいきませんか。",
    "long": "朝の光が窓から差し込んで、街はゆっくりと目を覚ましました。私は地図を広げて、今日の旅の予定を考えています。見知らぬ場所を歩くと、いつも新しい発見があるものですね。",
}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--engine-root", type=Path, required=True)
    parser.add_argument("--reference", type=Path, required=True)
    parser.add_argument("--prompt", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--rounds", type=int, default=4)
    parser.add_argument("--threads", type=int)
    parser.add_argument("--seed", type=int, default=1234)
    parser.add_argument("--speed", type=float, default=1.0)
    parser.add_argument("--profile", choices=("baseline", "speaker-cache", "compare", "compiled", "compare-compiled", "graph", "compare-graph", "graph-cleanup", "compare-cleanup", "compare-all"), default="baseline")
    parser.add_argument("--reverse", action="store_true")
    args = parser.parse_args()
    if args.rounds < 2 or (args.threads is not None and args.threads < 1):
        parser.error("Use at least two rounds and a positive thread count")
    root, output = args.engine_root.resolve(), args.output.resolve()
    reference = args.reference.resolve()
    prompt = args.prompt.read_text(encoding="utf-8-sig").strip()
    output.mkdir(parents=True, exist_ok=False)
    config = output / "tts_infer.yaml"
    shutil.copyfile(root / "GPT_SoVITS/configs/tts_infer.yaml", config)
    os.chdir(root)
    sys.path[:0] = [str(root), str(root / "GPT_SoVITS")]
    import numpy as np
    import psutil
    import soundfile as sf
    import torch
    from TTS_infer_pack.TTS import TTS

    if args.threads is not None:
        torch.set_num_threads(args.threads)
    start = time.perf_counter()
    pipeline = TTS(str(config))
    if "cuda" not in str(pipeline.configs.device) or pipeline.sv_model is None:
        parser.error("This probe requires a CUDA v2Pro/v2ProPlus pipeline")
    load_seconds = time.perf_counter() - start
    from mode import identity
    runtime_identity = identity(root)
    baseline_speaker = pipeline.sv_model.compute_embedding3
    if args.profile != "baseline":
        from runtime import install_speaker_cache
        install_speaker_cache(pipeline.sv_model)
    transformer = pipeline.t2s_model.model.t2s_transformer
    baseline_decode = transformer.decode_next_token
    compiled_decode = None
    if "compiled" in args.profile:
        from decoder import compile_decoder
        compiled_decode = compile_decoder(transformer)
    graph_transformer = None
    if "graph" in args.profile or args.profile in ("compare-cleanup", "compare-all"):
        from graph_decoder import GraphTransformer
        graph_transformer = GraphTransformer(transformer)
    stages = {}

    def timed(owner, name, label):
        original = getattr(owner, name)

        def call(*a, **kw):
            torch.cuda.synchronize()
            begin = time.perf_counter()
            result = original(*a, **kw)
            torch.cuda.synchronize()
            stages[label] = stages.get(label, 0.0) + time.perf_counter() - begin
            return result

        setattr(owner, name, call)

    timed(pipeline.sv_model, "compute_embedding3", "speaker")
    cached_speaker_timed = pipeline.sv_model.compute_embedding3
    pipeline.sv_model.compute_embedding3 = baseline_speaker
    timed(pipeline.sv_model, "compute_embedding3", "speaker")
    baseline_speaker_timed = pipeline.sv_model.compute_embedding3
    timed(pipeline.vits_model, "decode", "vits")
    timed(pipeline.t2s_model.model, "infer_panel_naive_batched", "semantic")
    timed(gc, "collect", "gc")
    timed(torch.cuda, "empty_cache", "allocator")
    from cleanup import RequestCleanup
    cleanup = RequestCleanup(pipeline.empty_cache, torch.cuda.empty_cache)
    pipeline.empty_cache = cleanup
    timed(pipeline, "empty_cache", "cleanup")
    process = psutil.Process()
    records = []
    jobs = []
    for round_index in range(args.rounds):
        if args.profile == "compare-cleanup":
            profiles = ["graph", "graph-cleanup"]
        elif args.profile == "compare-all":
            profiles = ["baseline", "graph", "graph-cleanup"]
        elif args.profile.startswith("compare"):
            candidate = args.profile.removeprefix("compare-") if "-" in args.profile else "speaker-cache"
            profiles = ["baseline", candidate]
        else:
            profiles = [args.profile]
        if (round_index % 2 == 1) != args.reverse:
            profiles.reverse()
        for name, text in TEXTS.items():
            jobs.extend((round_index, name, text, profile) for profile in profiles)
    for round_index, name, text, profile in jobs:
        transformer.decode_next_token = compiled_decode if profile == "compiled" else baseline_decode
        pipeline.t2s_model.model.t2s_transformer = graph_transformer if profile.startswith("graph") else transformer
        pipeline.sv_model.compute_embedding3 = (
            baseline_speaker_timed if profile == "baseline" else cached_speaker_timed
        )
        stages.clear()
        torch.cuda.reset_peak_memory_stats()
        begin = time.perf_counter()
        generated = pipeline.run({
            "text": text, "text_lang": "ja", "ref_audio_path": str(reference),
            "prompt_text": prompt, "prompt_lang": "ja", "text_split_method": "cut5",
            "batch_size": 1, "parallel_infer": False, "sample_steps": 32,
            "speed_factor": args.speed, "streaming_mode": False, "seed": args.seed,
        })
        # Keep the candidate's full-collection cadence independent from the
        # comparison profile, which deliberately performs its own full GC.
        saved_cadence = cleanup.pending, cleanup.last_full
        chunks = list(cleanup.wrap(generated, lambda: profile == "graph-cleanup", pipeline.configs.sampling_rate))
        if profile != "graph-cleanup":
            cleanup.pending, cleanup.last_full = saved_cadence
        torch.cuda.synchronize()
        elapsed = time.perf_counter() - begin
        sample_rate = chunks[0][0]
        assert all(sr == sample_rate for sr, _ in chunks)
        pcm = np.concatenate([audio for _, audio in chunks])
        assert sample_rate == pipeline.configs.sampling_rate
        assert pcm.size > 0 and np.isfinite(pcm).all() and np.any(pcm)
        filename = f"{profile}-{name}-{round_index}.wav"
        sf.write(output / filename, pcm, sample_rate, subtype="PCM_16")
        memory = process.memory_info()
        records.append({
            "profile": profile, "text": name, "round": round_index, "seconds": elapsed,
            "stages": dict(stages), "frames": len(pcm), "sample_rate": sample_rate,
            "pcm_sha256": hashlib.sha256(pcm.tobytes()).hexdigest(), "wav": filename,
            "rss_mib": memory.rss / 2**20,
            "private_mib": getattr(memory, "private", memory.vms) / 2**20,
            "cuda_peak_mib": torch.cuda.max_memory_allocated() / 2**20,
            "cuda_reserved_mib": torch.cuda.memory_reserved() / 2**20,
            "cuda_allocated_mib": torch.cuda.memory_allocated() / 2**20,
            "full_collections": cleanup.full_count, "young_collections": cleanup.young_count,
        })
        (output / "results.json").write_text(json.dumps({
            "profile": args.profile, "threads": torch.get_num_threads(),
            "torch": torch.__version__, "load_seconds": load_seconds,
            "identity": runtime_identity, "gpu": torch.cuda.get_device_name(),
            "seed": args.seed, "speed": args.speed,
            "records": records,
        }, ensure_ascii=False, indent=2), encoding="utf-8")
        print("MEASUREMENT", json.dumps(records[-1]), flush=True)


if __name__ == "__main__":
    main()
