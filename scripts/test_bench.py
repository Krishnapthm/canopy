"""Run with python -m unittest discover -s scripts -p test_bench.py."""

import os
import sys
import time
import tempfile
import unittest
from unittest.mock import patch

import bench


class BenchmarkTest(unittest.TestCase):
    def test_a_run_installs_the_skill_in_its_own_folder(self):
        with patch.object(bench, "ROOT", "/scratch", create=True), patch.object(bench, "SESSION", "hb", create=True):
            self.assertEqual(bench.env()["CANOPY_SKILL_HOME"], "/scratch/skill-home")

    def test_a_run_names_only_shipped_layouts(self):
        for name in bench.LAYOUTS:
            self.assertTrue(os.path.exists(os.path.join(bench.HERE, "..", "defaults", "layouts", f"{name}.json")), name)

    def test_panes_are_measured_inside_the_space(self):
        calls = []
        with patch.object(bench, "ROOT", "/scratch", create=True), patch.object(bench, "do", lambda bin, command, args=None: calls.append(command)):
            bench.panes_set("canopy", calls.append)
        first = calls.index("ten-idle-shells")
        self.assertEqual(calls[first - 2:first], ["canvas.space", "canvas.fit_all"])
        self.assertEqual(calls[-1], "ten-shells-one-spinner")

    def test_percentiles_are_nearest_rank(self):
        self.assertEqual(bench.percentiles(range(100, 0, -1)), {"p50_ms": 50, "p95_ms": 95})
        self.assertEqual(bench.percentiles([7]), {"p50_ms": 7, "p95_ms": 7})

    def test_the_run_set_grows_to_twelve_terminals_and_skips_a_missing_run(self):
        terminals, names = [1], []

        def do(bin, command, args=None):
            if command == "tab.new":
                terminals[0] += 1
            return {"panes": [{"kind": "terminal"}] * terminals[0]}

        with patch.object(bench, "do", do), patch.object(bench.time, "sleep"), patch.object(bench, "has_run", return_value=False), \
                patch.object(bench, "timed", lambda name, samples, once: name):
            bench.run_set("canopy", names.append)
        self.assertEqual(terminals[0], 12)
        self.assertEqual(names[-2:], ["pane-list-12", "pane-list-12-lines-0"])
        self.assertFalse([n for n in names if n.startswith("run-")])

    def test_elapsed_per_draw_uses_unrounded_draw_totals(self):
        with tempfile.TemporaryDirectory(prefix="herdr-bench-test-") as root:
            with open(os.path.join(root, "frames.jsonl"), "w") as f:
                f.write('{"window":100,"frame_ms":800}\n')
                f.write('{"window":1,"frame_ms":0.02}\n')
            with patch.object(bench, "ROOT", root):
                result = bench.frames_since(1)
        self.assertEqual(result["window"], 1)
        self.assertEqual(result["render_to_paint_ms"], 0.02)

    @unittest.skipUnless(sys.platform == "darwin", "macOS rusage")
    def test_rusage_reports_this_process_footprint(self):
        before = bench.rusage(os.getpid())
        block = bytearray(64 << 20)
        for i in range(0, len(block), 4096):
            block[i] = 1
        after = bench.rusage(os.getpid())
        self.assertGreaterEqual(after["footprint"] - before["footprint"], 32 << 20)
        self.assertGreaterEqual(after["peak_footprint"], after["footprint"])

    @unittest.skipUnless(sys.platform == "win32", "native Windows process accounting")
    def test_native_cpu_and_memory_account_for_real_work(self):
        before, rss = bench.windows_process(os.getpid())
        until = time.monotonic() + 0.15
        while time.monotonic() < until:
            pass
        after, _ = bench.windows_process(os.getpid())
        self.assertGreater(after, before)
        self.assertGreater(rss, 0)
        self.assertEqual(bench.windows_process(0xFFFFFFFF), (None, None))


if __name__ == "__main__":
    unittest.main()
