"""Input validation and content-cache regression checks for reference audio."""
import io
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import numpy as np
import soundfile as sf

from reference_audio import ReferenceEncoder, decode


def wav(samples, rate=16000):
    output = io.BytesIO()
    sf.write(output, samples, rate, format="WAV", subtype="FLOAT")
    return output.getvalue()


class ReferenceTests(unittest.TestCase):
    def test_invalid_silent_and_excessive_audio_are_rejected(self):
        for payload in (b"not audio", wav(np.zeros(16000)),
                        wav(np.ones(16)), wav(np.ones(31 * 16000))):
            with self.assertRaises(ValueError):
                decode(payload)

    def test_cache_tracks_content_instead_of_filename_and_returns_copies(self):
        class Session:
            def run(self, *_):
                return [np.arange(256, dtype=np.float32)[None]]

        with tempfile.TemporaryDirectory() as directory:
            reference = Path(directory) / "reference.wav"
            encoder = ReferenceEncoder(directory)
            encoder.session = Session()
            samples = np.sin(np.arange(16000, dtype=np.float32) / 20) * 0.2
            reference.write_bytes(wav(samples))
            with patch("reference_audio.features", return_value=np.zeros((1, 98, 80), np.float32)):
                first = encoder.extract(reference)
                first[0] = -999
                self.assertEqual(encoder.extract(reference)[0], 0)
                reference.write_bytes(wav(samples * 0.5))
                encoder.extract(reference)
            self.assertEqual(encoder.extractions, 2)
            self.assertEqual(encoder.cache_hits, 1)

    def test_missing_reference_and_missing_encoder_fail_explicitly(self):
        with tempfile.TemporaryDirectory() as directory:
            encoder = ReferenceEncoder(directory)
            with self.assertRaises(ValueError):
                encoder.extract(Path(directory) / "missing.wav")
            with self.assertRaises(RuntimeError):
                encoder.load()


if __name__ == "__main__":
    unittest.main()
