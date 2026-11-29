import assert from "node:assert/strict";
import { test } from "node:test";
import { readFileSync } from "node:fs";
import { cargoLicense, classifyAllowed, denyAllowList, packageLicense, sanitize } from "./license-classify.mjs";

const allowed = [
  "0BSD",
  "Apache-2.0",
  "BSD-3-Clause",
  "ISC",
  "LGPL-2.1-only",
  "LGPL-2.1-or-later",
  "LGPL-3.0-only",
  "LGPL-3.0-or-later",
  "MIT",
  "MPL-2.0",
];

const cases = [
  ["MIT", "permissive"],
  ["mit", "permissive"],
  ["0BSD", "permissive"],
  ["Apache-2.0 WITH LLVM-exception", "permissive"],
  ["apache-2.0 with llvm-exception", "permissive"],
  ["MIT OR Apache-2.0", "permissive"],
  ["(MIT OR GPL-2.0)", "permissive"],
  ["MIT OR CC-BY-4.0", "permissive"],
  ["((MIT OR Apache-2.0) AND (ISC OR SSPL-1.0)) AND BSD-3-Clause", "permissive"],
  ["MIT OR Apache-2.0 AND AGPL-3.0-only", "permissive"],
  ["(MIT OR Apache-2.0 AND AGPL-3.0-only)", "permissive"],
  ["MPL-2.0", "weak"],
  ["LGPL-2.1-only", "weak"],
  ["LGPL-2.1-or-later", "weak"],
  ["LGPL-3.0-only", "weak"],
  ["LGPL-3.0-or-later", "weak"],
  ["LGPL-2.1", "weak"],
  ["LGPL-2.1+", "weak"],
  ["LGPL-3.0", "weak"],
  ["LGPL-3.0+", "weak"],
  ["mpl-2.0", "weak"],
  ["MIT AND MPL-2.0", "weak"],
  ["MIT AND LGPL-3.0-only", "weak"],
  ["(MIT AND LGPL-2.1+) OR MPL-2.0", "weak"],
  ["MPL-2.0 OR GPL-2.0", "weak"],
  ["LGPL-3.0 OR CC-BY-4.0", "weak"],
  ["MIT OR LGPL-2.1", "permissive"],
  ["(MIT AND AGPL-3.0-only) OR MPL-2.0", "weak"],
  ["GPL-3.0-only", "strong"],
  ["GPL-3.0", "strong"],
  ["GPL-2.0-or-later", "strong"],
  ["GPL-2.0+", "strong"],
  ["AGPL-3.0", "strong"],
  ["AGPL-3.0-or-later", "strong"],
  ["SSPL-1.0", "strong"],
  ["GPL-2.0 WITH Classpath-exception-2.0", "strong"],
  ["GPL-2.0 WITH Commons-Clause", "strong"],
  ["MIT AND GPL-2.0", "strong"],
  ["mit and gpl-3.0-only", "strong"],
  ["(MIT OR Apache-2.0) AND AGPL-3.0-only", "strong"],
  ["AGPL-3.0-only AND (MIT OR Apache-2.0)", "strong"],
  ["(MIT AND AGPL-3.0-only) OR (Apache-2.0 AND GPL-3.0-only)", "strong"],
  ["((MIT OR Apache-2.0) AND (GPL-2.0 OR SSPL-1.0))", "strong"],
  ["MPL-2.0 AND GPL-3.0-only", "strong"],
  ["GPL-3.0 / MIT", "strong"],
  ["(MIT OR AGPL-3.0", "strong"],
  ["Apache-2.0+", "permissive"],
  ["MIT OR Apache-2.0+", "permissive"],
  ["MPL-2.0+", "weak"],
  ["MIT OR UNLICENSED", "permissive"],
  ["Unknown OR MIT", "permissive"],
  ["MIT OR UNLICENSED OR GPL-3.0-only", "permissive"],
  ["MIT AND UNLICENSED", "denied"],
  ["UNLICENSED OR GPL-3.0-only", "denied"],
  ["UNLICENSED AND GPL-3.0-only", "strong"],
  ["CC-BY-4.0+", "denied"],
  ["CC-BY-4.0", "denied"],
  ["BlueOak-1.0.0", "denied"],
  ["EUPL-1.2", "denied"],
  ["BUSL-1.1", "denied"],
  ["MPL-1.1", "denied"],
  ["LGPL-2.0-only", "denied"],
  ["MIT AND CC-BY-4.0", "denied"],
  ["GPL-3.0-only AND CC-BY-4.0", "strong"],
  ["GPL-3.0-only OR CC-BY-4.0", "denied"],
  ["Unknown", "denied"],
  ["UNLICENSED", "denied"],
  ["SEE LICENSE IN LICENSE.md", "denied"],
  ["", "denied"],
  ["   ", "denied"],
  ["(MIT", "denied"],
  ["MIT AND", "denied"],
  ["Apache-2.0 WITH Commons-Clause", "denied"],
  ["MIT WITH anything", "denied"],
  ["Apache-2.0 WITH", "denied"],
];

