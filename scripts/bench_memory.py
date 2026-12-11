#!/usr/bin/env python3
"""Benchmark physical footprint of a visible macOS Canopy release and its helpers.

The normal desktop session must stay awake, with the isolated window visible.
Each launch has a temporary HOME, app home and core socket. The output directory
holds per-process samples, scene state, and optional footprint/vmmap reports.
"""
import argparse
import ctypes as C
import json
import os
import plistlib
from pathlib import Path
import shutil
import signal
import socket
import statistics
import subprocess
import sys
import tempfile
import time

from bench import rusage

LIB = C.CDLL("/usr/lib/libproc.dylib", use_errno=True) if sys.platform == "darwin" else None
MIB = 2**20
ALL_PIDS = 1
CHILDREN_OF = 6
RESOURCE_COALITION = 20


def footprint(pid):
    usage = rusage(pid)
    if usage is None:
        raise OSError(f"cannot measure physical footprint of PID {pid}")
    return {"pid": pid, "footprint": usage["footprint"], "peak": usage["peak_footprint"]}


def pids(mode, parent=0):
    values = (C.c_int * 16384)()
    size = LIB.proc_listpids(mode, parent, C.byref(values), C.sizeof(values))
    if size < 0 or size >= C.sizeof(values) or (mode == ALL_PIDS and size == 0):
        raise OSError(C.get_errno(), "proc_listpids")
    return set(values[:size // C.sizeof(C.c_int)]) - {0}


def descendants(pid):
    children = pids(CHILDREN_OF, pid)
    return children.union(*(descendants(child) for child in children))


def name(pid):
    data = C.create_string_buffer(1024)
    LIB.proc_name(pid, data, len(data))
    return data.value.decode("utf-8", "replace")


def coalition(pid):
    data = (C.c_uint64 * 5)()
    if LIB.proc_pidinfo(pid, RESOURCE_COALITION, C.c_uint64(0), data, C.sizeof(data)) == C.sizeof(data):
        return data[0]


def write_pdf(path):
    objects = [
        b"<< /Type /Catalog /Pages 2 0 R >>",
        b"<< /Type /Pages /Count 30 /Kids [" + b" ".join(f"{n} 0 R".encode() for n in range(5, 35)) + b"] >>",
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
    ]
    stream = b"BT /F1 22 Tf 72 700 Td (Canopy memory benchmark) Tj ET"
    objects.append(b"<< /Length %d >>\nstream\n%s\nendstream" % (len(stream), stream))
    objects.extend([b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents 4 0 R >>"] * 30)
    data = bytearray(b"%PDF-1.4\n")
    offsets = []
    for number, value in enumerate(objects, 1):
        offsets.append(len(data))
        data.extend(b"%d 0 obj\n%s\nendobj\n" % (number, value))
    index = len(data)
    data.extend(b"xref\n0 %d\n0000000000 65535 f \n" % (len(offsets) + 1))
    data.extend(b"".join(b"%010d 00000 n \n" % offset for offset in offsets))
    data.extend(b"trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n" % (len(offsets) + 1, index))
    path.write_bytes(data)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("binary", type=Path)
    cli.add_argument("--settle", type=int, default=60)
    cli.add_argument("--samples", type=int, default=10)
    cli.add_argument("--browser", action="store_true")
    cli.add_argument("--diagnostics", action="store_true")
    cli.add_argument("--pinned-pdf", action="store_true",
                     help="pin the PDF and capture its pane once before sampling")
    args = cli.parse_args()
    if LIB is None:
        cli.error("this benchmark requires macOS")
    if args.settle < 0 or args.samples < 1:
        cli.error("--settle must be nonnegative and --samples must be positive")
    binary = args.binary.resolve()
    if not binary.is_file() or not os.access(binary, os.X_OK):
        cli.error("binary must be an executable Canopy release build")
    hc = shutil.which("hc")
    if hc is None:
        cli.error("hc is required")
    root = Path(tempfile.mkdtemp(prefix="canopy-mem-", dir="/tmp"))
    print(root, flush=True)
    home = root / "home"
    work = root / "project"
    for directory in (home, work, root / "user", root / "config", root / "state", root / "tmp"):
        directory.mkdir()
    env = {key: os.environ[key] for key in ("PATH", "USER", "LOGNAME", "LANG", "SHELL") if key in os.environ}
    env.update(HOME=str(root/"user"), CANOPY_HOME=str(home), HERDR_APP_HOME=str(home),
               XDG_CONFIG_HOME=str(root/"config"), XDG_STATE_HOME=str(root/"state"),
               TMPDIR=str(root/"tmp"), CANOPY_SKILL_HOME=str(root/"user"),
               CANOPY_NO_SOUND="1", HC_SESSION=root.name, HC_SOCKET=str(root/"c.sock"))
    (home/"shared.json").write_text('{"frame.welcomed":true,"layout":"main"}')
    (home/"config.toml").write_text("[app]\nzoom = 1.0\n")
    (home/"window.json").write_text('{"state":"windowed","bounds":[0,0,1280,820]}')
    (work/"README.md").write_text("# Canopy memory benchmark\n\n" + ("A fixed sample document for a file pane.\n" * 150))
    (work/"page.html").write_text("<!doctype html><meta charset=utf-8><title>Canopy benchmark page</title><p>A fixed local browser page.</p>")
    write_pdf(work/"document.pdf")
    # Launch Services gives each temporary app bundle a separate resource
    # coalition, including WebKit and other XPC helpers started by macOS.
    bundle = root.resolve()/"Canopy Benchmark.app"
    executable = bundle/"Contents"/"MacOS"/"canopy"
    executable.parent.mkdir(parents=True)
    shutil.copy2(binary, executable)
    (bundle/"Contents"/"Info.plist").write_bytes(plistlib.dumps({
        "CFBundlePackageType": "APPL", "CFBundleExecutable": executable.name,
        "CFBundleIdentifier": "dev.canopy.memory-bench." + root.name.replace("_", "-"),
        "CFBundleName": "Canopy Benchmark", "CFBundleVersion": "1",
        "NSHighResolutionCapable": True,
    }))
    subprocess.run(["codesign", "--force", "--sign", "-", bundle], timeout=15, check=True)
    log = root/"app.log"
    log.touch()

    def process_path(pid):
        path = C.create_string_buffer(4096)
        LIB.proc_pidpath(pid, path, len(path))
        return path.value

    def app_process():
        return next((pid for pid in pids(ALL_PIDS) if process_path(pid) == os.fsencode(executable)), None)

    def core_run(*command, check=True):
        return subprocess.run([hc, *command], env=env, cwd=work, capture_output=True, text=True, timeout=15, check=check)

    def control(**request):
        with socket.socket(socket.AF_UNIX) as conn:
            conn.settimeout(35)
            conn.connect(str(home/"canopy.sock"))
            conn.sendall(json.dumps(request).encode() + b"\n")
            with conn.makefile("rb") as response:
                result = json.loads(response.readline())
        if isinstance(result, dict) and "error" in result:
            raise RuntimeError(f"{request}: {result}")
        return result

    def do(command, **params):
        return control(do=command, args=params)

    rows = {}
    report = {
        "binary": str(binary),
        "settle_seconds": args.settle,
        "samples_per_scene": args.samples,
        "window_points": [1280, 820],
        "pinned_pdf": args.pinned_pdf,
        "os": subprocess.check_output(["sw_vers"], text=True).strip(),
        "core_version": subprocess.check_output([hc, "--version"], text=True).strip(),
        "scenes": rows,
    }

    def measure(scene):
        state = control(status=True)
        if state["errors"]:
            raise RuntimeError(state["errors"])
        (root/f"{scene}-state.json").write_text(json.dumps(control(ls=True), indent=2))
        time.sleep(args.settle)
        core = json.loads(core_run("server", "status", "--json").stdout)
        core_pid = core["pid"]
        holders = {h["pid"] for h in core["holders"]}
        samples = []
        for _ in range(args.samples):
            owned = {app_pid: "app", core_pid: "core"} | dict.fromkeys(holders, "holder")
            owned |= dict.fromkeys(descendants(app_pid) - owned.keys(), "app_helper")
            owned |= dict.fromkeys(descendants(core_pid).union(*(descendants(h) for h in holders)) - owned.keys(), "workload")
            for pid in pids(ALL_PIDS) - owned.keys():
                if coalition(pid) == app_coalition:
                    owned[pid] = "app_helper"
            readings = [{"name": name(pid), "role": role, **footprint(pid)} for pid, role in owned.items()]
            samples.append(readings)
            time.sleep(1)
        totals = [sum(v["footprint"] for v in sample if v["role"] != "workload") for sample in samples]
        row = {"median": statistics.median(totals), "min": min(totals), "max": max(totals), "samples": samples}
        rows[scene] = row
        print(f"{scene}: {row['median']/MIB:.2f} MiB median, {row['min']/MIB:.2f}-{row['max']/MIB:.2f} MiB range", flush=True)
        if args.diagnostics:
            for tool in (["vmmap", "-summary", str(app_pid)], ["footprint", "-f", "bytes", str(app_pid)]):
                with (root/f"{scene}-{tool[0]}.txt").open("w") as out:
                    try:
                        subprocess.run(tool, stdout=out, stderr=out, timeout=10, check=False)
                    except subprocess.TimeoutExpired:
                        out.write("Diagnostic timed out. The footprint samples are above.\n")

    core_started = app_started = False
    try:
        core_run("server", "start")
        core_started = True
        assignments = [part for key, value in env.items() for part in ("--env", f"{key}={value}")]
        subprocess.run(
            ["open", "-n", "-a", bundle, "--stdout", log, "--stderr", log, *assignments],
            timeout=15, check=True,
        )
        app_started = True
        until = time.monotonic() + 90
        while True:
            try:
                control(status=True)
                control(**{"raise": True})
                break
            except (OSError, ValueError, RuntimeError):
                if time.monotonic() >= until:
                    raise
                time.sleep(0.15)
        app_pid = app_process()
        app_coalition = coalition(app_pid) if app_pid else None
        if app_coalition is None or app_coalition == coalition(os.getpid()):
            raise RuntimeError("could not verify an isolated app process coalition")
        time.sleep(3)
        shell = ["/bin/sh", "-i"]
        do("space.new", name="benchmark", folder=str(work), argv=shell)
        space = next(space for space in control(ls=True)["spaces"] if space["name"] == "benchmark")
        do("canvas.space", direction=space["id"])
        measure("one-shell")
        do("tab.new", argv=shell)
        do("canvas.pane_new", kind="file", path=str(work/"README.md"), place="canvas")
        pdf = do("canvas.pane_new", kind="file", path=str(work/"document.pdf"),
                 place="pinned" if args.pinned_pdf else "canvas")
        for _ in range(2):
            do("tab.new", argv=shell)
        do("canvas.fit_all")
        if args.pinned_pdf:
            do("pane.focus", pane=pdf["pane"])
            do("canvas.zoom_out")
            time.sleep(1)
            do("canvas.zoom_in")
            time.sleep(4)
            do("canvas.pane_shot", pane=pdf["pane"], path=str(root/"pdf.png"))
            # The fixture is mostly white. An empty canvas or a placeholder is dark.
            swatch = root/"pdf-swatch.bmp"
            subprocess.run(
                ["sips", "-s", "format", "bmp", "-z", "1", "1", root/"pdf.png", "--out", swatch],
                capture_output=True, timeout=10, check=True,
            )
            if min(swatch.read_bytes()[-4:-1]) < 128:
                raise RuntimeError("the pinned PDF was not drawn in its screenshot")
        measure("four-shells-file-pdf")
        if args.browser:
            reply = do("canvas.pane_new", kind="browser", url=(work/"page.html").as_uri(), place="canvas")
            assert reply["title"] == "Canopy benchmark page", reply
            do("canvas.fit_all")
            measure("four-shells-file-pdf-browser")
    finally:
        (root/"report.json").write_text(json.dumps(report, indent=2))
        try:
            if app_started:
                pid = app_process()
                if pid is not None:
                    os.kill(pid, signal.SIGTERM)
                    until = time.monotonic() + 5
                    while process_path(pid) == os.fsencode(executable) and time.monotonic() < until:
                        time.sleep(0.05)
                    if process_path(pid) == os.fsencode(executable):
                        os.kill(pid, signal.SIGKILL)
        finally:
            if core_started:
                try:
                    stdout = core_run("ls", "--json").stdout
                    for terminal in json.loads(stdout).get("terminals", []):
                        core_run("kill", terminal["address"], check=False)
                finally:
                    core_run("server", "stop")


if __name__ == "__main__":
    main()
