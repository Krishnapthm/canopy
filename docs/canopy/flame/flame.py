#!/usr/bin/env python3
"""Measure a Canopy build and draw flame graphs of it. macOS only; see README.md.

    flame.py all <binary> <name>         numbers, CPU profiles, memory profiles, report
    flame.py measure <binary> <name>     numbers only (--rounds, --sets)
    flame.py profile <binary> <name>     CPU (xctrace) and memory (malloc_history) flame graphs
    flame.py report <name>               tables and SVGs again, from data/<name>
    flame.py diff <old> <new>            the change between two measured builds
    flame.py build-times <cargo-timing.html> <name>
    flame.py ci <name> <run id>...       CI time, from `gh run view`
    flame.py overview <name>             one SVG with a section per layer

Data goes to data/<name>/. Nothing written there holds paths, user names or terminal text.
"""
import argparse, collections, datetime, hashlib, html, json, os, platform, re, shutil, subprocess, sys, tempfile, time
import xml.etree.ElementTree as ET

HERE = os.path.dirname(os.path.abspath(__file__))
SETS = ["memory", "memory-long", "panes", "spinners", "pan"]
# Scenarios where something must move: under 5 draws a second there means the run is no good.
# Not memory-browser: the browser opens as a tab in front of the canvas, so the app draws nothing there.
ANIMATES = {"memory-scene", "ten-shells-one-spinner", "spinners", "spinners+tui", "spinners+stream", "spinners+title", "pan-zoom-ten-panes"}
# Which scenarios get profiled, per set.
CPU_SETS = SETS
MEM_SETS = ["memory", "memory-long"]
KEYS = {"total_mean_mb": "total MB", "app_footprint_mb": "app MB", "app_dirty_mb": "app dirty MB", "core_footprint_mb": "core MB",
        "app_cpu": "app CPU %", "wakeups": "wakeups/s", "window": "draws/s", "app_minstr": "app Minstr/s", "minstr": "all Minstr/s",
        "minstr_per_frame": "app Minstr/frame"}


def data(name, *parts):
    path = os.path.join(HERE, "data", name, *parts)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    return path


def sh(*cmd):
    return subprocess.run(cmd, capture_output=True, text=True).stdout.strip()


# ---- running the app -------------------------------------------------------

def take_locks():
    """FLAME_LOCKS: lock folders (mkdir, pid inside) that keep builds off the machine meanwhile."""
    held = []
    for lock in os.environ.get("FLAME_LOCKS", "").split():
        while True:
            try:
                os.mkdir(lock); break
            except FileExistsError:
                try:
                    os.kill(int(open(f"{lock}/pid").read()), 0)
                except (ProcessLookupError, ValueError, FileNotFoundError):
                    shutil.rmtree(lock, ignore_errors=True); continue
                time.sleep(2)
        open(f"{lock}/pid", "w").write(str(os.getpid()))
        held.append(lock)
    return held


def wait_quiet():
    deadline = time.time() + 600
    while sh("pgrep", "-x", "rustc") or os.getloadavg()[0] >= 6:
        if time.time() > deadline:
            sys.exit(f"flame: the machine stays busy (load {os.getloadavg()[0]:.1f})")
        time.sleep(5)


def bench(binary, which, seconds, mode, out):
    """One run of one set; returns (rows, log text)."""
    if '"CGSSessionScreenIsLocked"=Yes' in sh("ioreg", "-n", "Root", "-d1"):
        sys.exit("flame: the Mac is locked")
    wait_quiet()
    keep = ("HOME", "USER", "LOGNAME", "SHELL", "TMPDIR")
    env = {k: os.environ[k] for k in keep if k in os.environ}
    hc = shutil.which("hc") or sys.exit("flame: hc is not on PATH")
    env |= {"LANG": "en_US.UTF-8", "TERM": "xterm-256color", "PATH": os.environ["PATH"] + ":" + os.path.dirname(hc), "FLAME_MODE": mode, "FLAME_OUT": out}
    r = subprocess.run([sys.executable, f"{HERE}/harness/bench.py", "--bin", binary, "--set", which, "--seconds", str(seconds)],
                       env=env, capture_output=True, text=True, timeout=1800)
    log = r.stdout + r.stderr
    root = re.search(r"^bench: (/var\S*)", log, re.M)
    rows = []
    if root and os.path.exists(f"{root[1]}/results.json"):
        rows = json.load(open(f"{root[1]}/results.json"))
    if root:
        left = [l.split()[0] for l in sh("ps", "-axEww", "-o", "pid=,command=").splitlines() if root[1] in l]
        if left:
            print(f"flame: still alive from this run: {left}", flush=True)
        shutil.rmtree(root[1], ignore_errors=True)
    if r.returncode:
        print(log[-1500:], file=sys.stderr)
        rows = []  # a set that stopped halfway is run again
    return rows, log


