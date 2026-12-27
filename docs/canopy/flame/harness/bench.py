#!/usr/bin/env python3
# Modified for Canopy.
"""How much CPU the app uses, and how often it draws, in fixed scenarios.

    scripts/bench.py [--bin target/release/canopy] [--seconds 20] [--sample]

Runs the app on its own temporary home and core session, so nothing of yours
is touched; prints the artifact folder and keeps it after cleanup. Requires hc
on PATH and the Python running this script. Every scenario set uses only Python
fixture programs. The window must stay
visible while it runs (hidden windows aren't drawn, which flatters the
numbers). Per scenario: CPU % of the app, the core and its holder
(averaged over the run, 100 = one core), and draws per second (window
renders, terminal renders, terminal grid paints). --sample also takes a
macOS `sample` profile per scenario into the bench folder.
"""

import argparse
import ctypes
from ctypes import wintypes
import json
import os
import shutil
import socket
import subprocess
import sys
import time
import tempfile

ROOT = None
SESSION = None
HERE = os.path.dirname(os.path.abspath(__file__))

# Like an agent: a spinner line redrawn in place, text streaming below it.
AGENT = r"""
import sys, time, itertools
sys.stdout.write("\033]7501;state=working:app=pi\033\\")
words = "the quick brown fox reads the diff and writes a careful patch for the failing test".split()
spin = itertools.cycle("|/-\\")
n = 0
while True:
    n += 1
    line = " ".join(words[(n + i) % len(words)] for i in range(12))
    sys.stdout.write(f"\r\033[K{line} {n}\n\033[2m{next(spin)} working {n // 20}s\033[0m")
    sys.stdout.flush()
    time.sleep(0.05)
"""

# Like an agent's screen while it works: a screenful once, then its status line
# redrawn in place 10 times a second, and a new line now and then.
TUI = r"""
import sys, time, itertools
w = sys.stdout.write
w("\033]7501;state=working:app=pi\033\\")
for i in range(40):
    w(f"\033[3{i % 7 + 1}m{i:3}\033[0m the agent read the diff, ran the tests and wrote a careful patch\r\n")
spin = itertools.cycle("\u280b\u2819\u2839\u2838\u283c\u2834\u2826\u2827\u2807\u280f")
n = 0
while True:
    n += 1
    if n % 20 == 0:
        w(f"\r\033[2K{n:5} another line of output\r\n")
    w(f"\r\033[2K\033[36m{next(spin)}\033[0m working {n // 10}s  esc to interrupt")
    sys.stdout.flush()
    time.sleep(0.1)
"""

# A free spinner: one character redrawn in place, no agent state.
SPINNER = r"""
import sys, time, itertools
for c in itertools.cycle("|/-\\"):
    sys.stdout.write(f"\r{c}")
    sys.stdout.flush()
    time.sleep(0.08)
"""

# Agents that only report: idle, or working without a word of output (the
# spinners are all that moves), or working with a title that animates
# (in front, or after a prefix).
REPORTS = r"""
import sys, time, itertools
state = sys.argv[1]
sys.stdout.write(f"\033]7501;state={'idle' if state == 'idle' else 'working'}:app=pi\033\\")
sys.stdout.flush()
spin = itertools.cycle("\u280b\u2819\u2839\u2838\u283c\u2834\u2826\u2827\u2807\u280f")
while True:
    if state == "title":
        sys.stdout.write(f"\033]2;{next(spin)} working\007")
        sys.stdout.flush()
    if state == "prefixed":  # omp's: the spinner after a prefix
        sys.stdout.write(f"\033]2;\u03c0 {next(spin)} task\007")
        sys.stdout.flush()
    time.sleep(0.1)
"""


# Prints three times the scrollback a terminal keeps, then sits idle.
HISTORY = r"""
import time
for i in range(30000):
    print(f"\033[3{i % 7 + 1}m{i:6}\033[0m the agent read the diff, ran the tests and wrote a careful patch for file {i * 7919 % 1000}.rs")
time.sleep(1e6)
"""


# An agent's screen, busy as the file says: "idle", "quiet" (working, printing nothing)
# or "working" (its status line redrawn 10 times a second, a new line now and then).
CREW = r"""
import sys, time, itertools
w = sys.stdout.write
for i in range(60):
    w(f"\033[3{i % 7 + 1}m{i:3}\033[0m the agent read the diff, ran the tests and wrote a careful patch\r\n")
shown = None
for n in itertools.count():
    mode = open(sys.argv[1]).read()
    if mode != shown:
        shown = mode
        w(f"\033]7501;state={'idle' if mode == 'idle' else 'working'}:app=pi\033\\")
    if mode == "working":
        if n % 20 == 0:
            w(f"\r\033[2K{n:5} another line of output\r\n")
        w(f"\r\033[2K\033[36m{'|/-+'[n % 4]}\033[0m working {n // 10}s  esc to interrupt")
    sys.stdout.flush()
    time.sleep(0.1)
"""


