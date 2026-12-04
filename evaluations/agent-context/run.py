"""Run the pre-registered coding sessions. Run only with account-holder approval."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import random
import re
import shutil
import subprocess
import tempfile

from fixtures import MOD, SOURCE, git, make

HERE = Path(__file__).resolve().parent
FLAGS = ["--ignore-user-config", "--ignore-rules", "--disable", "hooks",
         "-c", "approval_policy=never", "-c", "model_reasoning_effort=low"]
TEXT = re.compile(r"(?:^|/)(?:AGENTS|CLAUDE)\.md$|\.md$|^\.agents/skills/canopy$")

def submit(checkout, output):
    git("add", "--intent-to-add", "--all", cwd=checkout)
    diff = git("diff", "--no-ext-diff", "--no-color", "--full-index", cwd=checkout).decode()
    (output / "change.diff").write_text(re.sub(r"^index .*\n", "", diff, flags=re.M))
    with (output / "build.log").open("wb") as log:
        build = subprocess.run(["bun", "build", MOD, "--external", "gpui-kit", "--external", "gpui-base",
                                "--external", "herdr", "--outfile", str(output / "toast.js")],
                               cwd=checkout, stdout=log, stderr=subprocess.STDOUT, timeout=30)
    return build.returncode

def run_one(run, archive, directory, key_file, prompt, model):
    key, condition = run
    output = directory / "submissions" / key
    output.mkdir(parents=True)
    with tempfile.TemporaryDirectory(prefix="canopy-replicate-", dir="/private/tmp") as scratch:
        checkout = Path(scratch) / "project"
        make(checkout, condition, archive)
        manifest = git("ls-files", "-s", cwd=checkout).decode().splitlines()
        code = "\n".join(line for line in manifest if not TEXT.search(line.split("\t")[1]))
        (output / "code.sha256").write_text(hashlib.sha256(code.encode()).hexdigest() + "\n")
        isolated_home = Path(scratch) / "home"
        auth_home = isolated_home / ".codex"
        auth_home.mkdir(parents=True, mode=0o700)
        env = {**os.environ, "HOME": str(isolated_home), "CODEX_HOME": str(auth_home),
               "GIT_CONFIG_NOSYSTEM": "1"}
        with (output / "startup.json").open("wb") as startup:
            subprocess.run(["codex", "debug", "--disable", "hooks", "prompt-input", prompt],
                           cwd=checkout, env=env, stdout=startup, check=True, timeout=30)
        # Auth is private to the CLI and removed as soon as the replicate ends.
        auth = auth_home / "auth.json"
        auth.touch(mode=0o600)
        shutil.copyfile(key_file, auth)
        with (output / "events.jsonl").open("wb") as events, (output / "stderr.log").open("wb") as stderr:
            try:
                result = subprocess.run(["codex", "exec", *FLAGS, "-m", model, "-s", "workspace-write",
                                         "--ephemeral", "--json", prompt], cwd=checkout, env=env,
                                        stdout=events, stderr=stderr, timeout=420)
                status = result.returncode
            except subprocess.TimeoutExpired:
                status = "timeout"
            finally:
                auth.unlink(missing_ok=True)
        build = submit(checkout, output)
        (output / "status.json").write_text(json.dumps({"coding": status, "build": build}) + "\n")
        print(key, "coding", status, "build", build, flush=True)

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("directory", type=Path)
    parser.add_argument("--model", default="gpt-6.2-sol")
    parser.add_argument("--jobs", type=int, default=2)
    args = parser.parse_args()
    protocol = (HERE / "PROTOCOL.md").read_text()
    prompt = protocol.split("## Shared request\n\n", 1)[1].strip()
    archive = git("archive", SOURCE)
    conditions = list("AAABBBCCC")
    rng = random.Random(718494)
    rng.shuffle(conditions)
    runs = [(f"{rng.getrandbits(32):08x}", condition) for condition in conditions]
    assert len(dict(runs)) == 9 and set(conditions) == set("ABC")
    args.directory.mkdir(exist_ok=True)
    (args.directory / "condition-key.json").write_text(json.dumps(dict(runs), indent=2) + "\n")
    key_file = Path(os.environ.get("CODEX_HOME", Path.home() / ".codex")) / "auth.json"
    with ThreadPoolExecutor(max_workers=args.jobs) as pool:
        futures = [pool.submit(run_one, run, archive, args.directory, key_file, prompt, args.model)
                   for run in runs]
        for future in futures:
            future.result()

if __name__ == "__main__":
    main()