def why_bad(row):
    if row.get("covered", 0) > 0.05: return f"window covered ({row['covered']})"
    if row.get("locked"): return "locked"
    if "minstr" not in row: return "no counters"
    if row["scenario"] in ANIMATES and row["window"] < 5: return f"{row['window']} draws/s"
    if row.get("camera_moved") is False: return "camera did not move"


def meta(binary, args):
    uuid = re.search(r"UUID: (\S+)", sh("dwarfdump", "--uuid", binary))
    return {"commit": args.commit, "binary_sha256": hashlib.sha256(open(binary, "rb").read()).hexdigest(),
            "binary_uuid": uuid and uuid[1], "binary_bytes": os.path.getsize(binary),
            "date": datetime.datetime.now().astimezone().isoformat(timespec="minutes"),
            "machine": sh("sysctl", "-n", "machdep.cpu.brand_string"), "memory_gb": int(sh("sysctl", "-n", "hw.memsize")) // 2**30,
            "macos": platform.mac_ver()[0], "window": "1280x820 pt", "seconds": args.seconds, "rounds": args.rounds,
            "core": sh("hc", "--version"), "xctrace": sh("xcrun", "xctrace", "version"), "python": platform.python_version()}


def measure(args):
    binary = os.path.abspath(args.binary)
    info = meta(binary, args)
    info["display"] = sh("osascript", "-l", "JavaScript", "-e", "ObjC.import('AppKit'); const s=$.NSScreen.mainScreen,f=s.frame.size,k=s.backingScaleFactor; `${f.width*k}x${f.height*k} at ${k}x`")
    bench(binary, "memory", 2, "numbers", "")  # warm up: the first run of a binary compiles shaders
    for n in range(1, args.rounds + 1):
        for which in args.sets:
            for attempt in (1, 2, 3):
                rows, _ = bench(binary, which, args.seconds, "numbers", "")
                bad = [f"{r['scenario']}: {why_bad(r)}" for r in rows if why_bad(r)] or ([] if rows else ["no results"])
                print(f"{args.name} {which} {n} try {attempt}: {'; '.join(bad) or 'ok'}", flush=True)
                json.dump(rows, open(data(args.name, "runs", f"{which}-{n}.json" if not bad else f"{which}-{n}.try{attempt}.bad"), "w"), indent=1)
                if not bad:
                    break
                if attempt == 2 and rows and all(r.get("covered", 0) > 0.5 for r in rows):
                    sys.exit("flame: the window is not on screen. Leave the screen alone and run it again.")
    json.dump(info, open(data(args.name, "meta.json"), "w"), indent=1)


def profile(args):
    binary = os.path.abspath(args.binary)
    for mode, sets, parse in (("cpu", CPU_SETS, cpu_folded), ("mem", MEM_SETS, mem_folded)):
        if args.only and mode != args.only:
            continue
        for which in [s for s in sets if s in args.sets]:
            out = tempfile.mkdtemp(prefix="flame-raw-", dir="/var/tmp")  # holds paths: never kept
            rows, _ = bench(binary, which, args.seconds, mode, out)
            display = sh("osascript", "-l", "JavaScript", "-e", "ObjC.import('AppKit'); const s=$.NSScreen.mainScreen,f=s.frame.size,k=s.backingScaleFactor; `${f.width*k}x${f.height*k} at ${k}x`")
            hidden = False
            for row in rows:
                row["display"] = display
                bad = row.get("covered", 0) > 0.05 or row["scenario"] in ANIMATES and row.get("window", 0) < 5
                hidden |= row.get("covered", 0) > 0.05
                print(f"{args.name} {mode} {row['scenario']}: covered {row.get('covered')}, draws/s {row.get('window')}{' BAD' if bad else ''}", flush=True)
                json.dump(row, open(data(args.name, "profiles", f"{mode}-{row['scenario']}.json"), "w"), indent=1)
            if hidden or not rows:
                shutil.rmtree(out)
                sys.exit("flame: the window is not on screen (or the run failed). Leave the screen alone and run it again.")
            parse(out, args.name)
            shutil.rmtree(out)


