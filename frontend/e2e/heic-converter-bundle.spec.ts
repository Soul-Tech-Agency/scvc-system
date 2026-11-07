import { createHash } from "node:crypto";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

import { expect, test } from "@playwright/test";

// Post-build check for the LGPL converter: it must stay a separate, replaceable file and never be
// merged into the Next.js output. Playwright's webServer runs `pnpm build` first, so .next/ is the
// build under test (with a reused local server, rebuild before running this spec).
const ROOT = join(__dirname, "..");
const CONVERTER_URL = "/vendor/heic-to/1.6.7/heic-to.js";
const PACKAGE_FILE = join(ROOT, "node_modules", "heic-to", "dist", "csp", "heic-to.js");
const MARKERS = ["heif_context_alloc", "Can't convert canvas to blob."];

function scriptsUnder(dir: string): string[] {
  return readdirSync(dir, { recursive: true, encoding: "utf8" })
    .filter((name) => name.endsWith(".js"))
    .map((name) => join(dir, name));
}

function sha256(data: Buffer | string): string {
  return createHash("sha256").update(data).digest("hex");
}

test.describe("HEIC converter bundle boundary", () => {
  test.beforeEach(({}, testInfo) => {
    test.skip(testInfo.project.name !== "desktop", "build output is the same for every viewport");
  });

  test("keeps heic-to out of every Next.js chunk", () => {
    const scripts = [...scriptsUnder(join(ROOT, ".next", "static")), ...scriptsUnder(join(ROOT, ".next", "server"))];
    expect(scripts.length).toBeGreaterThan(0);

    const offenders = scripts.filter((file) => {
      const text = readFileSync(file, "utf8");
      return MARKERS.some((marker) => text.includes(marker));
    });
    expect(offenders).toEqual([]);
  });

  test("serves the unmodified heic-to file at its fixed address", async ({ request }) => {
    const response = await request.get(CONVERTER_URL);
    expect(response.status()).toBe(200);
    expect(response.headers()["content-type"]).toMatch(/javascript/);

    const body = await response.body();
    const text = body.toString("utf8");
    for (const marker of MARKERS) expect(text).toContain(marker);
    expect(sha256(body)).toBe(sha256(readFileSync(PACKAGE_FILE)));
  });
});
