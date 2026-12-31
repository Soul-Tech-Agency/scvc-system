import { existsSync, readFileSync, readdirSync } from "node:fs";
import { resolve } from "node:path";

import { describe, expect, it } from "vitest";

import { permissionLabel } from "./permissions";

const CRATES = resolve(process.cwd(), "../backend/crates");

function permissionsIn(path: string): string[] {
  const source = readFileSync(path, "utf8");
  if (!source.includes("const PERMISSIONS")) return [];
  const list = /const PERMISSIONS: &\[&str\] = &\[([^\]]*)\]/.exec(source);
  if (!list) throw new Error(`${path}: PERMISSIONS is written in a way this test does not read`);
  return [...list[1].matchAll(/"([^"]+)"/g)].map((match) => match[1]);
}

describe("the permissions of the server", () => {
  it("all have a name on the screen", () => {
    const codes = readdirSync(CRATES)
      .map((name) => resolve(CRATES, name, "src/lib.rs"))
      .filter((path) => existsSync(path))
      .flatMap(permissionsIn);

    expect(codes).toContain("ticket:read");
    expect(
      codes.filter((code) => permissionLabel(code).includes(code.split(":")[0])),
      "without a name in lib/permissions.ts",
    ).toEqual([]);
  });
});
