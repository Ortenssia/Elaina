import gc
import unittest
import weakref
from unittest.mock import Mock, patch

from cleanup import RequestCleanup


class CleanupTests(unittest.TestCase):
    def setUp(self):
        self.original, self.release = Mock(), Mock()
        self.now = 0.0
        self.cleanup = RequestCleanup(self.original, self.release, max_requests=3,
                                      max_seconds=10, clock=lambda: self.now)

    def request(self, eligible=True, rate=32000, error=False):
        def generate():
            try:
                if error:
                    raise RuntimeError("inference failed")
                yield rate, b"pcm"
            finally:
                self.cleanup()
        return self.cleanup.wrap(generate(), lambda: eligible, 32000)

    @patch("cleanup.gc.collect")
    def test_bounded_requests_and_allocator_release(self, collect):
        for _ in range(7):
            self.assertEqual(list(self.request()), [(32000, b"pcm")])
        self.assertEqual(self.original.call_count, 2)
        self.assertEqual(self.release.call_count, 5)
        self.assertEqual(collect.call_args_list, [((0,),)] * 5)
        self.assertEqual(self.cleanup.pending, 1)
        self.assertTrue(gc.isenabled())

    @patch("cleanup.gc.collect")
    def test_api_next_then_close_and_elapsed_bound(self, collect):
        request = self.request()
        next(request)
        request.close()
        self.assertEqual(self.release.call_count, 1)
        self.now = 10
        list(self.request())
        self.original.assert_called_once()
        self.assertEqual(self.cleanup.pending, 0)
        self.cleanup()  # Model initialization/reload outside a request.
        self.assertEqual(self.original.call_count, 2)

    @patch("cleanup.gc.collect")
    def test_streaming_cancellation_invalid_result_and_error_force_full(self, collect):
        stream = self.request(eligible=False)
        next(stream)
        stream.close()
        list(self.request(rate=16000))  # Upstream error sentinel.
        with self.assertRaisesRegex(RuntimeError, "inference failed"):
            list(self.request(error=True))
        self.assertGreaterEqual(self.original.call_count, 3)
        self.release.assert_not_called()
        collect.assert_not_called()
        self.assertEqual(self.cleanup._active, 0)

    @patch("cleanup.gc.collect")
    def test_error_after_yield_and_recovery(self, collect):
        def generate():
            try:
                yield 32000, b"pcm"
                raise RuntimeError("late failure")
            finally:
                self.cleanup()
        with self.assertRaisesRegex(RuntimeError, "late failure"):
            list(self.cleanup.wrap(generate(), lambda: True, 32000))
        self.original.assert_called_once()
        self.assertEqual(self.cleanup.pending, 0)
        list(self.request())
        self.assertEqual(self.cleanup.pending, 1)

    @patch("cleanup.gc.collect", side_effect=RuntimeError("GC failure"))
    def test_cleanup_failure_falls_back(self, collect):
        list(self.request())
        self.original.assert_called_once()
        self.assertEqual(self.cleanup.pending, 0)

    @patch("cleanup.gc.isenabled", return_value=False)
    def test_disabled_automatic_gc_preserves_full_cleanup(self, enabled):
        list(self.request())
        self.original.assert_called_once()
        self.release.assert_not_called()

    def test_old_generation_cycles_are_collected_at_the_bound(self):
        class Cycle:
            pass
        value = Cycle()
        value.self = value
        reference = weakref.ref(value)
        gc.collect(1)
        del value
        self.cleanup.original = gc.collect
        list(self.request())
        list(self.request())
        self.assertIsNotNone(reference())
        list(self.request())
        self.assertIsNone(reference())


if __name__ == "__main__":
    unittest.main()
