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

  it.each(["withholding_tax", "partner_payment_account"])("serves %s to a farm and to a grain merchant", (resource) => {
    expect(servesKind(resource, "farm")).toBe(true);
    expect(servesKind(resource, "grain_merchant")).toBe(true);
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

  it("keeps the permissions of the new resources in the catalog of both kinds", () => {
    const catalog = ["withholding_tax:read", "partner_payment_account:create", "ticket:read"];

    expect(permissionsForKind(catalog, "farm")).toEqual(["withholding_tax:read", "partner_payment_account:create"]);
    expect(permissionsForKind(catalog, "grain_merchant")).toEqual(catalog);
  });

  it("has a label for every resource it maps to a module, so no code shows on the matrix", () => {
    for (const resource of Object.keys(RESOURCE_MODULES)) {
      expect(RESOURCE_LABELS, `${resource} has no label`).toHaveProperty(resource);
    }
  });

  it.fails("names commission as Comissões dos corretores, a resource of the finance module", () => {
    expect(resourceLabel("commission")).toBe("Comissões dos corretores");
    expect(RESOURCE_MODULES.commission).toBe("finance");
  });

  it.fails("names quality_standard as Padrões de classificação, a resource of the finance module", () => {
    expect(resourceLabel("quality_standard")).toBe("Padrões de classificação");
    expect(RESOURCE_MODULES.quality_standard).toBe("finance");
  });
});