# ---- folding ---------------------------------------------------------------

def clean(frame):
    frame = re.sub(r"::h[0-9a-f]{16}$", "", frame).replace(";", ":")
    return "[no symbol]" if re.fullmatch(r"0x[0-9a-f]+", frame) else frame


def no_generics(name):
    """Drops `::<...>` arguments, so frames stay short and keep their name across builds."""
    out, depth, i = [], 0, 0
    while i < len(name):
        if depth == 0 and name.startswith("::<", i):
            depth, i = 1, i + 3
            continue
        c = name[i]
        if depth:
            depth += (c == "<") - (c == ">" and name[i - 1] != "-")
        else:
            out.append(c)
        i += 1
    return "".join(out)


def readable(frames):
    """Demangles Rust names with Xcode's llvm-cxxfilt."""
    r = subprocess.run(["xcrun", "llvm-cxxfilt"], input="\n".join(frames), capture_output=True, text=True, check=True)
    return {f: no_generics(d).replace(";", ":") for f, d in zip(frames, r.stdout.split("\n"))}


def prune(stacks, least, label):
    """Rolls every branch smaller than `least` into one frame under its parent, so files stay small."""
    totals = collections.Counter()
    for stack, value in stacks.items():
        frames = stack.split(";")
        for i in range(len(frames)):
            totals[tuple(frames[:i + 1])] += value
    out = collections.Counter()
    for stack, value in stacks.items():
        frames = stack.split(";")
        cut = next((i for i in range(1, len(frames)) if totals[tuple(frames[:i + 1])] < least), None)
        out[stack if cut is None else ";".join(frames[:cut] + [label])] += value
    return out


def write_folded(path, stacks):
    names = readable(sorted({f for s in stacks for f in s.split(";")})) if stacks else {}
    merged = collections.Counter()
    for stack, value in stacks.items():
        merged[";".join(names[f] for f in stack.split(";"))] += value
    if os.path.basename(path).startswith("mem-"):
        merged = prune(merged, 32 * 1024, "[smaller than 32 KB each]")
    with open(path, "w") as f:
        for stack, value in sorted(merged.items()):
            f.write(f"{stack} {round(value)}\n")


def read_folded(path):
    return {s: float(v) for s, v in (l.rstrip("\n").rsplit(" ", 1) for l in open(path))}


def cpu_folded(out, name):
    """xctrace time-profile XML (on-CPU samples only) to `process;thread;frames microseconds`."""
    scenarios = collections.defaultdict(collections.Counter)
    for file in sorted(os.listdir(out)):
        if not file.endswith(".xml") or os.path.getsize(f"{out}/{file}") == 0:
            continue
        scenario, who = file[:-4].rsplit(".", 1)
        who = {"app": "app", "core": "core (hc server)", "holder0": "core (hc holder)"}[who]
        root = ET.parse(f"{out}/{file}").getroot()
        ids = {e.get("id"): e for e in root.iter() if e.get("id")}
        get = lambda e: ids[e.get("ref")] if e is not None and e.get("ref") else e
        scenarios[scenario]  # an idle process has no samples at all, which is a result
        for row in root.iter("row"):
            thread, weight = get(row.find("thread")), get(row.find("weight"))
            trace = get(row.find("tagged-backtrace"))
            if trace is None:
                trace = get(row.find("backtrace"))
            if trace is None or weight is None:
                continue
            if (inner := trace.find("backtrace")) is not None:
                trace = get(inner)
            frames = [clean(get(f).get("name", "?")) for f in trace.findall("frame")]
            tname = re.sub(r"\s*\(.*\)$|\s*0x[0-9a-f]+", "", thread.get("fmt", "thread")).strip() or "thread"
            scenarios[scenario][";".join([who, tname] + frames[::-1])] += int(weight.text) / 1000
    for scenario, stacks in scenarios.items():
        write_folded(data(name, "folded", f"cpu-{scenario}.folded"), stacks)


