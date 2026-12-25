import { describe, expect, it } from "vitest";

import {
  RESOURCE_MODULES,
  permissionLines,
  permissionsForKind,
  resourceLabel,
} from "./permissions";

describe("the resources of the third round in the permission matrix", () => {
  it.each([
    ["employee_payment", "Pagamentos a funcionários", "finance"],
    ["sector", "Áreas e setores", "tasks"],
    ["task", "Tarefas", "tasks"],
    ["observation", "Vistoria e observações", "tasks"],
    ["routine", "Rotinas", "tasks"],
    ["employee", "Funcionários", "staff"],
    ["time_punch", "Ponto", "staff"],
    ["purchase_request", "Pedidos de compra", "procurement"],
    ["quote", "Cotações e compra", "procurement"],
    ["purchase_approval", "Aprovação de compras", "procurement"],
    ["drying_cost", "Custo da secagem", "drying"],
    ["dryer", "Secadores e silos", "drying"],
    ["drying_shift", "Turnos de secagem", "drying"],
  ])("names %s as %s and puts it in the %s module", (resource, label, module) => {
    expect(resourceLabel(resource)).toBe(label);
    expect(RESOURCE_MODULES[resource]).toBe(module);
  });

  it("hides the drying rows and keeps the procurement and staff rows", () => {
    const catalog = [
      "drying_cost:read",
      "dryer:read",
      "drying_shift:create",
      "purchase_request:read",
      "employee:read",
      "discount_alias:update",
    ];

    expect(permissionsForKind(catalog, "farm")).toEqual(["purchase_request:read", "employee:read"]);
    expect(permissionsForKind(catalog, "grain_merchant")).toEqual([
      "purchase_request:read",
      "employee:read",
      "discount_alias:update",
    ]);
  });

  it("writes the lines with the action words of the matrix", () => {
    expect(
      permissionLines([
        "employee_payment:read",
        "employee_payment:delete",
        "purchase_approval:create",
        "discount_alias:update",
      ]),
    ).toEqual([
      "Pagamentos a funcionários: Ver, Cancelar",
      "Aprovação de compras: Criar",
      "Descontos da balança: Editar",
    ]);
  });
});
