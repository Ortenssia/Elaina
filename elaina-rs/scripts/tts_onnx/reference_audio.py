"""Offline WeSpeaker reference conditioning without importing Torch."""
from collections import OrderedDict
import hashlib
import io
import json
import math
from pathlib import Path

import numpy as np


def resample(waveform, source_rate, target_rate=16000):
    """Hann-windowed sinc interpolation matching torchaudio's default filter."""
    if source_rate == target_rate:
        return waveform
    common = math.gcd(source_rate, target_rate)
    source, target = source_rate // common, target_rate // common
    base = min(source, target) * 0.99
    width = math.ceil(6 * source / base)
    positions = np.arange(-width, width + source, dtype=np.float32) / source
    phase = np.arange(0, -target, -1, dtype=np.float32)[:, None] / target
    time = np.clip((phase + positions) * base, -6, 6)
    kernel = (np.sinc(time) * np.cos(time * np.pi / 12) ** 2 * (base / source)).astype(np.float32)
    padded = np.pad(waveform, (width, width + source))
    windows = np.lib.stride_tricks.sliding_window_view(padded, kernel.shape[1])[::source]
    # Bound temporary memory for long/high-rate recordings.
    output = np.concatenate([(windows[i:i + 256] @ kernel.T).reshape(-1)
                             for i in range(0, len(windows), 256)])
    return output[:math.ceil(len(waveform) * target / source)]


def features(waveform):
    import kaldi_native_fbank as knf

    options = knf.FbankOptions()
    options.frame_opts.samp_freq = 16000
    options.frame_opts.dither = 0.0
    options.frame_opts.frame_length_ms = 25.0
    options.frame_opts.frame_shift_ms = 10.0
    options.frame_opts.window_type = "hamming"
    options.frame_opts.snip_edges = True
    options.mel_opts.num_bins = 80
    options.mel_opts.low_freq = 20
    options.mel_opts.high_freq = 0
    options.use_energy = False
    extractor = knf.OnlineFbank(options)
    extractor.accept_waveform(16000, (waveform * 32768).tolist())
    extractor.input_finished()
    bank = np.stack([extractor.get_frame(i) for i in range(extractor.num_frames_ready)])
    return (bank - bank.mean(axis=0, keepdims=True))[None].astype(np.float32)


def decode(payload):
    import soundfile as sf

    try:
        with sf.SoundFile(io.BytesIO(payload)) as audio:
            if not 0.1 <= len(audio) / audio.samplerate <= 30:
                raise ValueError("Reference audio must contain 0.1 to 30 seconds of speech")
            if audio.samplerate not in (8000, 11025, 12000, 16000, 22050, 24000,
                                       32000, 44100, 48000, 88200, 96000) or audio.channels > 8:
                raise ValueError("Unsupported reference sample rate or channel count")
            samples = audio.read(dtype="float32", always_2d=True).mean(axis=1)
            rate = audio.samplerate
    except (RuntimeError, OSError) as error:
        raise ValueError("Reference audio cannot be decoded") from error
    if not np.isfinite(samples).all() or np.max(np.abs(samples)) < 1e-7:
        raise ValueError("Reference audio is silent or contains invalid samples")
    return resample(samples, rate)


class ReferenceEncoder:
    def __init__(self, engine):
        self.root = Path(engine) / "onnx-runtime/reference"
        self.session = None
        self.cache = OrderedDict()
        self.extractions = 0
        self.cache_hits = 0

    def load(self):
        if self.session is not None:
            return
        import onnxruntime as ort
        try:
            record = json.loads((self.root / "manifest.json").read_text(encoding="utf-8"))
            graph = self.root / "wespeaker.onnx"
            valid = (record.get("schema") == 1 and record.get("validated") is True
                     and record.get("sample_rate") == 16000 and record.get("dimension") == 256
                     and hashlib.sha256(graph.read_bytes()).hexdigest() == record.get("graph_sha256"))
        except (OSError, ValueError):
            valid = False
        if not valid:
            raise RuntimeError("Reference encoder is missing or unvalidated; install the accepted WeSpeaker export")
        options = ort.SessionOptions()
        options.intra_op_num_threads = 2
        options.add_session_config_entry("session.intra_op.allow_spinning", "0")
        self.session = ort.InferenceSession(str(graph), sess_options=options,
                                           providers=["CPUExecutionProvider"])

    def extract(self, path):
        source = Path(path)
        try:
            if not source.is_file() or source.stat().st_size > 32 * 1024 * 1024:
                raise ValueError("Reference audio must be an existing local file smaller than 32 MiB")
            payload = source.read_bytes()
        except OSError as error:
            raise ValueError("Reference audio is not readable") from error
        key = hashlib.sha256(payload).hexdigest()
        if key in self.cache:
            self.cache_hits += 1
            self.cache.move_to_end(key)
            return self.cache[key].copy()
        waveform = decode(payload)
        self.load()
        embedding = self.session.run(None, {"features": features(waveform)})[0].reshape(-1)
        if embedding.shape != (256,) or not np.isfinite(embedding).all():
            raise ValueError("Reference encoder produced an invalid style vector")
        self.extractions += 1
        self.cache[key] = embedding.copy()
        while len(self.cache) > 16:
            self.cache.popitem(last=False)
        return embedding

    def status(self):
        return {"loaded": self.session is not None, "cached": len(self.cache),
                "extractions": self.extractions, "cache_hits": self.cache_hits}