def size(text):
    m = re.match(r"([\d.]+)\s*([KMG]?)", text)
    return float(m[1]) * {"": 1, "K": 2**10, "M": 2**20, "G": 2**30}[m[2]] if m else 0


def call_tree(path):
    """`malloc_history -callTree` to {stack tuple: bytes of its own}."""
    nodes, stack, own = [], [], collections.Counter()
    started = False
    for line in open(path, errors="replace"):
        if line.startswith("Call graph:"):
            started = True
            continue
        if not started:
            continue
        m = re.match(r"^([ +!:|]*)(\d+) \(([\d.]+[KMG]?)(?: bytes)?\) (.*)$", line.rstrip())
        if not m:
            if not line.strip() and stack:
                break
            continue
        depth, bytes_, frame = len(m[1]), size(m[3]), m[4]
        if frame.startswith("<< TOTAL"):
            continue
        lib = re.search(r"\(in (.*?)\)", frame)
        sym = clean(re.split(r"\s+\(in |\s+\+ \d+|\s+\[0x", frame)[0].strip())
        if sym == "[no symbol]" or sym == "???":
            sym = f"[{lib[1] if lib else 'no symbol'}]"
        while stack and stack[-1][0] >= depth:
            stack.pop()
        path_ = (stack[-1][1] if stack else ()) + (sym,)
        own[path_] += bytes_
        if stack:
            own[stack[-1][1]] -= bytes_
        stack.append((depth, path_))
    return {k: v for k, v in own.items() if v > 0}


def categories(path):
    """`footprint` output to {category: dirty bytes}, and the process total."""
    cats, total = {}, 0
    for line in open(path):
        m = re.match(r"^\s*([\d.]+ (?:B|KB|MB|GB))\s+([\d.]+ (?:B|KB|MB|GB))\s+([\d.]+ (?:B|KB|MB|GB))\s+\d+\s+(.*)$", line)
        if m and not m[4].startswith("TOTAL"):
            cats[m[4].strip()] = size(m[1].replace(" ", "").replace("B", ""))
        t = re.search(r"Footprint: ([\d.]+) (KB|MB|GB)", line)
        if t:
            total = size(t[1] + t[2][0])
    return cats, total


def mem_folded(out, name):
    """Per scenario: every Canopy process by footprint category (dirty bytes); the app's live heap by allocation stack."""
    files = collections.defaultdict(dict)
    for file in os.listdir(out):
        scenario, who, tool, _ = file.rsplit(".", 3)
        files[scenario][who, tool] = f"{out}/{file}"
    for scenario, got in files.items():
        stacks, summary = collections.Counter(), {}
        for (who, tool), path in sorted(got.items()):
            if tool != "footprint":
                continue
            comm = open(path).readline()[6:].strip()
            label = {"app": "app", "core": "core (hc server)"}.get(who) or ("core (hc holder)" if who.startswith("holder") else f"helper {comm}")
            cats, total = categories(path)
            summary[label] = {"footprint_mb": round(total / 2**20, 1), "categories_mb": {k: round(v / 2**20, 2) for k, v in cats.items() if v}}
            for cat, value in cats.items():
                if value > 0 and cat != "Performance Tool Data":  # the stack logging itself
                    stacks[f"{label};{cat}"] += value
        if ("app", "malloc") in got:
            tree = call_tree(got["app", "malloc"])
            heap = {";".join(("app heap",) + k): v for k, v in tree.items() if any("malloc" in f.lower() or "calloc" in f or "realloc" in f for f in k[-3:])}
            write_folded(data(name, "folded", f"mem-heap-{scenario}.folded"), heap)
            summary["app heap, live allocations MB"] = round(sum(heap.values()) / 2**20, 1)
        if ("app", "heap") in got:
            classes = []
            for line in open(got["app", "heap"], errors="replace"):
                m = re.match(r"^\s*(\d+)\s+(\d+)\s+[\d.]+\s+(.*?)\s{2,}", line)
                if m:
                    classes.append([int(m[2]), int(m[1]), m[3]])
            names = readable([c[2].split(" in ")[-1] for c in classes]) if classes else {}
            classes = [[c[0], c[1], names[c[2].split(" in ")[-1]]] for c in classes]
            summary["app heap classes, top 15 (bytes, count, class)"] = sorted(classes, reverse=True)[:15]
        write_folded(data(name, "folded", f"mem-{scenario}.folded"), stacks)
        json.dump(summary, open(data(name, "memory", f"{scenario}.json"), "w"), indent=1)


