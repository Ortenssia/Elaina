"""Bound full heap scans without retaining the CUDA allocator's free blocks."""
import gc
import time


FULL_GC_REQUESTS = 16
FULL_GC_SECONDS = 30.0


class RequestCleanup:
    def __init__(self, original, release, *, max_requests=FULL_GC_REQUESTS,
                 max_seconds=FULL_GC_SECONDS, clock=time.monotonic):
        if max_requests < 1 or max_seconds <= 0:
            raise ValueError("Cleanup bounds must be positive")
        self.original, self.release, self.clock = original, release, clock
        self.max_requests, self.max_seconds = max_requests, max_seconds
        self.pending = 0
        self.last_full = clock()
        self.full_count = self.young_count = 0
        self._successful = False
        self._active = 0

    def full(self):
        self.original()
        self.pending = 0
        self.last_full = self.clock()
        self.full_count += 1

    def __call__(self):
        if (not self._successful or self._active != 1 or not gc.isenabled()
                or self.pending + 1 >= self.max_requests
                or self.clock() - self.last_full >= self.max_seconds):
            return self.full()
        try:
            gc.collect(0)
            self.release()
        except Exception:
            return self.full()
        self.pending += 1
        self.young_count += 1

    def wrap(self, generator, eligible, sample_rate):
        """Only a successful, single-result request may amortize full GC.

        The upstream HTTP API takes next(generator), then closes it. Explicitly
        close the inner generator while the success flag is still in scope so
        its finally/empty_cache runs for that request, including cancellation.
        Streaming and failed requests always retain the original cleanup.
        """
        previous = self._successful
        self._successful = False
        self._active += 1
        try:
            for result in generator:
                self._successful = eligible() and result[0] == sample_rate
                yield result
        except GeneratorExit:
            raise
        except BaseException:
            self._successful = False
            self.full()
            raise
        finally:
            try:
                generator.close()
            finally:
                self._active -= 1
                self._successful = previous
