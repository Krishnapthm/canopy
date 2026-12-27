#!/usr/bin/env python3
# Modified for Canopy.
"""The bench's scenarios in Ghostty alone and in Canopy 1.x inside Ghostty,
measured the same way (macOS: instructions, energy, wakeups) for a CPU
baseline comparison.

    scripts/bench_compare.py ghostty|herdr --root <bench artifact folder>

Run `scripts/bench.py` first: it writes the fake agent. The Herdr comparison
is disabled until its configuration and session isolation are verified.
"""

import argparse
import os
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import bench  # noqa: E402

GHOSTTY = "/Applications/Ghostty.app"


def measure(name, pids, secs=10):
    time.sleep(3)
    a = [bench.rusage(p) for p in pids]
    c0 = sum(bench.cpu_seconds(p) or 0 for p in pids)
    t = time.time()
    time.sleep(secs)
    took = time.time() - t
    b = [bench.rusage(p) for p in pids]
    cpu = 100 * (sum(bench.cpu_seconds(p) or 0 for p in pids) - c0) / took
    d = lambda k: sum(y[k] - x[k] for x, y in zip(a, b)) / took
    print(f"{name:16} {d('instructions') / 1e6:7.1f} Minstr/s {d('energy_nj') / 1e6:6.1f} mW {d('wakeups'):6.1f} wakeups/s  cpu {cpu:5.1f}%", flush=True)


def ghostty(*cmd):
    return subprocess.Popen([os.path.join(GHOSTTY, "Contents/MacOS/ghostty"),
                             "--font-size=15", "--window-width=140", "--window-height=40",
                             "--confirm-close-surface=false", "--quit-after-last-window-closed=true", "-e", *cmd])


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("target", choices=["ghostty", "herdr"])
    ap.add_argument("--root", required=True, help="artifact folder printed by scripts/bench.py")
    args = ap.parse_args()
    AGENT = os.path.join(args.root, "agent.py")
    TUI = os.path.join(args.root, "tui.py")
    if not os.path.exists(AGENT):
        sys.exit("run scripts/bench.py once first (it writes the fake agent)")
    py = sys.executable
    if args.target == "herdr":
        sys.exit("bench: Herdr comparison disabled until isolation is verified")
    for name, command in (("idle-shell", ["/bin/zsh"]), ("agent", [py, AGENT]), ("tui", [py, TUI])):
        process = ghostty(*command)
        try:
            measure(name, [process.pid])
        finally:
            if process.poll() is None:
                process.terminate()
            process.wait()


if __name__ == "__main__":
    main()