# ---- drawing ---------------------------------------------------------------

JS = """
var W=1376,svg=document.documentElement,all=[].slice.call(svg.querySelectorAll('g.f'));
function place(x0,w0){all.forEach(function(g){var x=+g.dataset.x,w=+g.dataset.w,r=g.firstElementChild.nextElementSibling,t=r.nextElementSibling,l,v;
 if(x+w<=x0+1e-9||x>=x0+w0-1e-9){g.style.display='none';return}g.style.display='';l=Math.max(0,(x-x0)/w0)*W+12;v=Math.min(1,(x+w-x0)/w0)*W+12-l;
 r.setAttribute('x',l);r.setAttribute('width',Math.max(v-.5,.2));t.setAttribute('x',l+3);var n=g.dataset.n,c=Math.floor((v-6)/6.6);
 t.textContent=c<3?'':n.length<=c?n:n.slice(0,c-2)+'..'})}
all.forEach(function(g){g.addEventListener('click',function(){place(+g.dataset.x,+g.dataset.w)})});
document.getElementById('reset').addEventListener('click',function(){place(0,1)});
document.getElementById('find').addEventListener('click',function(){var q=prompt('Search for (regular expression):');if(!q)return;var re=new RegExp(q,'i'),sp=[];
 all.forEach(function(g){var hit=re.test(g.dataset.n);g.classList.toggle('hit',hit);if(hit)sp.push([+g.dataset.x,+g.dataset.x+(+g.dataset.w)])});
 sp.sort(function(a,b){return a[0]-b[0]});var t=0,end=0;sp.forEach(function(s){if(s[1]>end){t+=s[1]-Math.max(s[0],end);end=s[1]}});
 document.getElementById('found').textContent=q+': '+(100*t).toFixed(1)+'% of the graph'});
place(0,1);
"""