def write_pdf(path, pages):
    """A plain text PDF of `pages` pages, so the memory scene needs no fixture file."""
    objs = ["<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [%s] /Count %d >>" % (" ".join(f"{4 + 2 * i} 0 R" for i in range(pages)), pages),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>"]
    for i in range(pages):
        lines = "".join(f"(Page {i + 1}, line {n}: the agent read the diff and wrote a careful patch.) Tj T* " for n in range(40))
        stream = f"BT /F1 11 Tf 14 TL 50 760 Td {lines}ET"
        objs.append(f"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents {5 + 2 * i} 0 R >>")
        objs.append(f"<< /Length {len(stream)} >>\nstream\n{stream}\nendstream")
    out, offsets = "%PDF-1.4\n", []
    for n, obj in enumerate(objs, 1):
        offsets.append(len(out))
        out += f"{n} 0 obj\n{obj}\nendobj\n"
    xref = len(out)
    out += f"xref\n0 {len(objs) + 1}\n0000000000 65535 f \n" + "".join(f"{o:010} 00000 n \n" for o in offsets)
    out += f"trailer\n<< /Size {len(objs) + 1} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n"
    with open(path, "w") as f:
        f.write(out)


def env():
    e = dict(os.environ)
    e.update(
        CANOPY_HOME=f"{ROOT}/home",
        HERDR_APP_HOME=f"{ROOT}/home",  # A binary from before the rename reads only this one.
        HC_SESSION=SESSION,  # Short name avoids macOS socket-path limits.
        XDG_STATE_HOME=f"{ROOT}/state",
        PYTHONIOENCODING="utf-8",
        CANOPY_SKILL_HOME=f"{ROOT}/skill-home",  # The skill install stays out of the real harness folders.
        CANOPY_NO_SOUND="1",
        HERDR_APP_BENCH=f"{ROOT}/frames.jsonl",
        WAYLAND_DISPLAY=e.get("WAYLAND_DISPLAY", ""),
    )
    for key in ("HC_SOCKET", "HC_TERMINAL_ID", "HC_TERMINAL_SOCKET", "HC_SCOPE"):
        e.pop(key, None)
    e["XDG_CONFIG_HOME"] = f"{ROOT}/config"
    return e


def do(bin, command, args=None):
    cmd = [bin, "do", command] + ([json.dumps(args)] if args else [])
    # A fresh window takes a moment to read its layout and refuses until then.
    for _ in range(50):
        out = subprocess.run(cmd, env=env(), capture_output=True, text=True)
        if out.returncode == 0 or "unavailable" not in out.stdout + out.stderr:
            break
        time.sleep(0.2)
    if out.returncode != 0:
        sys.exit(f"bench: {command} failed: {out.stdout}{out.stderr}")
    return json.loads(out.stdout or "{}")


def windows_process(pid):
    """Process CPU seconds and working set, using the same one-core CPU scale as ps."""
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.OpenProcess.restype = wintypes.HANDLE
    kernel.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
    kernel.CloseHandle.argtypes = [wintypes.HANDLE]
    kernel.GetProcessTimes.argtypes = [wintypes.HANDLE] + [ctypes.POINTER(wintypes.FILETIME)] * 4

    class Memory(ctypes.Structure):
        _fields_ = [("cb", wintypes.DWORD), ("faults", wintypes.DWORD)] + [
            (name, ctypes.c_size_t) for name in (
                "peak", "working", "pool_peak", "pool", "nonpaged_peak", "nonpaged", "pagefile", "pagefile_peak")]

    memory = Memory()
    memory.cb = ctypes.sizeof(memory)
    psapi = ctypes.WinDLL("psapi", use_last_error=True)
    psapi.GetProcessMemoryInfo.argtypes = [wintypes.HANDLE, ctypes.POINTER(Memory), wintypes.DWORD]
    handle = kernel.OpenProcess(0x0400 | 0x0010, False, pid)
    if not handle:
        return None, None
    try:
        created, exited, system, user = (wintypes.FILETIME() for _ in range(4))
        cpu = None
        if kernel.GetProcessTimes(handle, ctypes.byref(created), ctypes.byref(exited), ctypes.byref(system), ctypes.byref(user)):
            ticks = lambda t: (t.dwHighDateTime << 32) + t.dwLowDateTime
            cpu = (ticks(system) + ticks(user)) / 1e7
        rss = memory.working / 1024**2 if psapi.GetProcessMemoryInfo(handle, ctypes.byref(memory), memory.cb) else None
        return cpu, rss
    finally:
        kernel.CloseHandle(handle)


def window_state(pid):
    """Windows observations only: visible does not imply unoccluded or presented."""
    if sys.platform != "win32":
        return {"visibility": "unavailable", "activity": "unavailable", "display_hz": None, "occlusion": "unavailable"}
    user = ctypes.WinDLL("user32")
    user.GetForegroundWindow.restype = wintypes.HWND
    user.GetWindow.argtypes = [wintypes.HWND, wintypes.UINT]
    user.GetWindow.restype = wintypes.HWND
    user.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
    for name in ("IsWindowVisible", "IsIconic"):
        getattr(user, name).argtypes = [wintypes.HWND]
    windows = []
    callback_type = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def visit(hwnd, _):
        owner = wintypes.DWORD()
        user.GetWindowThreadProcessId(hwnd, ctypes.byref(owner))
        if owner.value == pid and not user.GetWindow(hwnd, 4):  # unowned top-level window
            windows.append(hwnd)
        return True
    user.EnumWindows(callback_type(visit), 0)
    if not windows:
        return {"visibility": "no-window", "activity": "unavailable", "display_hz": None, "occlusion": "unavailable"}
    hwnd = next((w for w in windows if user.IsWindowVisible(w)), windows[0])
    class Monitor(ctypes.Structure):
        _fields_ = [("cb", wintypes.DWORD), ("monitor", wintypes.RECT), ("work", wintypes.RECT),
                    ("flags", wintypes.DWORD), ("device", wintypes.WCHAR * 32)]
    user.MonitorFromWindow.argtypes = [wintypes.HWND, wintypes.DWORD]
    user.MonitorFromWindow.restype = wintypes.HANDLE
    user.GetMonitorInfoW.argtypes = [wintypes.HANDLE, ctypes.POINTER(Monitor)]
    monitor = Monitor()
    monitor.cb = ctypes.sizeof(monitor)
    gdi = ctypes.WinDLL("gdi32")
    gdi.CreateDCW.argtypes = [wintypes.LPCWSTR, wintypes.LPCWSTR, wintypes.LPCWSTR, wintypes.LPVOID]
    gdi.CreateDCW.restype = wintypes.HDC
    gdi.GetDeviceCaps.argtypes = [wintypes.HDC, ctypes.c_int]
    gdi.DeleteDC.argtypes = [wintypes.HDC]
    dc = gdi.CreateDCW("DISPLAY", monitor.device, None, None) if user.GetMonitorInfoW(user.MonitorFromWindow(hwnd, 2), ctypes.byref(monitor)) else None
    hz = gdi.GetDeviceCaps(dc, 116) if dc else 0
    if dc:
        gdi.DeleteDC(dc)
    return {"visibility": "minimized" if user.IsIconic(hwnd) else "visible" if user.IsWindowVisible(hwnd) else "hidden",
            "activity": "foreground" if user.GetForegroundWindow() == hwnd else "background",
            "display_hz": hz if hz > 1 else None, "occlusion": "unavailable"}


def cpu_seconds(pid):
    """Total CPU time of a process so far ([[dd-]hh:]mm:ss[.ff])."""
    if sys.platform == "win32":
        return windows_process(pid)[0]
    out = subprocess.run(["ps", "-o", "time=", "-p", str(pid)], capture_output=True, text=True).stdout.strip()
    if not out:
        return None
    days, _, rest = out.rpartition("-")
    parts = [float(p) for p in rest.split(":")]
    secs = 0.0
    for p in parts:
        secs = secs * 60 + p
    return secs + (int(days) * 86400 if days else 0)


def rusage(pid):
    """macOS: instructions, cycles, energy (nJ), idle wakeups, and memory
    footprint now and at its peak (bytes; what Activity Monitor shows).

    CPU % depends on which core ran us (Apple Silicon moves work between
    fast and slow cores); instructions and energy don't."""
    if sys.platform != "darwin":
        return None
    import ctypes
    lib = ctypes.CDLL("/usr/lib/libproc.dylib")
    buf = (ctypes.c_uint64 * 64)()  # rusage_info_v6: 16-byte uuid, then u64 fields
    if lib.proc_pid_rusage(int(pid), 6, ctypes.byref(buf)) != 0:
        return None
    f = lambda i: buf[2 + i]  # skip the uuid
    # CPU times are in mach time units (not ns on Apple Silicon).
    tb = (ctypes.c_uint32 * 2)()
    ctypes.CDLL("/usr/lib/libSystem.dylib").mach_timebase_info(ctypes.byref(tb))
    ns = lambda t: t * tb[0] // tb[1]
    return {"instructions": f(29), "cycles": f(30), "energy_nj": f(40), "wakeups": f(2) + f(3), "user_ns": ns(f(0)), "system_ns": ns(f(1)),
            "footprint": f(7), "peak_footprint": f(28)}


def dirty_mb(pid):
    """macOS: the pages a process really keeps in memory or swap (vmmap). The
    footprint can read lower: pages an allocator marked reusable and then used
    again stay out of it."""
    if sys.platform != "darwin":
        return None
    out = subprocess.run(["vmmap", "-summary", str(pid)], capture_output=True, text=True).stdout
    total = next((line.split() for line in out.splitlines() if line.startswith("TOTAL ")), None)
    mb = lambda s: float(s.rstrip("KMG")) * {"K": 1 / 1024, "M": 1, "G": 1024}.get(s[-1], 1 / 2**20)
    return round(mb(total[3]) + mb(total[4])) if total else None


def display():
    """macOS: the main display in pixels. A window's buffers follow it, so only
    runs on the same display compare."""
    if sys.platform != "darwin":
        return None
    js = "ObjC.import('AppKit'); const s = $.NSScreen.mainScreen, f = s.frame.size, k = s.backingScaleFactor; `${f.width * k}x${f.height * k} at ${k}x`"
    return subprocess.run(["osascript", "-l", "JavaScript", "-e", js], capture_output=True, text=True).stdout.strip()


def rss_mb(pid):
    if sys.platform == "win32":
        rss = windows_process(pid)[1]
        return round(rss) if rss is not None else None
    out = subprocess.run(["ps", "-o", "rss=", "-p", str(pid)], capture_output=True, text=True).stdout.strip()
    return round(int(out) / 1024) if out else None


def core_pids():
    out = subprocess.run(["hc", "server", "status", "--json"], env=env(), capture_output=True, text=True).stdout
    s = json.loads(out or "{}")
    holders = [h["pid"] for h in s.get("holders", [])]
    return s.get("pid"), holders


class Launched:
    """The part of Popen the bench uses, for a process started by posix_spawn."""

    def __init__(self, pid):
        self.pid, self.returncode = pid, None

    def poll(self):
        if self.returncode is None:
            pid, status = os.waitpid(self.pid, os.WNOHANG)
            if pid:
                self.returncode = os.waitstatus_to_exitcode(status)
        return self.returncode

    def wait(self, timeout=None):
        deadline = None if timeout is None else time.monotonic() + timeout
        while self.poll() is None:
            if deadline is not None and time.monotonic() > deadline:
                raise subprocess.TimeoutExpired(str(self.pid), timeout)
            time.sleep(0.05)
        return self.returncode

    def terminate(self):
        os.kill(self.pid, 15)

    def kill(self):
        os.kill(self.pid, 9)


def launch(bin, log):
    """Starts the app. On macOS it is made responsible for itself, as when
    opened from the Dock, so the WebKit services it starts count as its own
    (see app_helpers) and not as the terminal's that ran the bench."""
    if sys.platform != "darwin":
        return subprocess.Popen([bin], env=env(), stdin=subprocess.DEVNULL, stdout=log, stderr=log)
    lib = ctypes.CDLL("/usr/lib/libSystem.dylib", use_errno=True)
    attr, actions, pid = ctypes.c_void_p(), ctypes.c_void_p(), ctypes.c_int()
    lib.posix_spawnattr_init(ctypes.byref(attr))
    lib.responsibility_spawnattrs_setdisclaim(ctypes.byref(attr), 1)
    lib.posix_spawn_file_actions_init(ctypes.byref(actions))
    lib.posix_spawn_file_actions_addopen(ctypes.byref(actions), 0, b"/dev/null", os.O_RDONLY, 0)
    for fd in (1, 2):
        lib.posix_spawn_file_actions_adddup2(ctypes.byref(actions), log.fileno(), fd)
    strings = lambda items: (ctypes.c_char_p * (len(items) + 1))(*[i.encode() for i in items], None)
    argv, envp = strings([bin]), strings([f"{k}={v}" for k, v in (env() | APP_ENV).items()])
    rc = lib.posix_spawn(ctypes.byref(pid), bin.encode(), ctypes.byref(actions), ctypes.byref(attr), argv, envp)
    lib.posix_spawn_file_actions_destroy(ctypes.byref(actions))
    lib.posix_spawnattr_destroy(ctypes.byref(attr))
    if rc:
        sys.exit(f"bench: cannot start {bin}: {os.strerror(rc)}")
    return Launched(pid.value)


def app_helpers(app):
    """macOS: the processes the app is responsible for besides itself: its
    children and the WebKit services a browser pane starts. Programs in
    terminals belong to the core's holders, not the app, so they aren't here."""
    if sys.platform != "darwin":
        return []
    who = ctypes.CDLL("/usr/lib/libSystem.dylib").responsibility_get_pid_responsible_for_pid
    who.restype, who.argtypes = ctypes.c_int, [ctypes.c_int]
    pids = subprocess.run(["ps", "-axo", "pid="], capture_output=True, text=True).stdout.split()
    return [int(p) for p in pids if int(p) != app and who(int(p)) == app]


def end_terminals():
    """Every terminal of the bench's core: they outlive `server stop` (their
    holder keeps them), and runs piling up end in too many open files."""
    out = subprocess.run(["hc", "ls", "--json"], env=env(), capture_output=True, text=True).stdout
    for t in json.loads(out or "{}").get("terminals", []):
        subprocess.run(["hc", "kill", t["address"]], env=env(), capture_output=True)


def frames_since(offset):
    with open(f"{ROOT}/frames.jsonl") as f:
        lines = f.readlines()[offset:]
    rows = [json.loads(l) for l in lines if l.strip()]
    n = max(len(rows), 1)
    totals = {k: sum(r.get(k, 0) for r in rows) for k in ("window", "terminal", "grid", "rows", "window_ms", "frame_ms", "scripts", "script_ms", "materialize", "materialize_ms")}
    result = {k: round(v / n, 1) for k, v in totals.items()}
    result["render_to_paint_ms"] = round(totals["frame_ms"] / totals["window"], 3) if totals["window"] else None
    return result


def frame_lines():
    try:
        with open(f"{ROOT}/frames.jsonl") as f:
            return sum(1 for _ in f)
    except FileNotFoundError:
        return 0


# macOS: what the bundle's LSEnvironment gives the app and a bare binary lacks (scripts/package).
APP_ENV = {"MallocSpaceEfficient": "1"} | ({"MallocStackLogging": "1"} if os.environ.get("FLAME_MODE") == "mem" else {})
ONLY = None  # --only: measure this scenario alone (the others are still set up)


MODE = os.environ.get("FLAME_MODE", "numbers")  # numbers, cpu (xctrace) or mem (malloc stacks)
OUT = os.environ.get("FLAME_OUT", "")


def enter(bin):
    """A new space stays behind Home since the redesign, where panes don't draw: go in and fit them."""
    do(bin, "canvas.space", {"direction": "1"})
    time.sleep(3)
    fit(bin)


def fit(bin):
    # Fitting twice from the same camera goes back, so step away from it first.
    for command, args in (("arrange", {"layout": "tidy"}), ("zoom_in", None), ("fit_all", None)):
        do(bin, f"canvas.{command}", args)
        time.sleep(1)


def activate(pid):
    js = f"ObjC.import('AppKit'); $.NSRunningApplication.runningApplicationWithProcessIdentifier({pid}).activateWithOptions($.NSApplicationActivateAllWindows)"
    subprocess.run(["osascript", "-l", "JavaScript", "-e", js], capture_output=True)


def covered(pid):
    """The share of our window under the worst window above it; 1.0 when it is not on screen."""
    js = ("ObjC.import('CoreGraphics'); const w = ObjC.deepUnwrap(ObjC.castRefToObject($.CGWindowListCopyWindowInfo(1, 0))).filter(w => w.kCGWindowLayer == 0);"
          f"const i = w.findIndex(x => x.kCGWindowOwnerPID == {pid}); JSON.stringify(i < 0 ? null : [w[i].kCGWindowBounds, w.slice(0, i).map(x => x.kCGWindowBounds)])")
    d = json.loads(subprocess.run(["osascript", "-l", "JavaScript", "-e", js], capture_output=True, text=True).stdout or "null")
    if not d:
        return 1.0
    o, above = d
    def frac(a):
        w = max(0, min(o["X"] + o["Width"], a["X"] + a["Width"]) - max(o["X"], a["X"]))
        h = max(0, min(o["Y"] + o["Height"], a["Y"] + a["Height"]) - max(o["Y"], a["Y"]))
        return w * h / (o["Width"] * o["Height"])
    return round(max(map(frac, above), default=0.0), 2)


def capture(name, procs, app, seconds):
    """Profiles of one scenario, in place of its numbers."""
    pids = {"app": app, "core": procs["core"][0] if procs["core"] else None}
    pids |= {f"holder{i}": p for i, p in enumerate(procs["holder"])}
    pids = {k: v for k, v in pids.items() if v}
    if MODE == "cpu":
        # One recording at a time: two Time Profiler sessions at once lose samples. The core and
        # holder only where terminals stream; elsewhere their counters show next to nothing.
        whos = ["app", "core", "holder0"] if name in ("memory-scene", "spinners+stream") else ["app"]
        for who in (w for w in whos if w in pids):
            trace = f"{ROOT}/{name}.{who}.trace"
            subprocess.run(["xcrun", "xctrace", "record", "--template", "Time Profiler", "--attach", str(pids[who]), "--time-limit", f"{seconds}s",
                            "--no-prompt", "--output", trace], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=seconds + 90)
            if os.path.exists(trace):
                with open(f"{OUT}/{name}.{who}.xml", "w") as f:
                    subprocess.run(["xcrun", "xctrace", "export", "--input", trace, "--xpath",
                                    '/trace-toc/run[@number="1"]/data/table[@schema="time-profile"]'], stdout=f, stderr=subprocess.DEVNULL)
    if MODE == "mem":
        pids |= {f"helper{i}": p for i, p in enumerate(p for p in app_helpers(app) if p not in pids.values())}
        for who, pid in pids.items():
            comm = os.path.basename(subprocess.run(["ps", "-o", "comm=", "-p", str(pid)], capture_output=True, text=True).stdout.strip())
            tools = [("footprint", ["footprint", str(pid)])]
            if who == "app":
                tools += [("vmmap", ["vmmap", "-summary", str(pid)]), ("heap", ["heap", str(pid)]), ("malloc", ["malloc_history", str(pid), "-callTree"])]
            for tool, cmd in tools:
                with open(f"{OUT}/{name}.{who}.{tool}.txt", "w") as f:
                    f.write(f"comm: {comm}\n")
                    f.flush()
                    subprocess.run(cmd, stdout=f, stderr=subprocess.DEVNULL, timeout=240)


def measure(name, app, seconds, sample):
    if ONLY and name != ONLY:
        return {"scenario": name, "skipped": True}
    core, holders = core_pids()
    procs = {"app": [app], "core": [core] if core else [], "holder": holders}
    activate(app)
    time.sleep(3)  # let the scenario settle
    every = [p for ps in procs.values() for p in ps]
    if MODE != "numbers":
        offset = frame_lines()
        capture(name, procs, app, seconds)
        row = {"scenario": name, "mode": MODE, "covered": covered(app)} | frames_since(offset)
        print(f"{name}: captured, covered {row['covered']}, frame log {row['window']}", flush=True)
        return row
    cover = covered(app)
    before = {k: [cpu_seconds(p) or 0 for p in ps] for k, ps in procs.items()}
    ru_before = [rusage(p) for p in every]
    row = {"scenario": name, "window_start": window_state(app)}
    start, offset = time.monotonic(), frame_lines()
    # Total footprint once a second (app, its helpers, core, holders): memory moves
    # with every frame, so the mean of the window compares runs better than one reading.
    totals = []
    while time.monotonic() - start < seconds:
        time.sleep(min(1.0, max(0.0, seconds - (time.monotonic() - start))))
        pids = set(every) | set(app_helpers(app))
        totals.append(sum(r["footprint"] for r in map(rusage, pids) if r) / 2**20)
    took = time.monotonic() - start
    after = {k: [cpu_seconds(p) or 0 for p in ps] for k, ps in procs.items()}
    ru_after = [rusage(p) for p in every]
    row["window_end"] = window_state(app)
    row["covered"] = max(cover, covered(app))
    for k in procs:
        row[k + "_cpu"] = round(100 * (sum(after[k]) - sum(before[k])) / took, 1)
    if all(ru_before) and all(ru_after):
        d = lambda key: sum(a[key] - b[key] for a, b in zip(ru_after, ru_before)) / took
        row["minstr"] = round(d("instructions") / 1e6, 1)  # million instructions/s, all three
        row["mw"] = round(d("energy_nj") / 1e6, 1)  # mJ/s = mW
        row["wakeups"] = round(d("wakeups"), 1)
        # The app alone: time in its own code, and in the kernel on its behalf
        # (the GPU driver, the window server), which a `sample` profile doesn't show.
        app_ru = (ru_before[0], ru_after[0])
        row["app_minstr"] = round((app_ru[1]["instructions"] - app_ru[0]["instructions"]) / took / 1e6, 2)
        row["load"] = [round(x, 1) for x in os.getloadavg()]
        row["locked"] = "CGSSessionScreenIsLocked" in subprocess.run(["ioreg", "-n", "Root", "-d1"], capture_output=True, text=True).stdout
        js = ("ObjC.import('CoreGraphics'); ObjC.deepUnwrap(ObjC.castRefToObject($.CGWindowListCopyWindowInfo(1, 0)))"
              f".filter(w => w.kCGWindowOwnerPID == {app} && w.kCGWindowLayer == 0).map(w => w.kCGWindowBounds.Width + 'x' + w.kCGWindowBounds.Height).join(' ')")
        row["window_points"] = subprocess.run(["osascript", "-l", "JavaScript", "-e", js], capture_output=True, text=True).stdout.strip()
        row["app_user_ms"] = round((app_ru[1]["user_ns"] - app_ru[0]["user_ns"]) / took / 1e6, 1)
        row["app_system_ms"] = round((app_ru[1]["system_ns"] - app_ru[0]["system_ns"]) / took / 1e6, 1)
        # Memory at the end of the run, in MB: the app, its core plus holders, and the app's peak.
        mb = lambda b: round(b / 2**20)
        row["app_footprint_mb"] = mb(ru_after[0]["footprint"])
        row["app_peak_mb"] = mb(ru_after[0]["peak_footprint"])
        row["app_dirty_mb"] = dirty_mb(app)
        row["core_footprint_mb"] = mb(sum(r["footprint"] for r in ru_after[1:]))
        helper_pids = [p for p in app_helpers(app) if p not in every]  # the core is counted below
        helpers = [r for r in map(rusage, helper_pids) if r]
        comm = lambda p: os.path.basename(subprocess.run(["ps", "-o", "comm=", "-p", str(p)], capture_output=True, text=True).stdout.strip())
        row["helper_mb"] = {f"{comm(p)} {p}": mb(r["footprint"]) for p, r in zip(helper_pids, map(rusage, helper_pids)) if r}
        row["helpers"] = len(helpers)
        row["helpers_footprint_mb"] = mb(sum(r["footprint"] for r in helpers))
        # Everything Canopy itself holds: app, its helpers, core and holders.
        row["total_footprint_mb"] = row["app_footprint_mb"] + row["helpers_footprint_mb"] + row["core_footprint_mb"]
        row["total_mean_mb"] = round(sum(totals) / len(totals)) if totals else None
        row["total_max_mb"] = round(max(totals)) if totals else None
    row.update(frames_since(offset))
    if "app_minstr" in row and row["window"] >= 5:
        row["minstr_per_frame"] = round(row["app_minstr"] / row["window"], 2)
    row["app_mb"] = rss_mb(app)
    if sys.platform == "darwin":  # CPU per thread (ps -M), to see which thread costs
        out = subprocess.run(["ps", "-M", "-p", str(app)], capture_output=True, text=True).stdout
        with open(f"{ROOT}/threads-{name}.txt", "w") as f:
            f.write(out)
    if sample and shutil.which("sample"):
        subprocess.run(["sample", str(app), "8", "-file", f"{ROOT}/sample-{name}.txt"], capture_output=True)
    if "minstr" in row:
        print(f"{name:16} {row['minstr']:7.1f} Minstr/s {row['mw']:6.1f} mW {row['wakeups']:6.1f} wakeups/s  (app+core+holder)  "
              f"app: user {row['app_user_ms']} ms/s, kernel {row['app_system_ms']} ms/s", flush=True)
        print(f"{name:16} memory: total {row['total_footprint_mb']} MB (window mean {row['total_mean_mb']}, max {row['total_max_mb']}) = app {row['app_footprint_mb']} MB (peak {row['app_peak_mb']}, dirty {row['app_dirty_mb']}) "
              f"+ {row['helpers']} helpers {row['helpers_footprint_mb']} MB + core+{len(holders)} holders {row['core_footprint_mb']} MB", flush=True)
    print(f"{name:16} window {row['window_end']} render-to-paint elapsed {row['render_to_paint_ms']} ms/draw", flush=True)
    print(f"{name:16} app {row['app_cpu']:5.1f}%  core {row['core_cpu']:5.1f}%  holder {row['holder_cpu']:5.1f}%  "
          f"draws/s window {row['window']:5.1f} terminal {row['terminal']:5.1f} grid {row['grid']:5.1f} rows {row['rows']:6.1f}  "
          f"render {row['window_ms']:5.1f} frame {row['frame_ms']:5.1f} ms/s  "
          f"mods: js {row['scripts']:4.1f}/s {row['script_ms']:5.1f} ms/s, native {row['materialize']:4.1f}/s {row['materialize_ms']:5.1f} ms/s  "
          f"{row['app_mb']} MB",
          flush=True)
    return row


def reply_ms(name):
    """How long the window takes to answer: 100 `status` requests, 50 ms apart. The
    main thread answers them between frames, so it's also what a key press waits."""
    took = []
    for _ in range(100):
        time.sleep(0.05)
        with socket.socket(socket.AF_UNIX) as s:
            start = time.monotonic()
            s.connect(f"{ROOT}/home/canopy.sock")
            s.sendall(b'{"status": true}\n')
            while not s.recv(65536).endswith(b"\n"):
                pass
            took.append((time.monotonic() - start) * 1000)
    took.sort()
    print(f"{name:16} reply: median {took[50]:.1f} ms, 95th {took[95]:.1f} ms, worst {took[-1]:.1f} ms", flush=True)
    return {"reply_ms": round(took[50], 1), "reply_p95_ms": round(took[95], 1), "reply_max_ms": round(took[-1], 1)}


# Ten panes on the canvas (five terminals with a static screenful, five files)
# while the camera zooms and pans. Public commands only: space.new, tab.new,
# canvas.pane_new, canvas.arrange, canvas.fit_all, canvas.zoom_in, canvas.zoom_out,
# pane.focus (brings a file pane into view: the pan) and canvas.pane_shot (check).
STILL = "import time\nfor i in range(40): print(f'\\033[3{i % 7 + 1}m{i:3}\\033[0m the agent read the diff, ran the tests and wrote a careful patch')\ntime.sleep(1e6)"


def pan(bin, app, seconds, sample):
    import threading
    still = [sys.executable, "-u", "-c", STILL]
    do(bin, "space.new", {"name": "bench", "folder": ROOT, "argv": still})
    for i in range(4):
        do(bin, "tab.new", {"name": f"still{i}", "argv": still})
    files = []
    for i in range(5):
        with open(f"{ROOT}/file{i}.py", "w") as f:
            f.write("".join(f"def step_{n}(value):  # file {i}\n    return value + {n}\n" for n in range(60)))
        files.append(do(bin, "canvas.pane_new", {"kind": "file", "path": f"{ROOT}/file{i}.py", "place": "canvas"})["pane"])
    time.sleep(1)
    enter(bin)

    def on_screen(pane):
        # The size of what is visible of the pane (the shot is cropped to it), None when off screen.
        path = f"{ROOT}/shot-{pane}.png"
        if os.path.exists(path):
            os.remove(path)
        if subprocess.run([bin, "do", "canvas.pane_shot", json.dumps({"pane": pane, "path": path})], env=env(), capture_output=True).returncode:
            return None
        head = open(path, "rb").read(24)
        return int.from_bytes(head[16:20], "big"), int.from_bytes(head[20:24], "big")

    for _ in range(8):
        do(bin, "canvas.zoom_in")
        time.sleep(0.3)
    seen = []
    for pane in (files[0], files[4]):
        do(bin, "pane.focus", {"pane": pane})
        time.sleep(1)
        seen.append([on_screen(files[0]), on_screen(files[4])])
    do(bin, "canvas.fit_all")
    time.sleep(1)
    moved = seen[0] != seen[1]
    print(f"pan check: visible size of files 0 and 4 after focusing each: {seen}, camera moved: {moved}", flush=True)

    # One 10 s cycle of 40 steps, so a 10 s window always holds one whole cycle.
    steps = ([("canvas.zoom_in", None)] * 8 + [("pane.focus", {"pane": files[i]}) for i in (0, 4, 1, 3, 2) * 4]
             + [("canvas.zoom_out", None)] * 8 + [("canvas.fit_all", None), None, None, None])
    stop, failed = threading.Event(), []

    def drive():
        start, n = time.monotonic(), 0
        while not stop.wait(max(0, start + n * 0.25 - time.monotonic())):
            step = steps[n % len(steps)]
            n += 1
            if step:
                try:
                    do(bin, *step)
                except SystemExit as e:
                    failed.append(str(e))
                    return

    driver = threading.Thread(target=drive)
    driver.start()
    try:
        row = measure("pan-zoom-ten-panes", app, seconds, sample)
    finally:
        stop.set()
        driver.join()
    if failed:
        sys.exit(failed[0])
    row["camera_moved"] = moved
    return row


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--bin", default=os.path.join(HERE, "..", "target", "release", "canopy.exe" if sys.platform == "win32" else "canopy"))
    ap.add_argument("--seconds", type=int, default=20)
    ap.add_argument("--sample", action="store_true")
    ap.add_argument("--zoom", type=float, default=1.0)
    ap.add_argument("--set", choices=["all", "spinners", "titles", "panes", "agents", "memory", "memory-long", "pan"], default="all",
                    help="spinners: many spaces of idle agents, one agent working on screen; "
                    "titles: eight agents whose titles spin after a prefix; "
                    "panes: ten shells on the canvas, one of them a plain spinner; "
                    "agents: twelve agents on the canvas, all idle, one working in silence, all working; "
                    "memory: the fixed memory scene (four shells, an agent, a note, a file, a PDF), then a browser pane; "
                    "memory-long: a day of use in short: a still window, zooming, full histories, then everything closed")
    ap.add_argument("--bare", action="store_true", help="macOS: start the app without its bundle's environment")
    ap.add_argument("--only", help="measure only this scenario, e.g. spinners+stream")
    a = ap.parse_args()
    if a.seconds <= 0:
        ap.error("--seconds must be positive")
    global ONLY, ROOT, SESSION
    if a.bare:
        APP_ENV.clear()
    ONLY = a.only
    bin = os.path.abspath(a.bin)

    ROOT = tempfile.mkdtemp(prefix="canopy-bench-", dir=None if sys.platform == "win32" else "/var/tmp")
    SESSION = "hb" + os.path.basename(ROOT)[-6:]
    print(f"bench: {ROOT}", flush=True)
    with open(f"{ROOT}/run.json", "w") as f:
        json.dump(dict(vars(a), bin=bin, python=sys.executable, platform=sys.platform, session=SESSION, display=display()), f, indent=1)
    os.makedirs(f"{ROOT}/home")
    with open(f"{ROOT}/home/shared.json", "w") as f:
        json.dump({"frame.welcomed": True}, f)
    with open(f"{ROOT}/home/config.toml", "w") as f:
        f.write(f"[app]\nzoom = {a.zoom}\n")
    # A home whose last session ended cleanly, as on most starts: the browser store
    # holds nothing to remove (a first start removes it once).
    open(f"{ROOT}/home/browser-store-clean", "w").close()
    with open(f"{ROOT}/agent.py", "w") as f:
        f.write(AGENT)
    with open(f"{ROOT}/reports.py", "w") as f:
        f.write(REPORTS)
    with open(f"{ROOT}/tui.py", "w") as f:
        f.write(TUI)
    agent = [sys.executable, "-u", f"{ROOT}/agent.py"]
    tui = [sys.executable, "-u", f"{ROOT}/tui.py"]
    reports = lambda state: [sys.executable, "-u", f"{ROOT}/reports.py", state]

    log = open(f"{ROOT}/app.log", "w")
    app = awake = None
    rows = []
    try:
        core = subprocess.run(["hc", "server", "start"], env=env(), capture_output=True, text=True)
        if core.returncode:
            sys.exit(f"bench: core startup failed: {core.stdout}{core.stderr}")
        app = launch(bin, log)
        print(f"app pid: {app.pid}", flush=True)
        if shutil.which("caffeinate"):  # the display must stay on, or nothing is drawn
            awake = subprocess.Popen(["caffeinate", "-d", "-w", str(app.pid)])
        deadline = time.monotonic() + 20
        while time.monotonic() < deadline:
            try:
                if subprocess.run([bin, "status"], env=env(), capture_output=True, timeout=2).returncode == 0:
                    break
            except subprocess.TimeoutExpired:
                pass
            time.sleep(0.2)
        else:
            sys.exit("bench: the app didn't come up; see " + ROOT + "/app.log")
        if sys.platform == "darwin":  # launched on its own, it opens behind the active app and isn't drawn
            js = f"ObjC.import('AppKit'); $.NSRunningApplication.runningApplicationWithProcessIdentifier({app.pid}).activateWithOptions($.NSApplicationActivateAllWindows)"
            subprocess.run(["osascript", "-l", "JavaScript", "-e", js], capture_output=True)

        if a.set == "spinners":
            for i in range(10):
                do(bin, "space.new", {"name": f"idle{i}", "folder": ROOT, "argv": reports("idle")})
                do(bin, "tab.new", {"argv": reports("idle")})
            do(bin, "space.new", {"name": "bench", "folder": ROOT, "argv": reports("idle")})
            rows.append(measure("all-idle", app.pid, a.seconds, a.sample))
            do(bin, "canvas.space", {"direction": "11"})  # the bench space, so its agents are on screen
            time.sleep(3)
            do(bin, "tab.new", {"name": "quiet", "argv": reports("quiet")})
            fit(bin)
            rows.append(measure("spinners", app.pid, a.seconds, a.sample))
            do(bin, "tab.new", {"name": "tui", "argv": tui})
            fit(bin)
            rows.append(measure("spinners+tui", app.pid, a.seconds, a.sample))
            do(bin, "tab.new", {"name": "stream", "argv": agent})
            fit(bin)
            rows.append(measure("spinners+stream", app.pid, a.seconds, a.sample))
            do(bin, "tab.new", {"name": "title", "argv": reports("title")})
            fit(bin)
            rows.append(measure("spinners+title", app.pid, a.seconds, a.sample))
            return
        if a.set == "panes":
            do(bin, "space.new", {"name": "bench", "folder": ROOT})
            for _ in range(9):
                do(bin, "tab.new", {})
            # The window starts at Home, where a space's panes don't draw: go into the space,
            # as the agents set does.
            do(bin, "canvas.space", {"direction": "1"})
            time.sleep(3)
            fit(bin)
            rows.append(measure("ten-idle-shells", app.pid, a.seconds, a.sample))
            do(bin, "tab.new", {"name": "spin", "argv": [sys.executable, "-u", "-c", SPINNER]})
            time.sleep(1)
            fit(bin)
            if os.environ.get("BENCH_DEBUG"):
                time.sleep(2)
                listed = do(bin, "canvas.pane_list", {"lines": 1})
                print(json.dumps(listed)[:3000], flush=True)
                for pane in ("t1", "t10"):
                    out = subprocess.run([bin, "do", "canvas.pane_shot", json.dumps({"pane": pane, "path": f"{ROOT}/{pane}.png"})], env=env(), capture_output=True, text=True)
                    print(pane, out.returncode, out.stdout, out.stderr, flush=True)
            rows.append(measure("ten-shells-one-spinner", app.pid, a.seconds, a.sample))
            return
        if a.set == "pan":
            rows.append(pan(bin, app.pid, a.seconds, a.sample))
            return
        if a.set == "agents":
            def mode(value, only=range(12)):
                for i in only:
                    with open(f"{ROOT}/mode{i}", "w") as f:
                        f.write(value)
            with open(f"{ROOT}/crew.py", "w") as f:
                f.write(CREW)
            mode("idle")
            crew = lambda i: {"name": f"agent{i}", "argv": [sys.executable, "-u", f"{ROOT}/crew.py", f"{ROOT}/mode{i}"]}
            do(bin, "space.new", crew(0) | {"folder": ROOT})
            for i in range(1, 12):
                do(bin, "tab.new", crew(i))
            do(bin, "canvas.space", {"direction": "1"})
            time.sleep(3)  # every agent is on the canvas, and the camera at rest
            # Fitting twice from the same camera goes back, so step away from it first.
            for command, args in (("arrange", {"layout": "tidy"}), ("zoom_in", None), ("fit_all", None)):
                do(bin, f"canvas.{command}", args)
                time.sleep(1)
            for pane in ("t1", "t12"):  # fails when it's off screen: every run must draw all twelve
                do(bin, "canvas.pane_shot", {"pane": pane, "path": f"{ROOT}/{pane}.png"})
            for name, value, only in (("twelve-idle", "idle", ()), ("one-quiet", "quiet", (0,)), ("twelve-working", "working", range(12))):
                mode(value, only)
                rows.append(measure(name, app.pid, a.seconds, a.sample) | reply_ms(name))
            return
        if a.set == "memory":
            # The fixed scene of docs/canopy/benchmarks.md plus an agent's
            # scrollback and a note; then one browser pane, whose WebKit
            # services count as the app's helpers.
            do(bin, "space.new", {"name": "bench", "folder": ROOT})
            rows.append(measure("memory-launch", app.pid, a.seconds, a.sample))
            for _ in range(3):
                do(bin, "tab.new", {})
            do(bin, "tab.new", {"name": "agent", "argv": agent})
            write_pdf(f"{ROOT}/doc.pdf", 30)
            for args in ({"kind": "mod:note"}, {"kind": "file", "path": f"{HERE}/bench_compare.py"}, {"kind": "file", "path": f"{ROOT}/doc.pdf"}):
                do(bin, "canvas.pane_new", args)
            rows.append(measure("memory-scene-home", app.pid, a.seconds, a.sample))
            enter(bin)
            rows.append(measure("memory-scene", app.pid, a.seconds, a.sample))
            with open(f"{ROOT}/page.html", "w") as f:
                f.write("<!doctype html><title>bench</title><h1>bench</h1><p>A local page.</p>")
            do(bin, "canvas.pane_new", {"kind": "browser", "url": f"{ROOT}/page.html"})
            rows.append(measure("memory-browser", app.pid, a.seconds, a.sample))
            return
        if a.set == "memory-long":
            do(bin, "space.new", {"name": "bench", "folder": ROOT})
            write_pdf(f"{ROOT}/doc.pdf", 30)
            panes = [do(bin, "canvas.pane_new", args)["pane"] for args in (
                {"kind": "mod:note"}, {"kind": "file", "path": f"{HERE}/bench_compare.py"}, {"kind": "file", "path": f"{ROOT}/doc.pdf"})]
            for _ in range(3):
                do(bin, "tab.new", {})
            enter(bin)
            time.sleep(5)
            rows.append(measure("memory-still", app.pid, a.seconds, a.sample))
            for _ in range(6):
                for step in ["zoom_in"] * 6 + ["zoom_out"] * 9 + ["fit_all"]:
                    do(bin, f"canvas.{step}")
                    time.sleep(0.15)
            rows.append(measure("memory-zoomed", app.pid, a.seconds, a.sample))
            opened = [do(bin, "tab.new", {"name": f"history{i}", "argv": [sys.executable, "-u", "-c", HISTORY]})["terminal"] for i in range(8)]
            time.sleep(12)  # print it all, then settle
            rows.append(measure("memory-history", app.pid, a.seconds, a.sample))
            for terminal in opened:
                subprocess.run(["hc", "kill", terminal], env=env(), capture_output=True)
            for pane in panes:
                do(bin, "canvas.close", {"pane": pane, "confirmed": True})
            time.sleep(3)
            rows.append(measure("memory-closed", app.pid, a.seconds, a.sample))
            return
        if a.set == "titles":
            do(bin, "space.new", {"name": "bench", "folder": ROOT, "argv": reports("prefixed")})
            for i in range(7):
                do(bin, "tab.new", {"name": f"title{i}", "argv": reports("prefixed")})
            rows.append(measure("eight-prefixed-titles", app.pid, a.seconds, a.sample))
            return
        do(bin, "space.new", {"name": "bench", "folder": ROOT})
        rows.append(measure("idle-shell", app.pid, a.seconds, a.sample))
        for layout in ("terminals", "main"):
            do(bin, "layout.switch", {"name": layout})
            rows.append(measure(f"idle-{layout}", app.pid, a.seconds, a.sample))
        do(bin, "tab.new", {"name": "agent", "argv": agent})
        rows.append(measure("agent", app.pid, a.seconds, a.sample))
        do(bin, "tab.new", {"name": "tui", "argv": tui})
        rows.append(measure("tui", app.pid, a.seconds, a.sample))
        do(bin, "tab.new", {"name": "four", "argv": agent})
        do(bin, "pane.split", {"direction": "right", "argv": tui})
        do(bin, "pane.split", {"direction": "down", "argv": agent})
        do(bin, "pane.split", {"direction": "down"})
        rows.append(measure("four-panes", app.pid, a.seconds, a.sample))
        # Busy terminals elsewhere, an idle shell on screen.
        do(bin, "tab.select", {"index": 1})
        rows.append(measure("idle-busy-bg", app.pid, a.seconds, a.sample))
        # Ten agents streaming (seven more), one of them on screen.
        for i in range(7):
            do(bin, "tab.new", {"name": f"ten{i}", "argv": agent})
        rows.append(measure("ten-agents", app.pid, a.seconds, a.sample))
    finally:
        with open(f"{ROOT}/results.json", "w") as f:
            json.dump(rows, f, indent=1)
        if app and app.poll() is None:
            app.terminate()
            try:
                app.wait(timeout=10)
            except subprocess.TimeoutExpired:
                app.kill()
                app.wait()
        log.close()
        if awake:
            awake.terminate()
            awake.wait()
        end_terminals()
        subprocess.run(["hc", "server", "stop"], env=env(), capture_output=True)
        print(f"results: {ROOT}/results.json", flush=True)


if __name__ == "__main__":
    main()
