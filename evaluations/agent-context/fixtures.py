"""Create clean, history-free checkouts for Canopy's toast ablation."""
import argparse
import io
import subprocess
import tarfile
from pathlib import Path

SOURCE = "066d283b253daa365fae5fcc0015590a7d415e9f"
MOD = "defaults/mods/toast/main.js"
COMMON = """# Canopy

Use this checkout only. Keep daily app, core, and harness state untouched.
Do not launch Canopy or a core, install anything, run other agents, or publish.
"""
DOMAIN = """
Canopy is a native Rust/GPUI control room. UI written as mods uses the native
elements and host calls declared in the generated type files under defaults/.
Read the mod recipes in src/skill/references/mods.md when changing a mod.
Use the shared toast mod, keep output as plain text, and give a toast that
refers to something a jump action. Show one toast per event. Report user-visible
errors and results that happen out of sight. Keep idle work event-driven.
Preserve released data and APIs and update the relevant wiki page when behavior changes.
"""

def git(*args, cwd=None):
    return subprocess.check_output(["git", *args], cwd=cwd)

def extract(archive, directory):
    with tarfile.open(fileobj=io.BytesIO(archive)) as source:
        source.extractall(directory, filter="data")

def make(directory, condition, archive):
    directory.mkdir()
    extract(archive, directory)
    (directory / MOD).write_bytes(git("show", f"bc36a62^:{MOD}"))
    (directory / "scripts/toast.test.ts").unlink()
    # Keep release notes and test fixtures common and outside the treatment.
    (directory / "CHANGELOG.md").unlink()
    if condition != "A":
        for path in directory.rglob("*.md"):
            rel = path.relative_to(directory).as_posix()
            if rel in {"AGENTS.md", "CLAUDE.md"} or rel.startswith(("vendor/", "tests/fixtures/", "scripts/fixtures/", "licenses/")) or path.name == "LICENSES.md":
                continue
            if condition == "B" and rel in {"src/skill/references/mods.md", "docs/wiki/Concepts.md", "docs/wiki/Layouts-and-Mods.md"}:
                continue
            if rel.startswith("src/skill/") or rel == "defaults/AGENTS.md":
                path.write_text("")
            else:
                path.unlink()
        (directory / "AGENTS.md").write_text(COMMON + (DOMAIN if condition == "B" else ""))
    if condition == "A":
        # Make the tracked skill discoverable in a checkout without a host skill catalog.
        skill = directory / ".agents/skills/canopy"
        skill.parent.mkdir(parents=True)
        skill.symlink_to("../../src/skill", target_is_directory=True)
    git("init", "-q", "--template=", cwd=directory)
    git("add", "--all", cwd=directory)
    git("-c", "user.name=Canopy", "-c", "user.email=eval@localhost",
        "-c", "commit.gpgsign=false", "-c", "core.hooksPath=/dev/null", "commit", "-qm", "test(toast): prepare replay", cwd=directory)
    assert not git("status", "--porcelain", cwd=directory)

if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("directory", type=Path)
    parser.add_argument("condition", choices="ABC")
    args = parser.parse_args()
    make(args.directory, args.condition, git("archive", SOURCE))