def svg(path, title, stacks, unit, scale=1.0, base=None):
    """An icicle graph (root on top). Click to zoom. With `base`, colour is the change: red grew, blue shrank."""
    def tree(folded):
        root = [0.0, {}]
        for stack, value in folded.items():
            node = root
            node[0] += value
            for frame in stack.split(";"):
                node = node[1].setdefault(frame, [0.0, {}])
                node[0] += value
        return root
    root, old = tree(stacks), tree(base) if base is not None else None
    total = root[0] or 1
    boxes = []

    def walk(name, node, was, x, depth):
        boxes.append((name, node[0], was[0] if was else 0, x, depth))
        for child, sub in sorted(node[1].items()):
            if sub[0] / total >= 0.0025:
                walk(child, sub, was[1].get(child) if was else None, x, depth + 1)
            x += sub[0]
    walk("all", root, old, 0.0, 0)
    height = 58 + 17 * (1 + max(b[4] for b in boxes))
    out = [f'<svg xmlns="http://www.w3.org/2000/svg" width="1400" height="{height}" viewBox="0 0 1400 {height}" font-family="Menlo,monospace" font-size="11">',
           '<style>.f{cursor:pointer}.f:hover rect{stroke:#000}.hit rect{fill:#c04dd0!important}.b{cursor:pointer;fill:#0645ad}</style>',
           f'<rect width="100%" height="100%" fill="#fffdf7"/><text x="12" y="20" font-size="14" font-weight="bold">{html.escape(title)}</text>',
           f'<text x="12" y="38">total {total / scale:,.1f} {unit}. Width is share of the total. Click a box to zoom. Hover for numbers.'
           + (' Red grew, blue shrank.' if old else '') + '</text>',
           '<text id="reset" class="b" x="1180" y="20">reset zoom</text><text id="find" class="b" x="1290" y="20">search</text><text id="found" x="900" y="38"></text>']
    for name, value, was, x, depth in boxes:
        tip = f"{name}\n{value / scale:,.2f} {unit} ({100 * value / total:.1f}%)"
        if old:
            d = value - was
            tip += f"\nwas {was / scale:,.2f}, change {d / scale:+,.2f} {unit}"
            k = min(1.0, abs(d) / max(value, was, 1e-9))
            fill = f"rgb(255,{int(235 - 150 * k)},{int(235 - 160 * k)})" if d > 0 else f"rgb({int(235 - 160 * k)},{int(235 - 110 * k)},255)"
        else:
            h = int(hashlib.md5(name.split("::")[0].encode()).hexdigest()[:6], 16)
            fill = f"rgb({215 + h % 40},{100 + (h >> 8) % 110},{40 + (h >> 16) % 50})"
        y = 46 + 17 * depth
        # The same placement as `place` in JS, written out: GitHub shows the image without running scripts.
        left, wide = x / total * 1376 + 12, value / total * 1376
        fits = int((wide - 6) / 6.6)
        label = "" if fits < 3 else name if len(name) <= fits else name[:fits - 2] + ".."
        out.append(f'<g class="f" data-n="{html.escape(name)}" data-x="{x / total:.6f}" data-w="{value / total:.6f}"><title>{html.escape(tip)}</title>'
                   f'<rect x="{left:.2f}" y="{y}" width="{max(wide - .5, .2):.2f}" height="16" fill="{fill}"/><text x="{left + 3:.2f}" y="{y + 12}">{html.escape(label)}</text></g>')
    out.append(f"<script><![CDATA[{JS}]]></script></svg>")
    open(path, "w").write("\n".join(out))


def draw(name, base=None, suffix=""):
    folder = os.path.join(HERE, "data", name, "folded")
    for file in sorted(os.listdir(folder)) if os.path.isdir(folder) else []:
        stem = file[:-7]
        old = os.path.join(HERE, "data", base, "folded", file) if base else None
        if old and not os.path.exists(old):
            continue
        kind = stem.split("-")[0]
        unit, scale = {"cpu": ("ms of CPU in a 10 s window", 1000), "mem": ("MB", 2**20), "build": ("s of compile time", 1), "ci": ("s", 1)}[kind]
        stacks = read_folded(f"{folder}/{file}")
        if not stacks:
            continue
        svg(data(name, "svg", f"{stem}{suffix}.svg"), f"{name}: {stem}" + (f" against {base}" if base else ""), stacks, unit, scale, read_folded(old) if old else None)


# ---- tables ----------------------------------------------------------------

def load(name):
    good, bad = {}, []
    folder = os.path.join(HERE, "data", name, "runs")
    for f in sorted(os.listdir(folder)):
        if not f.endswith(".json"):
            continue
        for r in json.load(open(f"{folder}/{f}")):
            if w := why_bad(r): bad.append(f"{f} {r['scenario']}: {w}")
            else: good.setdefault(r["scenario"], []).append(r)
    return good, bad


def stat(rows, key):
    v = [r[key] for r in rows if r.get(key) is not None]
    if not v:
        return None
    mean = sum(v) / len(v)
    return mean, min(v), max(v), len(v), 100 * (max(v) - min(v)) / mean if mean else 0


def noisy(scenario, key):
    """What docs from the first baseline found unreadable: these never count as a change."""
    return key in ("app_cpu", "wakeups") or scenario == "all-idle" or (
        key in ("total_mean_mb", "app_footprint_mb") and scenario in ("memory-zoomed", "memory-history", "memory-closed"))


