import { expect, test } from "bun:test";
import { createHash } from "node:crypto";
import { manifestFingerprint } from "./notices-fingerprint";

test("manifest fingerprint tracks only license facts", async () => {
  const manifest = await Bun.file("licenses/fixtures/manifest.toml").text();
  const fingerprint = manifestFingerprint(manifest);
  expect(createHash("sha256").update(fingerprint).digest("hex")).toBe((await Bun.file("licenses/fixtures/manifest.fingerprint").text()).trim());
  for (const extra of ["# comment", "[features]\ndefault = []", "[profile.release]\nopt-level = 3", '[lints.rust]\nunsafe_code = "forbid"', '[[bin]]\nname = "app"']) {
    expect(manifestFingerprint(`${manifest}\n${extra}`)).toBe(fingerprint);
  }
  for (const [oldValue, newValue] of [["MIT", "Apache-2.0"], ["LICENSE", "COPYING"]]) {
    expect(manifestFingerprint(manifest.replace(oldValue, newValue))).not.toBe(fingerprint);
  }
});
