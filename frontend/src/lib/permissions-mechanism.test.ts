import { describe, expect, it } from "vitest";

import {
  MODULE_KINDS,
  RESOURCE_HINTS,
  actionLabel,
  permissionsForKind,
  resourceHint,
  servesKind,
} from "./permissions";

describe("the mechanisms of the permissions matrix (6.10)", () => {
  it("serves the third round's modules to the kinds of the design system", () => {
    expect(MODULE_KINDS.tasks).toEqual(["farm", "grain_merchant"]);
    expect(MODULE_KINDS.staff).toEqual(["farm", "grain_merchant"]);
    expect(MODULE_KINDS.procurement).toEqual(["farm", "grain_merchant"]);
    expect(MODULE_KINDS.farming).toEqual(["farm"]);
    expect(MODULE_KINDS.drying).toEqual(["grain_merchant"]);
  });

  it("lets a resource narrow its module's kinds, the narrower winning", () => {
    const narrowed = { receiving_capacity: ["grain_merchant"] as const };
    expect(servesKind("receiving_capacity", "farm", narrowed)).toBe(false);
    expect(servesKind("receiving_capacity", "grain_merchant", narrowed)).toBe(true);
    expect(servesKind("ticket", "farm", { ticket: ["farm", "grain_merchant"] })).toBe(false);
    expect(servesKind("brand_new", "farm", narrowed)).toBe(true);
  });

  it("keeps a resource with no override as its module says", () => {
    expect(permissionsForKind(["commission:read", "freight:update"], "farm")).toEqual(["commission:read", "freight:update"]);
  });

  it("leaves out the resources that only served removed screens, for both kinds", () => {
    const hidden = ["drying_cost:read", "dryer:create", "drying_shift:update", "quality_standard:read"];
    const kept = ["receiving_capacity:read", "harvest_closing:create", "finance_report:read"];

    expect(permissionsForKind([...hidden, ...kept], "grain_merchant")).toEqual(kept);
    expect(permissionsForKind([...hidden, ...kept], "farm")).toEqual(["finance_report:read"]);
  });

  it("keeps a hidden permission only for who already has it, code by code", () => {
    const catalog = ["dryer:create", "dryer:read", "quality_standard:read", "quality_standard:update", "partner:read"];
    const held = ["dryer:read", "quality_standard:update"];

    expect(permissionsForKind(catalog, "grain_merchant", held)).toEqual([...held, "partner:read"]);
    expect(permissionsForKind(catalog, "farm", held)).toEqual(["quality_standard:update", "partner:read"]);
  });

  it("gives a hint line only to a resource that has one", () => {
    const hints = { purchase_request: "Pedir e acompanhar. Remover cancela o pedido. Não mostra preços." };
    expect(resourceHint("purchase_request", hints)).toBe(
      "Pedir e acompanhar. Remover cancela o pedido. Não mostra preços.",
    );
    expect(resourceHint("partner", hints)).toBeNull();
    expect(resourceHint("toString")).toBeNull();
    expect(resourceHint("quote")).toBe(
      "Preços das lojas e a compra. Editar também escolhe a loja, marca a compra e a desfaz. Dê Ver junto.",
    );
    expect(resourceHint("purchase_approval")).toBe(
      "Criar aprova ou não aprova a compra. Dê Ver em Pedidos de compra junto.",
    );
    expect(resourceHint("finance_report")).toBe(
      "Inclui o fechamento de safra e os cards do dashboard que usam esses números. Pelo assistente, inclui também os totais das categorias da folha (salários e encargos). Quem vê Contas a pagar vê ali o salário de cada funcionário.",
    );
    expect(Object.keys(RESOURCE_HINTS)).toEqual(["movement", "stock_entry_exit", "input_receipt", "purchase_request", "quote", "purchase_approval", "field_application", "routine", "payroll_summary", "camera", "printable_form", "finance_report"]);
  });

  it("names the third action Cancelar for the payments to employees", () => {
    expect(actionLabel("employee_payment", "delete")).toBe("Cancelar");
    expect(actionLabel("integration_key", "delete")).toBe("Revogar");
    expect(actionLabel("partner", "delete")).toBe("Remover");
  });
});