def table(a, b=None):
    old, bad = load(a)
    new, bad2 = load(b) if b else (None, [])
    lines = []
    if not b:
        lines += [f"# {a}: numbers", "", "| Scenario | Metric | Mean | Lowest | Highest | Runs | Spread % |", "|---|---|---|---|---|---|---|"]
        for s, rows in old.items():
            for k, label in KEYS.items():
                if x := stat(rows, k):
                    lines.append(f"| {s} | {label} | {x[0]:.2f} | {x[1]} | {x[2]} | {x[3]} | {x[4]:.1f} |")
    else:
        lines += [f"# {a} against {b}", "", f"| Scenario | Metric | {a} (range, n) | {b} (range, n) | Change % | Above noise |", "|---|---|---|---|---|---|"]
        for s, rows in old.items():
            for k, label in KEYS.items():
                x, y = stat(rows, k), stat(new.get(s, []), k)
                if not (x and y):
                    continue
                change = 100 * (y[0] - x[0]) / x[0] if x[0] else None
                apart = y[1] > x[2] or y[2] < x[1]
                floor = max(x[4], y[4], 6 if s.startswith("pan") and k == "minstr_per_frame" else 2)
                real = "no (noisy metric)" if noisy(s, k) else "yes" if apart and (change is None or abs(change) > floor) else "no"
                pct = f"{change:+.1f}" if change is not None else "n/a"
                lines.append(f"| {s} | {label} | {x[0]:.2f} ({x[1]} to {x[2]}, {x[3]}) | {y[0]:.2f} ({y[1]} to {y[2]}, {y[3]}) | {pct} | {real} |")
        for s in sorted(set(old) ^ set(new)):
            lines.append(f"\nOnly in one build: {s}")
    lines.append("\nDiscarded: " + ("; ".join(bad + bad2) or "none"))
    return "\n".join(lines) + "\n"


def report(name):
    open(data(name, "numbers.md"), "w").write(table(name))
    draw(name)


def diff(a, b):
    text = table(a, b)
    open(data(b, f"against-{a}.md"), "w").write(text)
    draw(b, a, f"-against-{a}")
    print(text)


# ---- build and CI ----------------------------------------------------------

def build_times(args):
    page = open(args.html).read()
    units = json.loads(re.search(r"const UNIT_DATA = (\[.*?\]);\n", page, re.S)[1])
    lock = open(args.lock).read().split("[[package]]")
    local = {re.search(r'name = "(.*?)"', p)[1] for p in lock[1:] if "\nsource = " not in p}
    stacks = collections.Counter()
    for u in units:
        group = "canopy" if u["name"] == "canopy" else "this repo: vendored and local crates" if u["name"] in local else "crates.io and git dependencies"
        stacks[f"release build;{group};{u['name']} {u['version']};{u['target'].strip() or 'library'} ({u['mode']})"] += u["duration"]
    write_folded(data(args.name, "folded", "build-release.folded"), stacks)
    text = re.sub(r"<[^>]+>", " ", page)
    stats = {k: (m[1].strip() if (m := re.search(k + r":\s+([^\n]+)", text)) else None)
             for k in ("Fresh units", "Dirty units", "Total units", "Max concurrency", "Total time", "rustc")}
    stats["slowest units (s)"] = [[round(u["duration"], 1), u["name"], u["target"].strip()] for u in sorted(units, key=lambda u: -u["duration"])[:20]]
    json.dump(stats, open(data(args.name, "build.json"), "w"), indent=1)


