import { describe, expect, it } from "vitest";

import { hasPermission } from "./permissions";

describe("hasPermission", () => {
  it("is true for an owner", () => {
    expect(
      hasPermission({ role: "owner", permissions: [] }, "partner:create"),
    ).toBe(true);
  });

  it("is true for a restricted member holding the permission", () => {
    expect(
      hasPermission(
        { role: "restricted", permissions: ["partner:create"] },
        "partner:create",
      ),
    ).toBe(true);
  });

  it("is false otherwise", () => {
    expect(
      hasPermission(
        { role: "restricted", permissions: ["partner:read"] },
        "partner:create",
      ),
    ).toBe(false);
    expect(hasPermission(null, "partner:read")).toBe(false);
  });
});
