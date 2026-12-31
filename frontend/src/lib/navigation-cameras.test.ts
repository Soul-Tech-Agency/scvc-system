import { describe, expect, it } from "vitest";

import type { Membership } from "@/lib/permissions";

import { homeHref, visibleNavigation } from "./navigation";

const owner: Membership = { role: "owner", permissions: [] };
const watcher: Membership = {
  role: "restricted",
  permissions: ["camera:watch"],
  effective_permissions: ["camera:read", "camera:watch"],
};
const CATALOG = ["partner:read", "camera:read", "camera:watch"];

function groups(kind: "farm" | "grain_merchant", membership: Membership, catalog: readonly string[] | null) {
  return visibleNavigation(kind, membership, undefined, { catalog }).map((section) => [
    section.label,
    section.items.map((item) => item.href),
  ]);
}

describe("the entry Câmeras", () => {
  it("sits in Monitoramento after Equipe and before Cadastros, for both kinds, when the catalog lists the cameras", () => {
    for (const kind of ["farm", "grain_merchant"] as const) {
      const labels = groups(kind, owner, CATALOG).map(([label]) => label);
      expect(labels.slice(labels.indexOf("Equipe"), labels.indexOf("Equipe") + 3)).toEqual([
        "Equipe",
        "Monitoramento",
        "Cadastros",
      ]);
      expect(groups(kind, owner, CATALOG)).toContainEqual(["Monitoramento", ["/cameras"]]);
    }
  });

  it("shows to a member who holds Assistir only, through the effective permissions", () => {
    expect(groups("farm", watcher, CATALOG)).toContainEqual(["Monitoramento", ["/cameras"]]);
  });

  it("is hidden, even for an owner, while the catalog has no camera code, has not loaded, or failed", () => {
    for (const catalog of [["partner:read"], null]) {
      expect(groups("grain_merchant", owner, catalog).map(([label]) => label)).not.toContain("Monitoramento");
      expect(groups("farm", watcher, catalog).map(([label]) => label)).not.toContain("Monitoramento");
    }
  });

  it("is hidden without a camera permission", () => {
    const reader: Membership = { role: "restricted", permissions: ["partner:read"], effective_permissions: ["partner:read"] };
    expect(groups("farm", reader, CATALOG).map(([label]) => label)).not.toContain("Monitoramento");
  });

  it("lands a member who only watches the cameras on them", () => {
    expect(homeHref("farm", watcher, undefined, { catalog: CATALOG })).toBe("/cameras");
  });
});
