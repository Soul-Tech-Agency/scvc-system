import { describe, expect, it } from "vitest";

import {
  RESOURCE_LABELS,
  RESOURCE_MODULES,
  permissionLines,
  permissionsForKind,
  resourceLabel,
  servesKind,
} from "./permissions";

describe("the resources of the batch 1 in the permission matrix", () => {
  it.each([
    ["withholding_tax", "Impostos retidos", "finance"],
    ["partner_payment_account", "Contas para pagamento dos parceiros", "party"],
  ])("names %s as %s and puts it in the %s module", (resource, label, module) => {
    expect(resourceLabel(resource)).toBe(label);
    expect(RESOURCE_MODULES[resource]).toBe(module);
  });

  it("serves partner_payment_account to a farm and to a grain merchant", () => {
    expect(servesKind("partner_payment_account", "farm")).toBe(true);
    expect(servesKind("partner_payment_account", "grain_merchant")).toBe(true);
  });

  it.each(["board_price", "purchase", "withholding_tax", "receiving_capacity", "harvest_closing"])(
    "serves %s to a grain merchant only",
    (resource) => {
      expect(servesKind(resource, "farm")).toBe(false);
      expect(servesKind(resource, "grain_merchant")).toBe(true);
    },
  );

  it("offers a farm to see its withdrawals, but not to change their fee", () => {
    const catalog = ["withdrawal:read", "withdrawal:update"];

    expect(permissionsForKind(catalog, "farm")).toEqual(["withdrawal:read"]);
    expect(permissionsForKind(catalog, "grain_merchant")).toEqual(catalog);
  });

  it("writes the lines of a member's permissions with the action words of the matrix", () => {
    expect(
      permissionLines([
        "withholding_tax:read",
        "withholding_tax:update",
        "partner_payment_account:read",
        "partner_payment_account:create",
        "partner_payment_account:update",
        "partner_payment_account:delete",
      ]),
    ).toEqual([
      "Impostos retidos: Ver, Editar",
      "Contas para pagamento dos parceiros: Ver, Criar, Editar, Remover",
    ]);
  });

  it("keeps the permissions of the new resources in the catalog of the kinds that serve them", () => {
    const catalog = ["withholding_tax:read", "partner_payment_account:create", "ticket:read"];

    expect(permissionsForKind(catalog, "farm")).toEqual(["partner_payment_account:create"]);
    expect(permissionsForKind(catalog, "grain_merchant")).toEqual(catalog);
  });

  it("has a label for every resource it maps to a module, so no code shows on the matrix", () => {
    for (const resource of Object.keys(RESOURCE_MODULES)) {
      expect(RESOURCE_LABELS, `${resource} has no label`).toHaveProperty(resource);
    }
  });

  it("names commission as Comissões dos corretores, a resource of the finance module", () => {
    expect(resourceLabel("commission")).toBe("Comissões dos corretores");
    expect(RESOURCE_MODULES.commission).toBe("finance");
  });

  it("names quality_standard as Padrões de classificação, a resource of the finance module", () => {
    expect(resourceLabel("quality_standard")).toBe("Padrões de classificação");
    expect(RESOURCE_MODULES.quality_standard).toBe("finance");
  });
});