def ci(args):
    when = lambda s: datetime.datetime.fromisoformat(s.replace("Z", "+00:00"))
    summary = []
    for run in args.runs:
        info = json.loads(sh("gh", "run", "view", run, "--json", "jobs,event,workflowName,headSha,createdAt"))
        log = sh("gh", "run", "view", run, "--log")
        stacks = collections.Counter()
        top = f"{info['workflowName']} {info['event']} run {run}"
        for job in info["jobs"]:
            if job["conclusion"] == "skipped":
                continue
            for step in job["steps"]:
                if step["conclusion"] == "skipped" or not step.get("completedAt"):
                    continue
                seconds = (when(step["completedAt"]) - when(step["startedAt"])).total_seconds()
                base = f"{top};{job['name']};{step['name'].split('@')[0]}"
                inner, binary = [], None
                for line in log.splitlines():
                    part = line.split("\t", 2)
                    if len(part) < 3 or part[0] != job["name"] or part[1] != step["name"]:
                        continue
                    if m := re.search(r"Finished `(\w+)` profile .* in (?:(\d+)m )?([\d.]+)s", part[2]):
                        inner.append((f"cargo compile ({m[1]})", int(m[2] or 0) * 60 + float(m[3])))
                    if m := re.search(r"Running (?:unittests )?(\S+) \(", part[2]):
                        binary = m[1]
                    if (m := re.search(r"test result: .* finished in ([\d.]+)s", part[2])) and binary:
                        inner.append((f"tests {binary}", float(m[1])))
                left = seconds
                for label, value in inner:
                    value = min(value, left)
                    stacks[f"{base};{label}"] += value
                    left -= value
                if left > 0:
                    stacks[base] += left
            summary.append({"run": run, "event": info["event"], "commit": info["headSha"][:8], "job": job["name"],
                            "seconds": (when(job["completedAt"]) - when(job["startedAt"])).total_seconds(),
                            "steps": {s["name"].split("@")[0]: (when(s["completedAt"]) - when(s["startedAt"])).total_seconds()
                                      for s in job["steps"] if s["conclusion"] != "skipped" and s.get("completedAt")}})
        write_folded(data(args.name, "folded", f"ci-{info['workflowName']}-{info['event']}-{run}.folded"), stacks)
    json.dump(summary, open(data(args.name, "ci.json"), "w"), indent=1)


def overview(name):
    """Units differ between layers, so every section gets the same width and states its own total."""
    folder = os.path.join(HERE, "data", name, "folded")
    wanted = [("app CPU while idle", "cpu-memory-still", "ms per 10 s", 1000), ("app CPU, agent streaming", "cpu-spinners+stream", "ms per 10 s", 1000),
              ("app CPU, pan and zoom", "cpu-pan-zoom-ten-panes", "ms per 10 s", 1000), ("memory, agent scene", "mem-memory-scene", "MB", 2**20),
              ("release build", "build-release", "s of compile time", 1)]
    wanted += [(f"CI {f[3:-7]}", f[:-7], "s", 1) for f in sorted(os.listdir(folder)) if f.startswith("ci-")]
    merged = {}
    for label, stem, unit, scale in wanted:
        if not os.path.exists(f"{folder}/{stem}.folded"):
            continue
        stacks = read_folded(f"{folder}/{stem}.folded")
        total = sum(stacks.values())
        if total:
            head = f"{label}: {total / scale:,.0f} {unit}"
            for stack, value in stacks.items():
                merged[f"{head};{stack}"] = 1000 * value / total
    svg(data(name, "svg", "overview.svg"), f"{name}: the whole stack. Sections have equal width; compare inside a section only", merged, "units (1000 per section)")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    for c in ("all", "measure", "profile"):
        p = sub.add_parser(c)
        p.add_argument("binary"); p.add_argument("name")
        p.add_argument("--commit", default=sh("git", "rev-parse", "--short=8", "HEAD"))
        p.add_argument("--rounds", type=int, default=3)
        p.add_argument("--seconds", type=int, default=10)
        p.add_argument("--sets", nargs="+", default=SETS, choices=SETS)
        p.add_argument("--only", choices=["cpu", "mem"])
    sub.add_parser("report").add_argument("name")
    sub.add_parser("overview").add_argument("name")
    d = sub.add_parser("diff"); d.add_argument("old"); d.add_argument("new")
    b = sub.add_parser("build-times"); b.add_argument("html"); b.add_argument("name"); b.add_argument("--lock", default="Cargo.lock")
    c = sub.add_parser("ci"); c.add_argument("name"); c.add_argument("runs", nargs="+")
    args = ap.parse_args()
    if args.cmd in ("all", "measure", "profile"):
        held = take_locks()
        try:
            if args.cmd != "profile":
                measure(args)
            if args.cmd != "measure":
                profile(args)
        finally:
            for lock in held:
                shutil.rmtree(lock, ignore_errors=True)
        report(args.name)
    elif args.cmd == "report": report(args.name)
    elif args.cmd == "diff": diff(args.old, args.new)
    elif args.cmd == "build-times": build_times(args); draw(args.name)
    elif args.cmd == "ci": ci(args); draw(args.name)
    elif args.cmd == "overview": overview(args.name)


if __name__ == "__main__":
    main()
