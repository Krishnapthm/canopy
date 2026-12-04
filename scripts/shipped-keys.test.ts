import { expect, test } from "bun:test";
import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const check = fileURLToPath(new URL("check-shipped-keys", import.meta.url));

test("changing a default requires an exact original used by the loader", async () => {
  const cwd = await mkdtemp(join(tmpdir(), "canopy-shipped-keys-"));
  const run = (...command: string[]) => Bun.spawnSync(command, { cwd });
  const git = (...args: string[]) => {
    const result = run("git", "-c", "core.hooksPath=/dev/null", ...args);
    expect(result.stderr.toString()).toBe("");
    expect(result.exitCode).toBe(0);
  };
  const write = (path: string, text: string) => writeFile(join(cwd, path), text);
  try {
    await mkdir(join(cwd, "src/keys/shipped"), { recursive: true });
    await mkdir(join(cwd, "defaults"));
    await write("defaults/keys.json", "{}\n");
    await write("defaults/keys.macos.json", "{}\n");
    await write("src/keys.rs", "");
    git("init", "-q");
    git("add", ".");
    git("-c", "user.name=Test", "-c", "user.email=test@example.com", "-c", "commit.gpgSign=false", "commit", "-qm", "test keys");
    expect(run("bash", check, "HEAD").exitCode).toBe(0);

    const snapshot = "keys/shipped/v1-keys.macos.json";
    await write("defaults/keys.macos.json", '{ "global": {} }\n');
    await write(`src/${snapshot}`, "{}\n");
    expect(run("bash", check, "HEAD").exitCode).toBe(1);

    const lists = (keys: string, macos: string) =>
      `const SHIPPED_KEYS: &[&str] = &[\n${keys}];\nconst SHIPPED_MACOS_KEYS: &[&str] = &[\n${macos}];\n`;
    const line = `    include_str!("${snapshot}"),\n`;
    await write("src/keys.rs", lists(line, ""));
    expect(run("bash", check, "HEAD").exitCode).toBe(1);
    await write("src/keys.rs", lists("", line));
    expect(run("bash", check, "HEAD").exitCode).toBe(0);
    await write(`src/${snapshot}`, "{}");
    expect(run("bash", check, "HEAD").exitCode).toBe(1);
  } finally {
    await rm(cwd, { recursive: true, force: true });
  }
});
