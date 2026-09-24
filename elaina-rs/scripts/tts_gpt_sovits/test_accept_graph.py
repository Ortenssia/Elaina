import copy
import unittest

from accept_graph import inspect_memory, inspect_pair


class AcceptanceTests(unittest.TestCase):
    def rows(self, profile, seconds, count=72):
        return [{"profile": profile, "text": ("short", "middle", "long")[i % 3],
                 "round": i // 3, "seconds": seconds, "pcm_sha256": str(i % 3),
                 "frames": 100, "sample_rate": 32000, "rss_mib": 1800,
                 "private_mib": 4800, "cuda_allocated_mib": 1450,
                 "cuda_reserved_mib": 1500, "full_collections": (i + 1) // 16}
                for i in range(count)]

    def memory_run(self, profile):
        return {"profile": profile, "identity": "runtime", "gpu": "gpu", "seed": 1,
                "speed": 1, "records": self.rows(profile, 1)}

    def test_require_incremental_speedup_and_exact_pcm(self):
        rows = self.rows("graph", 1) + self.rows("graph-cleanup", 0.8)
        inspect_pair({"records": rows}, "graph", minimum_reduction=0.05)
        rows[-1]["pcm_sha256"] = "different"
        with self.assertRaisesRegex(ValueError, "PCM mismatch"):
            inspect_pair({"records": rows}, "graph")
        rows = self.rows("graph", 1) + self.rows("graph-cleanup", 0.98)
        with self.assertRaisesRegex(ValueError, "Insufficient"):
            inspect_pair({"records": rows}, "graph", minimum_reduction=0.05)

    def test_sustained_memory_and_collection_bounds(self):
        before, after = self.memory_run("graph"), self.memory_run("graph-cleanup")
        self.assertEqual(inspect_memory(before, after)["requests"], 72)
        for field, value in (("full_collections", 3), ("rss_mib", 1900),
                             ("cuda_allocated_mib", 1460), ("pcm_sha256", "different")):
            bad = copy.deepcopy(after)
            bad["records"][-1][field] = value
            with self.assertRaises(ValueError):
                inspect_memory(before, bad)


if __name__ == "__main__":
    unittest.main()
