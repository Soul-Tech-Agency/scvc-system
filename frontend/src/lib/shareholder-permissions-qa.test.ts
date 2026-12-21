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

describe("menu entry Posição dos sócios (AC-22, AC-23)", () => {
  it("is shown to the owner of a cerealista, between Relatório de gastos and Configurações", () => {
    const labels = financeLabels("grain_merchant", owner);
    expect(labels).toContain("Posição dos sócios");
    expect(labels.indexOf("Posição dos sócios")).toBe(labels.indexOf("Relatório de gastos") + 1);
    expect(labels.indexOf("Configurações")).toBe(labels.indexOf("Posição dos sócios") + 1);
  });

  it("is shown with the read permission and hidden without it, with post alone, or with title:read alone", () => {
    expect(financeLabels("grain_merchant", restricted("shareholder_account:read"))).toEqual(["Posição dos sócios"]);
    expect(financeLabels("grain_merchant", restricted("shareholder_account:post"))).not.toContain("Posição dos sócios");
    expect(financeLabels("grain_merchant", restricted("title:read"))).not.toContain("Posição dos sócios");
  });

  it("is hidden on a farm even for the owner or with the permission", () => {
    expect(financeLabels("farm", owner)).not.toContain("Posição dos sócios");
    expect(financeLabels("farm", restricted("shareholder_account:read"))).not.toContain("Posição dos sócios");
  });

  it("stays active on the detail route", () => {
    expect(activeNavHref("/financeiro/posicao-de-socios/0c000000-0000-4000-8000-000000000001", NAV_ITEMS)).toBe(
      "/financeiro/posicao-de-socios",
    );
  });

  it("does not change what the other finance permissions see", () => {
    expect(financeLabels("grain_merchant", restricted("finance_report:read"))).toEqual([
      "Resumo por categoria",
      "Relatório de gastos",
    ]);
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
      "unknown",
      "new_thing:read",
    ]);
  });

  it("serves the resource only to a cerealista", () => {
    expect(servesKind("shareholder_account", "grain_merchant")).toBe(true);
    expect(servesKind("shareholder_account", "farm")).toBe(false);
  });
});
