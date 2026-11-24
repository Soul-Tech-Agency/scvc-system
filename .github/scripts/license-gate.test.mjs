import assert from "node:assert/strict";
import { test } from "node:test";
import { readFileSync } from "node:fs";
import { classify, classifyAllowed, denyAllowList, sanitize } from "./license-classify.mjs";

const cases = [
  ["MIT", "permissive"],
  ["Apache-2.0 WITH LLVM-exception", "permissive"],
  ["MIT OR Apache-2.0", "permissive"],
  ["GPL-3.0-only", "strong"],
  ["GPL-2.0-or-later", "strong"],
  ["GPL-2.0+", "strong"],
  ["AGPL-3.0", "strong"],
  ["SSPL-1.0", "strong"],
  ["GPL-2.0 WITH Classpath-exception-2.0", "strong"],
  ["LGPL-2.1-or-later", "weak"],
  ["MPL-2.0", "weak"],
  ["(MIT OR GPL-2.0)", "permissive"],
  ["MIT OR LGPL-2.1", "permissive"],
  ["MPL-2.0 OR GPL-2.0", "weak"],
  ["MIT AND GPL-2.0", "strong"],
  ["MIT AND LGPL-3.0-only", "weak"],
  ["(MIT OR Apache-2.0) AND AGPL-3.0-only", "strong"],
  ["AGPL-3.0-only AND (MIT OR Apache-2.0)", "strong"],
  ["MIT OR Apache-2.0 AND AGPL-3.0-only", "permissive"],
  ["(MIT OR Apache-2.0 AND AGPL-3.0-only)", "permissive"],
  ["(MIT AND AGPL-3.0-only) OR (Apache-2.0 AND GPL-3.0-only)", "strong"],
  ["(MIT AND AGPL-3.0-only) OR MPL-2.0", "weak"],
  ["mit and gpl-3.0-only", "strong"],
  ["((MIT OR Apache-2.0) AND (ISC OR SSPL-1.0)) AND BSD-3-Clause", "permissive"],
  ["((MIT OR Apache-2.0) AND (GPL-2.0 OR SSPL-1.0))", "strong"],
  ["Unknown", "unknown"],
  ["UNLICENSED", "unknown"],
  ["SEE LICENSE IN LICENSE.md", "unknown"],
  ["", "unknown"],
  ["(MIT", "unknown"],
  ["MIT AND", "unknown"],
  ["GPL-3.0 / MIT", "strong"],
  ["(MIT OR AGPL-3.0", "strong"],
  ["Apache-2.0 WITH Commons-Clause", "unknown"],
  ["MIT WITH anything", "unknown"],
  ["apache-2.0 with llvm-exception", "permissive"],
];

for (const [expression, expected] of cases) {
  test(`classify ${JSON.stringify(expression)} as ${expected}`, () => {
    assert.equal(classify(expression), expected);
  });
}

test("sanitize removes newlines and control characters", () => {
  assert.equal(sanitize("GPL\n::error::fake"), "GPL ::error::fake");
  assert.equal(sanitize("a\r\n\tb\u0007c d\u0085e"), "a b c d e");
  assert.equal(sanitize(undefined), "");
});

const allowed = [...denyAllowList(readFileSync(new URL("../../backend/deny.toml", import.meta.url), "utf8")), "0BSD"];

const allowCases = [
  ["MIT", "permissive"],
  ["0BSD", "permissive"],
  ["mit", "permissive"],
  ["Apache-2.0 WITH LLVM-exception", "permissive"],
  ["MPL-2.0", "weak"],
  ["LGPL-3.0-or-later", "weak"],
  ["MIT OR CC-BY-4.0", "permissive"],
  ["CC-BY-4.0", "denied"],
  ["BlueOak-1.0.0", "denied"],
  ["CDLA-Permissive-2.0", "denied"],
  ["EUPL-1.2", "denied"],
  ["BUSL-1.1", "denied"],
  ["GPL-3.0-only", "strong"],
  ["(MIT OR Apache-2.0) AND AGPL-3.0-only", "strong"],
  ["MIT AND CC-BY-4.0", "denied"],
  ["(MIT OR GPL-2.0)", "permissive"],
  ["MPL-2.0 OR GPL-2.0", "weak"],
  ["Unknown", "denied"],
  ["UNLICENSED", "denied"],
  ["SEE LICENSE IN LICENSE.md", "denied"],
  ["", "denied"],
  ["(MIT", "denied"],
  ["(MIT OR AGPL-3.0", "strong"],
  ["Apache-2.0 WITH Commons-Clause", "denied"],
  ["MIT WITH anything", "denied"],
  ["Apache-2.0 WITH", "denied"],
  ["GPL-2.0 WITH Commons-Clause", "strong"],
];

for (const [expression, expected] of allowCases) {
  test(`allow-list: ${JSON.stringify(expression)} is ${expected}`, () => {
    assert.equal(classifyAllowed(expression, allowed), expected);
  });
}

test("allow-list is read from the [licenses] section of deny.toml", () => {
  assert.ok(allowed.includes("MIT"));
  assert.ok(allowed.includes("MPL-2.0"));
  assert.ok(!allowed.includes("CDLA-Permissive-2.0"));
  assert.deepEqual(denyAllowList('[licenses]\nallow = [\n  "MIT",\n]\n[bans]\nallow = ["GPL-3.0"]\n'), ["MIT"]);
  assert.throws(() => denyAllowList('[bans]\nallow = ["MIT"]\n'));
});

test("deny.toml: commented-out entries are not allowed", () => {
  const toml = '[licenses]\nallow = [\n  "MIT", # "Zlib",\n  # "EUPL-1.2",\n  # "GPL-3.0-only",\n  "ISC",\n]\n';
  assert.deepEqual(denyAllowList(toml), ["MIT", "ISC"]);
});

test("deny.toml: a [licenses] table inside a multi-line string is ignored", () => {
  const toml = '[advisories]\nignore = [{ id = "X", reason = """\n[licenses]\nallow = ["BUSL-1.1"]\n""" }]\n\n[licenses]\nallow = ["MIT"]\n';
  assert.deepEqual(denyAllowList(toml), ["MIT"]);
  const literal = "[advisories]\nnote = '''\n[licenses]\nallow = [\"BUSL-1.1\"]\n'''\n[licenses]\nallow = ['MIT']\n";
  assert.deepEqual(denyAllowList(literal), ["MIT"]);
});

test("deny.toml: two [licenses] tables, two allow keys, or a broken list are refused", () => {
  assert.throws(() => denyAllowList('[licenses]\nallow = ["MIT"]\n[bans]\n[licenses]\nallow = ["BUSL-1.1"]\n'));
  assert.throws(() => denyAllowList('[licenses]\nallow = ["MIT"]\nallow = ["BUSL-1.1"]\n'));
  assert.throws(() => denyAllowList('[licenses]\nallow = ["MIT"\n'));
  assert.throws(() => denyAllowList('[licenses]\nallow = "MIT"\n'));
  assert.throws(() => denyAllowList('[licenses]\nallow = []\n'));
  assert.throws(() => denyAllowList('[licenses]\nallow = ["MIT\n'));
});

test("deny.toml: other tables and array tables are not [licenses]", () => {
  const toml = '[[bans.deny]]\nname = "x"\n[licenses.private]\nallow = ["GPL-3.0"]\n[licenses]\nallow = ["MIT"] # trailing\n[bans]\nallow = ["GPL-3.0"]\n';
  assert.deepEqual(denyAllowList(toml), ["MIT"]);
});
