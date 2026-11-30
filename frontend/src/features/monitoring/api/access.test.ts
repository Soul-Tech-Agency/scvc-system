import { describe, expect, it } from "vitest";

import { aCatalog } from "../test/factories";
import { cameraFeature, canWithMembership, effectivePermissions, impliedBy, parsePermissionCatalog } from "./access";

describe("parsePermissionCatalog (ADR 0033 D17.1)", () => {
  it("reads the codes, the implication map and the not-configured list", () => {
    const catalog = parsePermissionCatalog(aCatalog({ cameras: "not_configured" }));
    expect(catalog.implied).toEqual({ "camera:watch": ["camera:read"] });
    expect(catalog.notConfigured).toContain("camera:watch");
    expect(impliedBy(catalog, "camera:read")).toEqual(["camera:watch"]);
  });

  it("tells the three states of the feature", () => {
    expect(cameraFeature(parsePermissionCatalog(aCatalog({ cameras: "off" })))).toBe("off");
    expect(cameraFeature(parsePermissionCatalog(aCatalog({ cameras: "not_configured" })))).toBe("not_configured");
    expect(cameraFeature(parsePermissionCatalog(aCatalog({ cameras: "on" })))).toBe("on");
  });

  it("falls back to no implication and no badge for an older answer", () => {
    const catalog = parsePermissionCatalog(aCatalog({ cameras: "legacy" }));
    expect(catalog.implied).toEqual({});
    expect(catalog.notConfigured).toEqual([]);
    expect(cameraFeature(catalog)).toBe("on");
  });
});

describe("effective permissions (ADR 0033 D17.2)", () => {
  it("reads effective_permissions, never re-deriving the rule", () => {
    const member = { role: "restricted", permissions: ["camera:watch"], effective_permissions: ["camera:read", "camera:watch"] };
    expect(canWithMembership(member, "camera:read")).toBe(true);
    expect(canWithMembership({ role: "restricted", permissions: ["camera:read"], effective_permissions: ["camera:read"] }, "camera:watch")).toBe(false);
  });

  it("falls back to permissions for an older answer, and owners hold everything", () => {
    expect(effectivePermissions({ role: "restricted", permissions: ["camera:watch"] })).toEqual(["camera:watch"]);
    expect(canWithMembership({ role: "restricted", permissions: ["camera:watch"] }, "camera:read")).toBe(false);
    expect(canWithMembership({ role: "owner", permissions: [], effective_permissions: [] }, "camera:delete")).toBe(true);
    expect(canWithMembership(null, "camera:read")).toBe(false);
  });
});
