"""BS-RoFormer vocal separation, optional de-reverb, and fixed-window acceptance."""

from __future__ import annotations

import hashlib
import json
import shutil
import subprocess
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Any

import numpy as np
import soundfile as sf

from .config import Phase1Config


@dataclass(frozen=True)
class AudioQualityMetrics:
    """Acoustic telemetry for a single WAV file or utterance."""

    duration_sec: float
    sample_rate: int
    channels: int
    rms_dbfs: float
    peak_dbfs: float
    clipping_ratio: float
    snr_proxy_db: float
    high_band_ratio: float

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


@dataclass(frozen=True)
class SeparationWindowReport:
    """Paired source/vocals/residual evaluation for fixed acceptance or Drama CD probe."""

    window_id: str
    source_kind: str
    source_wav: str
    vocals_wav: str
    residual_wav: str
    dereverb_wav: str | None
    source_rms_dbfs: float
    vocals_rms_dbfs: float
    residual_rms_dbfs: float
    residual_energy_ratio: float
    vocals_clipping_ratio: float
    high_band_retention: float
    dereverb_high_band_retention: float | None
    recommendation: str

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def decode_to_wav44k_float(
    source_path: Path,
    output_wav: Path,
    *,
    sample_rate: int = 44100,
    mono: bool = False,
    start_seconds: float | None = None,
    duration_seconds: float | None = None,
) -> Path:
    """Decode any audio/video file to 44.1 kHz float32 WAV using ffmpeg."""
    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        raise RuntimeError("ffmpeg binary is required on PATH to decode source media.")

    output_wav.parent.mkdir(parents=True, exist_ok=True)
    cmd = [ffmpeg, "-y", "-hide_banner", "-loglevel", "error"]
    if start_seconds is not None:
        cmd.extend(["-ss", f"{start_seconds:.3f}"])
    cmd.extend(["-i", str(source_path)])
    if duration_seconds is not None:
        cmd.extend(["-t", f"{duration_seconds:.3f}"])
    cmd.extend(
        [
            "-vn",
            "-ac",
            "1" if mono else "2",
            "-ar",
            str(sample_rate),
            "-c:a",
            "pcm_f32le",
            str(output_wav),
        ]
    )
    subprocess.run(cmd, check=True)
    if not output_wav.is_file() or output_wav.stat().st_size == 0:
        raise RuntimeError(f"ffmpeg produced an empty WAV for {source_path}")
    return output_wav


def load_mono_float(wav_path: Path) -> tuple[np.ndarray, int]:
    """Read audio as 1-D float32 numpy array."""
    audio, sr = sf.read(str(wav_path), dtype="float32", always_2d=True)
    mono = audio.mean(axis=1).astype(np.float32)
    return mono, int(sr)