for (const [expression, expected] of cases) {
  test(`${JSON.stringify(expression)} is ${expected}`, () => {
    assert.equal(classifyAllowed(expression, allowed), expected);
  });
}

test("a strong copyleft license fails even when the allow-list names it", () => {
  for (const id of ["GPL-3.0-only", "AGPL-3.0-only", "SSPL-1.0"]) {
    assert.equal(classifyAllowed(id, [...allowed, id]), "strong");
  }
});

test("a strong copyleft id with a plus fails even when its base id is allowed", () => {
  assert.equal(classifyAllowed("GPL-3.0+", [...allowed, "GPL-3.0"]), "strong");
  assert.equal(classifyAllowed("AGPL-3.0+", [...allowed, "AGPL-3.0"]), "strong");
});

test("MPL and LGPL are refused when the allow-list does not name them", () => {
  for (const id of ["MPL-2.0", "LGPL-2.1-only", "LGPL-2.1", "LGPL-3.0+"]) {
    assert.equal(classifyAllowed(id, ["MIT"]), "denied");
  }
});

test("cargo licenses read a slash as OR, as cargo-deny does", () => {
  assert.equal(cargoLicense("MIT/Apache-2.0"), "MIT OR Apache-2.0");
  assert.equal(cargoLicense("Apache-2.0 / MIT"), "Apache-2.0 OR MIT");
  assert.equal(cargoLicense(null), "");
  assert.equal(classifyAllowed(cargoLicense("MIT/Apache-2.0"), allowed), "permissive");
  assert.equal(classifyAllowed(cargoLicense("GPL-3.0/MIT"), allowed), "permissive");
  assert.equal(classifyAllowed(cargoLicense("GPL-3.0/AGPL-3.0"), allowed), "strong");
  assert.equal(classifyAllowed(cargoLicense("MPL-2.0/LGPL-3.0"), allowed), "weak");
});

test("a package's license is read from license, then from the legacy licenses list", () => {
  assert.equal(packageLicense({ license: "MIT" }), "MIT");
  assert.equal(packageLicense({ license: " (MIT OR Apache-2.0) " }), "(MIT OR Apache-2.0)");
  assert.equal(packageLicense({ license: { type: "ISC" } }), "ISC");
  assert.equal(packageLicense({ licenses: [{ type: "MIT" }] }), "MIT");
  assert.equal(packageLicense({ licenses: [{ type: "MIT" }, { type: "GPL-2.0" }] }), "(MIT) OR (GPL-2.0)");
  assert.equal(packageLicense({ licenses: [{ type: "MIT" }, {}] }), "");
  assert.equal(packageLicense({}), "");
  assert.equal(packageLicense(null), "");
  assert.equal(classifyAllowed(packageLicense({}), allowed), "denied");
});

test("sanitize removes newlines and control characters", () => {
  assert.equal(sanitize("GPL\n::error::fake"), "GPL ::error::fake");
  assert.equal(sanitize("a\r\n\tb\u0007c d\u0085e"), "a b c d e");
  assert.equal(sanitize(undefined), "");
});

test("backend/deny.toml has one readable allow-list without strong copyleft", () => {
  const list = denyAllowList(readFileSync(new URL("../../backend/deny.toml", import.meta.url), "utf8"));
  assert.ok(list.includes("MIT"));
  assert.ok(list.includes("0BSD"));
  assert.ok(list.every((id) => classifyAllowed(id, list) !== "strong"));
});

test("allow-list is read from the [licenses] section of deny.toml", () => {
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
