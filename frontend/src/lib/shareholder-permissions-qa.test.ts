import { describe, expect, it } from "vitest";

import { permissionCountText } from "@/features/party/components/member-labels";

import { NAV_ITEMS, activeNavHref, visibleNavigation } from "./navigation";
import {
  hasPermission,
  isOwnerGrantedPermission,
  permissionLines,
  permissionsForKind,
  servesKind,
} from "./permissions";

const owner = { role: "owner" as const, permissions: [] };
const restricted = (...permissions: string[]) => ({ role: "restricted" as const, permissions });

function financeLabels(kind: "farm" | "grain_merchant", membership: ReturnType<typeof restricted> | typeof owner) {
  return (
    visibleNavigation(kind, membership)
      .find((section) => section.label === "Financeiro")
      ?.items.map((item) => item.label) ?? []
  );
}

describe("menu entry Posição dos sócios (SOC-12)", () => {
  it("is kept for who has shareholder_account:read and no partner:read", () => {
    expect(financeLabels("grain_merchant", restricted("shareholder_account:read"))).toEqual(["Posição dos sócios"]);
  });

  it("is out of the menu for everyone else", () => {
    expect(financeLabels("grain_merchant", owner)).not.toContain("Posição dos sócios");
    expect(financeLabels("grain_merchant", restricted("shareholder_account:read", "partner:read"))).toEqual([]);
    expect(financeLabels("grain_merchant", restricted("title:read"))).not.toContain("Posição dos sócios");
    expect(financeLabels("farm", restricted("shareholder_account:read"))).not.toContain("Posição dos sócios");
  });

  it("marks its entry on the position page for who has no partner:read", () => {
    const menu = visibleNavigation("grain_merchant", restricted("shareholder_account:read")).flatMap((section) => section.items);
    expect(activeNavHref("/parceiros/0c000000-0000-4000-8000-000000000001/posicao", menu)).toBe(
      "/financeiro/posicao-de-socios",
    );
  });

  it("lights Parceiros on the position of a sócio", () => {
    expect(activeNavHref("/parceiros/0c000000-0000-4000-8000-000000000001/posicao", NAV_ITEMS)).toBe("/parceiros");
  });
});

describe("the sócio permissions and the generic permission helpers", () => {
  it("are owner-granted, like shared_account:use, and nothing else is", () => {
    expect(isOwnerGrantedPermission("shareholder_account:read")).toBe(true);
    expect(isOwnerGrantedPermission("shareholder_account:post")).toBe(true);
    expect(isOwnerGrantedPermission("shared_account:use")).toBe(true);
    expect(isOwnerGrantedPermission("partner:read")).toBe(false);
    expect(isOwnerGrantedPermission("shareholder_account:delete")).toBe(false);
  });

  it("are not listed as a resource line, only as their own lines", () => {
    expect(permissionLines(["shareholder_account:read"])).toEqual(["Ver conta corrente de sócios"]);
    expect(permissionLines(["shareholder_account:read"]).join(" ")).not.toMatch(/shareholder_account/);
  });

  it("count one each in the members list", () => {
    expect(permissionCountText("restricted", ["shareholder_account:read"])).toBe("1 permissão");
    expect(permissionCountText("restricted", ["partner:read", "shareholder_account:read", "shareholder_account:post"])).toBe(
      "3 permissões",
    );
  });

  it("are not implied by anything: the owner has them, a restricted member only when granted", () => {
    expect(hasPermission(owner, "shareholder_account:read")).toBe(true);
    expect(hasPermission(restricted("title:read", "partner:read"), "shareholder_account:read")).toBe(false);
    expect(hasPermission(restricted("shareholder_account:post"), "shareholder_account:read")).toBe(false);
  });

  it("keep the other kind filters intact: extras and unknown codes stay, farm-only resources go", () => {
    const catalog = [
      "partner:read",
      "camera:read",
      "camera:watch",
      "shared_account:use",
      "withdrawal:read",
      "purchase:read",
      "shareholder_account:read",
      "unknown",
      "new_thing:read",
    ];
    expect(permissionsForKind(catalog, "grain_merchant")).toEqual(catalog);
    expect(permissionsForKind(catalog, "farm")).toEqual([
      "partner:read",
      "camera:read",
      "camera:watch",
      "shared_account:use",
      "withdrawal:read",
      "unknown",
      "new_thing:read",
    ]);
  });

  it("serves the resource only to a cerealista", () => {
    expect(servesKind("shareholder_account", "grain_merchant")).toBe(true);
    expect(servesKind("shareholder_account", "farm")).toBe(false);
  });
});