def compute_audio_metrics(samples: np.ndarray, sample_rate: int, channels: int = 1) -> AudioQualityMetrics:
    """Compute RMS, peak, clipping ratio, noise-floor SNR proxy, and >6 kHz band ratio."""
    mono = np.asarray(samples, dtype=np.float32).reshape(-1)
    if mono.size == 0:
        return AudioQualityMetrics(
            duration_sec=0.0,
            sample_rate=sample_rate,
            channels=channels,
            rms_dbfs=-120.0,
            peak_dbfs=-120.0,
            clipping_ratio=0.0,
            snr_proxy_db=0.0,
            high_band_ratio=0.0,
        )

    duration_sec = float(mono.size) / float(sample_rate)
    rms = float(np.sqrt(np.mean(mono * mono)))
    peak = float(np.max(np.abs(mono)))
    rms_dbfs = float(20.0 * np.log10(max(rms, 1e-9)))
    peak_dbfs = float(20.0 * np.log10(max(peak, 1e-9)))
    clipping_ratio = float(np.mean(np.abs(mono) >= 0.995))

    # Frame-level RMS distribution for lightweight noise-floor SNR proxy
    frame_len = max(1, int(sample_rate * 0.025))
    hop_len = max(1, int(sample_rate * 0.010))
    if mono.size >= frame_len:
        num_frames = 1 + (mono.size - frame_len) // hop_len
        starts = np.arange(num_frames) * hop_len
        indices = starts[:, None] + np.arange(frame_len)[None, :]
        frames = mono[indices]
        frame_rms = np.sqrt(np.mean(frames * frames, axis=1) + 1e-12)
        noise_floor = float(np.percentile(frame_rms, 10))
        speech_level = float(np.percentile(frame_rms, 90))
        snr_proxy_db = float(20.0 * np.log10(max(speech_level, 1e-9) / max(noise_floor, 1e-9)))
    else:
        snr_proxy_db = 0.0

    # High-frequency energy ratio (>6 kHz) across active speech frames to avoid silence bias
    fft_size = 4096
    hop_fft = 2048
    if mono.size >= fft_size:
        win = np.hanning(fft_size).astype(np.float32)
        freqs = np.fft.rfftfreq(fft_size, d=1.0 / float(sample_rate))
        hf_mask = freqs >= 6000.0
        total_energy = 0.0
        high_energy = 0.0
        max_frames = 200
        step = max(hop_fft, (mono.size - fft_size) // max(max_frames, 1))
        for pos in range(0, mono.size - fft_size + 1, step):
            frame = mono[pos : pos + fft_size]
            if float(np.sqrt(np.mean(frame * frame))) < 0.005:
                continue
            spec = np.abs(np.fft.rfft(frame * win)) ** 2
            total_energy += float(np.sum(spec))
            high_energy += float(np.sum(spec[hf_mask]))
        high_band_ratio = high_energy / (total_energy + 1e-12) if total_energy > 0 else 0.0
    else:
        fft_small = max(256, 1 << int(np.ceil(np.log2(max(mono.size, 256)))))
        windowed = mono * np.hanning(mono.size)
        spectrum = np.abs(np.fft.rfft(windowed, n=fft_small)) ** 2
        freqs = np.fft.rfftfreq(fft_small, d=1.0 / float(sample_rate))
        high_band_ratio = float(np.sum(spectrum[freqs >= 6000.0]) / (np.sum(spectrum) + 1e-12))

    return AudioQualityMetrics(
        duration_sec=round(duration_sec, 4),
        sample_rate=sample_rate,
        channels=channels,
        rms_dbfs=round(rms_dbfs, 2),
        peak_dbfs=round(peak_dbfs, 2),
        clipping_ratio=round(clipping_ratio, 6),
        snr_proxy_db=round(snr_proxy_db, 2),
        high_band_ratio=round(high_band_ratio, 6),
    )


def probe_audio_metrics(wav_path: Path) -> AudioQualityMetrics:
    info = sf.info(str(wav_path))
    mono, sr = load_mono_float(wav_path)
    return compute_audio_metrics(mono, sr, channels=info.channels)


def evaluate_separation_pair(
    *,
    window_id: str,
    source_kind: str,
    source_wav: Path,
    vocals_wav: Path,
    residual_wav: Path,
    dereverb_wav: Path | None = None,
    dramacd_dry_residual_ratio: float = 0.08,
) -> SeparationWindowReport:
    """Compare source, vocals, residual, and optional de-reverb stems."""
    src_m = probe_audio_metrics(source_wav)
    voc_m = probe_audio_metrics(vocals_wav)
    res_m = probe_audio_metrics(residual_wav)

    src_energy = 10.0 ** (src_m.rms_dbfs / 10.0)
    res_energy = 10.0 ** (res_m.rms_dbfs / 10.0)
    residual_ratio = float(res_energy / max(src_energy, 1e-12))

    high_retention = float(voc_m.high_band_ratio / max(src_m.high_band_ratio, 1e-9))
    dereverb_retention: float | None = None
    if dereverb_wav and dereverb_wav.is_file():
        drv_m = probe_audio_metrics(dereverb_wav)
        dereverb_retention = round(
            float(drv_m.high_band_ratio / max(voc_m.high_band_ratio, 1e-9)), 4
        )

    if source_kind == "dramaCD" and residual_ratio <= dramacd_dry_residual_ratio:
        recommendation = "raw_preferred_pending_listening"
    elif dereverb_retention is not None and dereverb_retention < 0.60:
        recommendation = "vocals_only_dereverb_too_aggressive"
    else:
        recommendation = "separate_vocals_pending_listening"

    return SeparationWindowReport(
        window_id=window_id,
        source_kind=source_kind,
        source_wav=str(source_wav),
        vocals_wav=str(vocals_wav),
        residual_wav=str(residual_wav),
        dereverb_wav=str(dereverb_wav) if dereverb_wav else None,
        source_rms_dbfs=src_m.rms_dbfs,
        vocals_rms_dbfs=voc_m.rms_dbfs,
        residual_rms_dbfs=res_m.rms_dbfs,
        residual_energy_ratio=round(residual_ratio, 5),
        vocals_clipping_ratio=voc_m.clipping_ratio,
        high_band_retention=round(high_retention, 4),
        dereverb_high_band_retention=dereverb_retention,
        recommendation=recommendation,
    )


def _match_stem_file(outputs: list[Path], keywords: tuple[str, ...]) -> Path | None:
    for path in outputs:
        lower = path.name.lower()
        if any(keyword in lower for keyword in keywords):
            return path
    return None


def _set_separator_output_dir(sep: Any, target_dir: Path) -> None:
    target_dir.mkdir(parents=True, exist_ok=True)
    sep.output_dir = str(target_dir)
    if getattr(sep, "model_instance", None) is not None:
        sep.model_instance.output_dir = str(target_dir)


def _resolve_separator_outputs(raw_outputs: list[Any], search_dirs: list[Path]) -> list[Path]:
    resolved: list[Path] = []
    for item in raw_outputs:
        path = Path(item)
        if path.is_file():
            resolved.append(path)
            continue
        for directory in search_dirs:
            candidate = directory / path.name
            if candidate.is_file():
                resolved.append(candidate)
                break
    return resolved


class AudioSeparatorRunner:
    """Cached BS-RoFormer vocal separator with optional Mel-Band RoFormer de-reverb."""

    def __init__(self, config: Phase1Config, model_cache_dir: Path | None = None) -> None:
        self.config = config
        self.model_cache_dir = model_cache_dir or (config.work_root / ".model_cache" / "audio_separator")
        self.model_cache_dir.mkdir(parents=True, exist_ok=True)
        self._vocal_sep: Any | None = None
        self._dereverb_sep: Any | None = None

    def _build_separator(self, model_filename: str, output_dir: Path) -> Any:
        try:
            from audio_separator.separator import Separator
        except ImportError as exc:
            raise RuntimeError(
                "audio-separator is not installed. Run on Colab A100 after installing "
                "`audio-separator[gpu]` (or CPU `audio-separator`)."
            ) from exc

        sep = Separator(
            output_dir=str(output_dir),
            output_format="WAV",
            sample_rate=self.config.sample_rate,
            model_file_dir=str(self.model_cache_dir),
            normalization_threshold=0.98,
        )
        sep.load_model(model_filename=model_filename)
        return sep

    def separate_file(
        self,
        input_wav: Path,
        output_dir: Path,
        *,
        run_dereverb: bool | None = None,
        force: bool = False,
    ) -> dict[str, Path | None]:
        """Separate vocals + residual (and optional de-reverb) as 44.1 kHz float32 WAVs."""
        output_dir.mkdir(parents=True, exist_ok=True)
        use_dereverb = self.config.enable_dereverb if run_dereverb is None else run_dereverb

        manifest_path = output_dir / "separation_manifest.json"
        vocals_dst = output_dir / "vocals.wav"
        residual_dst = output_dir / "residual.wav"
        dereverb_dst = output_dir / "vocals_dereverb.wav"

        input_hash = sha256_file(input_wav)
        profile_key = {
            "input_sha256": input_hash,
            "vocal_model": self.config.vocal_model,
            "dereverb_model": self.config.dereverb_model if use_dereverb else None,
            "sample_rate": self.config.sample_rate,
        }

        if not force and manifest_path.is_file() and vocals_dst.is_file() and residual_dst.is_file():
            existing = json.loads(manifest_path.read_text(encoding="utf-8"))
            if existing.get("profile") == profile_key and (not use_dereverb or dereverb_dst.is_file()):
                return {
                    "vocals": vocals_dst,
                    "residual": residual_dst,
                    "dereverb": dereverb_dst if use_dereverb else None,
                    "final_vocals": dereverb_dst if use_dereverb else vocals_dst,
                }

        stage_tmp = output_dir / "_tmp_vocal"
        if stage_tmp.exists():
            shutil.rmtree(stage_tmp)
        stage_tmp.mkdir(parents=True, exist_ok=True)

        if self._vocal_sep is None:
            self._vocal_sep = self._build_separator(self.config.vocal_model, stage_tmp)
        _set_separator_output_dir(self._vocal_sep, stage_tmp)

        raw_outputs = _resolve_separator_outputs(
            self._vocal_sep.separate(str(input_wav)),
            [stage_tmp, output_dir],
        )
        voc_src = _match_stem_file(raw_outputs, ("vocal",))
        res_src = _match_stem_file(raw_outputs, ("instrument", "no_vocal", "other", "residual"))
        if voc_src is None or res_src is None:
            raise RuntimeError(
                f"Vocal separation failed to produce both vocals and residual stems for {input_wav}. "
                f"Outputs: {[p.name for p in raw_outputs]}"
            )

        # Normalize stems to canonical 44.1 kHz mono float32 WAV
        voc_mono, voc_sr = load_mono_float(voc_src)
        res_mono, res_sr = load_mono_float(res_src)
        sf.write(str(vocals_dst), voc_mono, voc_sr, subtype="FLOAT")
        sf.write(str(residual_dst), res_mono, res_sr, subtype="FLOAT")
        shutil.rmtree(stage_tmp, ignore_errors=True)

        final_vocals = vocals_dst
        if use_dereverb:
            drv_tmp = output_dir / "_tmp_dereverb"
            if drv_tmp.exists():
                shutil.rmtree(drv_tmp)
            drv_tmp.mkdir(parents=True, exist_ok=True)

            if self._dereverb_sep is None:
                self._dereverb_sep = self._build_separator(self.config.dereverb_model, drv_tmp)
            _set_separator_output_dir(self._dereverb_sep, drv_tmp)

            drv_outputs = _resolve_separator_outputs(
                self._dereverb_sep.separate(str(vocals_dst)),
                [drv_tmp, output_dir],
            )
            dry_src = _match_stem_file(drv_outputs, ("noreverb", "dry", "no_reverb", "vocal"))
            if dry_src is None:
                raise RuntimeError(
                    f"De-reverb separation did not produce a dry stem for {vocals_dst}. "
                    f"Outputs: {[p.name for p in drv_outputs]}"
                )
            dry_mono, dry_sr = load_mono_float(dry_src)
            sf.write(str(dereverb_dst), dry_mono, dry_sr, subtype="FLOAT")
            shutil.rmtree(drv_tmp, ignore_errors=True)
            final_vocals = dereverb_dst

        manifest_path.write_text(
            json.dumps(
                {
                    "schema_version": 1,
                    "profile": profile_key,
                    "vocals_sha256": sha256_file(vocals_dst),
                    "residual_sha256": sha256_file(residual_dst),
                    "dereverb_sha256": sha256_file(dereverb_dst) if use_dereverb else None,
                },
                ensure_ascii=False,
                indent=2,
            ),
            encoding="utf-8",
        )
        return {
            "vocals": vocals_dst,
            "residual": residual_dst,
            "dereverb": dereverb_dst if use_dereverb else None,
            "final_vocals": final_vocals,
        }

    def probe_dramacd_dry_bypass(
        self,
        decoded_wav: Path,
        probe_dir: Path,
        *,
        probe_duration_sec: float = 30.0,
    ) -> tuple[bool, float]:
        """Probe a center 30s slice of a Drama CD track; return (is_dry_bypass, residual_ratio)."""
        info = sf.info(str(decoded_wav))
        total_sec = float(info.frames) / float(info.samplerate)
        start_sec = max(0.0, (total_sec - probe_duration_sec) / 2.0)
        dur_sec = min(probe_duration_sec, total_sec)

        probe_dir.mkdir(parents=True, exist_ok=True)
        cache_json = probe_dir / "dry_probe.json"
        if cache_json.is_file():
            cached = json.loads(cache_json.read_text(encoding="utf-8"))
            return bool(cached["is_dry_bypass"]), float(cached["residual_energy_ratio"])

        probe_wav = probe_dir / "probe_source.wav"
        decode_to_wav44k_float(
            decoded_wav,
            probe_wav,
            sample_rate=self.config.sample_rate,
            mono=False,
            start_seconds=start_sec,
            duration_seconds=dur_sec,
        )
        stems = self.separate_file(probe_wav, probe_dir, run_dereverb=False)
        assert stems["vocals"] is not None and stems["residual"] is not None
        rep = evaluate_separation_pair(
            window_id=probe_dir.name,
            source_kind="dramaCD",
            source_wav=probe_wav,
            vocals_wav=stems["vocals"],
            residual_wav=stems["residual"],
            dramacd_dry_residual_ratio=self.config.dramacd_dry_residual_ratio,
        )
        is_dry = rep.residual_energy_ratio <= self.config.dramacd_dry_residual_ratio
        cache_json.write_text(
            json.dumps(
                {
                    "is_dry_bypass": is_dry,
                    "residual_energy_ratio": rep.residual_energy_ratio,
                    "threshold": self.config.dramacd_dry_residual_ratio,
                },
                ensure_ascii=False,
                indent=2,
            ),
            encoding="utf-8",
        )
        return is_dry, rep.residual_energy_ratio


def run_fixed_acceptance_windows(
    config: Phase1Config,
    *,
    test_dereverb: bool = True,
) -> list[SeparationWindowReport]:
    """Run paired separation acceptance on fixed anime and Drama CD windows."""
    spec_path = config.acceptance_spec_path
    if not spec_path.is_file():
        raise FileNotFoundError(f"Acceptance window spec not found: {spec_path}")

    spec = json.loads(spec_path.read_text(encoding="utf-8"))
    dirs = config.ensure_dirs()
    runner = AudioSeparatorRunner(config)
    reports: list[SeparationWindowReport] = []

    for window in spec.get("windows", []):
        win_id = str(window["id"])
        source_kind = str(window["source_kind"])
        rel_source = str(window["source_path"])
        # Resolve relative to raw_root when source_path begins with Voice/Data/Raw/
        prefix = "Voice/Data/Raw/"
        if rel_source.startswith(prefix):
            src_media = config.raw_root / rel_source[len(prefix) :]
        else:
            src_media = Path(rel_source)
        if not src_media.is_file():
            raise FileNotFoundError(f"Acceptance source media not found: {src_media}")

        win_dir = dirs["acceptance"] / win_id
        win_dir.mkdir(parents=True, exist_ok=True)
        source_wav = win_dir / "source.wav"
        decode_to_wav44k_float(
            src_media,
            source_wav,
            sample_rate=config.sample_rate,
            mono=False,
            start_seconds=float(window["start_seconds"]),
            duration_seconds=float(window["duration_seconds"]),
        )
        stems = runner.separate_file(source_wav, win_dir, run_dereverb=test_dereverb)
        assert stems["vocals"] is not None and stems["residual"] is not None
        report = evaluate_separation_pair(
            window_id=win_id,
            source_kind=source_kind,
            source_wav=source_wav,
            vocals_wav=stems["vocals"],
            residual_wav=stems["residual"],
            dereverb_wav=stems["dereverb"],
            dramacd_dry_residual_ratio=config.dramacd_dry_residual_ratio,
        )
        reports.append(report)

    summary_path = dirs["acceptance"] / "acceptance_summary.json"
    summary_path.write_text(
        json.dumps([r.to_dict() for r in reports], ensure_ascii=False, indent=2),
        encoding="utf-8",
    )
    return reports
