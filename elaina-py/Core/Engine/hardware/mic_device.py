"""Real-time microphone capture with Voice Activity Detection.

Supports two modes:
  - Push-to-talk: hold button to record, release to transcribe
  - Auto VAD: automatically detects speech and silence boundaries
"""
from __future__ import annotations

import threading
import time
from collections import deque

import numpy as np
import sounddevice as sd
import webrtcvad


# Audio settings
SAMPLE_RATE = 16000         # 16kHz for faster_whisper compatibility
BLOCK_SIZE = 480            # 30ms frames at 16kHz
VAD_MODE = 2                # 0-3, 3 is most aggressive (good for close mic)
SILENCE_DURATION = 1.0      # seconds of silence to stop recording
MIN_SPEECH_DURATION = 0.4   # minimum speech to trigger (avoid clicks)
MAX_RECORD_DURATION = 15.0  # safety cap in seconds
PRE_ROLL_DURATION = 0.3     # keep a short lead-in so VAD does not clip first syllables


class MicCapture:
    """Captures microphone audio with VAD-based speech detection."""

    def __init__(self, silence_duration: float = 1.0, max_record_duration: float = 15.0):
        self._vad = webrtcvad.Vad(VAD_MODE)
        self._stream: sd.InputStream | None = None
        self._buffer: list[bytes] = []
        self._recording = False
        self._running = False
        self._speech_active = False
        self._speech_start_time = 0.0
        self._last_speech_time = 0.0
        self._on_speech_result: callable | None = None
        self._on_speech_start: callable | None = None
        self._speech_start_notified = False
        self._vad_accumulator = b""
        pre_roll_frames = max(1, int(PRE_ROLL_DURATION * SAMPLE_RATE / BLOCK_SIZE))
        self._pre_roll: deque[bytes] = deque(maxlen=pre_roll_frames)
        self.silence_duration = silence_duration
        self.max_record_duration = max_record_duration

    def _audio_callback(self, indata: np.ndarray, frames: int, time_info, status):
        """Called by sounddevice for each audio block."""
        if not self._running or status:
            return

        # Convert float32 [-1,1] to int16 PCM
        audio_int16 = (indata[:, 0] * 32767).astype(np.int16).tobytes()

        if not self._recording:
            # Buffer audio for VAD processing (must process in exactly 30ms / 960 bytes chunks)
            self._vad_accumulator += audio_int16
            
            frame_size = BLOCK_SIZE * 2 # 960 bytes
            while len(self._vad_accumulator) >= frame_size:
                frame = self._vad_accumulator[:frame_size]
                self._vad_accumulator = self._vad_accumulator[frame_size:]
                
                is_speech = self._vad.is_speech(frame, SAMPLE_RATE)
                if is_speech:
                    if not self._speech_active:
                        self._speech_active = True
                        self._speech_start_notified = False
                        self._speech_start_time = time.time()
                        self._buffer = list(self._pre_roll)
                        self._pre_roll.clear()
                        if self._on_speech_start and not self._speech_start_notified:
                            self._speech_start_notified = True
                            callback = self._on_speech_start
                            def _run_speech_start_callback():
                                try:
                                    callback()
                                except Exception as e:
                                    print(f"[MicCapture] Speech-start callback error: {e}")
                            threading.Thread(target=_run_speech_start_callback, daemon=True).start()
                    self._last_speech_time = time.time()
                    self._buffer.append(frame)
                    
                    # SAFETY CAP: if recording exceeds max_record_duration, finalize it to get a response
                    if time.time() - self._speech_start_time > self.max_record_duration:
                        self._finalize_utterance()
                        break
                elif self._speech_active:
                    # Check silence duration
                    silence = time.time() - self._last_speech_time
                    speech_dur = self._last_speech_time - self._speech_start_time
                    if silence > self.silence_duration and speech_dur > MIN_SPEECH_DURATION:
                        self._finalize_utterance()
                        break
                    elif silence > self.silence_duration:
                        # Too short, discard
                        self._speech_active = False
                        self._buffer = []
                    else:
                        # Still in gap between words
                        self._buffer.append(frame)
                else:
                    self._pre_roll.append(frame)
        else:
            # Push-to-talk mode: just record everything
            self._buffer.append(audio_int16)
            if time.time() - self._recording_start > self.max_record_duration:
                self.stop_recording()

    def _finalize_utterance(self):
        """Convert buffer to numpy array and invoke callback."""
        self._speech_active = False
        self._speech_start_notified = False
        self._vad_accumulator = b""
        if not self._buffer or self._on_speech_result is None:
            self._buffer = []
            return
        audio_data = b"".join(self._buffer)
        self._buffer = []
        callback = self._on_speech_result

        def _run_callback():
            try:
                callback(audio_data)
            except Exception as e:
                print(f"[MicCapture] Speech callback error: {e}")

        threading.Thread(target=_run_callback, daemon=True).start()

    # --- Public API ---

    def start(self, on_speech_result: callable, mode: str = "vad", on_speech_start: callable | None = None) -> None:
        """Start background microphone listening.

        Args:
            on_speech_result: callback(audio_bytes: bytes) when speech is detected
            mode: "vad" (auto-detect) or "ptt" (push-to-talk, use start/stop_recording)
            on_speech_start: callback() when speech onset is detected
        """
        self._on_speech_result = on_speech_result
        self._on_speech_start = on_speech_start
        self._mode = mode
        self._running = True
        self._recording = False
        self._speech_active = False
        self._speech_start_notified = False
        self._buffer = []
        self._vad_accumulator = b""
        self._pre_roll.clear()

        def _init_stream():
            try:
                self._stream = sd.InputStream(
                    samplerate=SAMPLE_RATE,
                    channels=1,
                    dtype="float32",
                    blocksize=BLOCK_SIZE,
                    callback=self._audio_callback,
                )
                if self._running:
                    self._stream.start()
            except Exception as e:
                print(f"[MicCapture] Error starting stream: {e}")
                self._running = False

        threading.Thread(target=_init_stream, daemon=True).start()

    def start_recording(self) -> None:
        """Begin push-to-talk recording."""
        self._recording = True
        self._buffer = []
        self._recording_start = time.time()

    def stop_recording(self) -> str | None:
        """Stop push-to-talk recording and return transcribed text placeholder.

        Returns the raw PCM bytes for downstream ASR processing.
        """
        if not self._recording or not self._buffer:
            self._recording = False
            return None
        self._recording = False
        audio_data = b"".join(self._buffer)
        self._buffer = []
        return audio_data

    def get_and_clear_buffer(self) -> bytes | None:
        """Retrieve all currently accumulated audio bytes and clear the buffer."""
        if not self._buffer and not self._vad_accumulator:
            return None
        # Combine both fully classified buffer and any leftover VAD bytes
        audio_data = b"".join(self._buffer) + self._vad_accumulator
        self._buffer = []
        self._vad_accumulator = b""
        return audio_data

    def stop(self) -> None:
        """Stop microphone capture."""
        self._running = False
        self._vad_accumulator = b""
        self._pre_roll.clear()
        
        stream_to_close = self._stream
        self._stream = None

        if stream_to_close:
            def _close_stream(stream):
                try:
                    stream.stop()
                    stream.close()
                except Exception as e:
                    print(f"[MicCapture] Error closing stream: {e}")

            threading.Thread(target=_close_stream, args=(stream_to_close,), daemon=True).start()
