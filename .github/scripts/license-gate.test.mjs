import assert from "node:assert/strict";
import { test } from "node:test";
import { classify, sanitize } from "./license-classify.mjs";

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
