import os
import sys
import tempfile
import unittest
from unittest.mock import patch, Mock

import bench_compare


class CompareTest(unittest.TestCase):
    def test_stops_only_launched_process_on_failure(self):
        process = Mock(pid=123)
        process.poll.return_value = None
        with tempfile.TemporaryDirectory() as root:
            open(os.path.join(root, "agent.py"), "w").close()
            with patch.object(sys, "argv", ["bench_compare.py", "ghostty", "--root", root]), \
                 patch.object(bench_compare, "ghostty", return_value=process), \
                 patch.object(bench_compare, "measure", side_effect=RuntimeError("failed")):
                with self.assertRaises(RuntimeError):
                    bench_compare.main()
        process.terminate.assert_called_once_with()
        process.wait.assert_called_once_with()

    def test_herdr_does_not_launch(self):
        with tempfile.TemporaryDirectory() as root:
            open(os.path.join(root, "agent.py"), "w").close()
            with patch.object(sys, "argv", ["bench_compare.py", "herdr", "--root", root]), \
                 patch.object(bench_compare, "ghostty") as launch:
                with self.assertRaises(SystemExit):
                    bench_compare.main()
                launch.assert_not_called()


if __name__ == "__main__":
    unittest.main()
