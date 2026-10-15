import { describe, expect, it } from "vitest";

import {
  actionLabel,
  hasPermission,
  parsePermission,
  resourceLabel,
} from "./permissions";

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

describe("labels", () => {
  it("names resources in pt-BR and shows an unknown one as its code", () => {
    expect(resourceLabel("partner")).toBe("Parceiros");
    expect(resourceLabel("finance_report")).toBe("Relatórios financeiros");
    expect(resourceLabel("new_thing")).toBe("new_thing");
  });

  it("names actions, with Revogar for integration keys", () => {
    expect(actionLabel("partner", "read")).toBe("Ver");
    expect(actionLabel("partner", "create")).toBe("Criar");
    expect(actionLabel("partner", "update")).toBe("Editar");
    expect(actionLabel("partner", "delete")).toBe("Remover");
    expect(actionLabel("integration_key", "delete")).toBe("Revogar");
  });

  it("parses a permission code", () => {
    expect(parsePermission("stock_balance:read")).toEqual({
      resource: "stock_balance",
      action: "read",
    });
    expect(parsePermission("partner:approve")).toBe(null);
    expect(parsePermission("partner")).toBe(null);
  });
});

describe("resource labels of the design system (6.10)", () => {
  it.each([
    ["company", "Dados da companhia"],
    ["member", "Membros"],
    ["partner", "Parceiros"],
    ["integration_key", "Chaves de integração"],
    ["product", "Produtos"],
    ["harvest", "Safras"],
    ["movement", "Movimentos"],
    ["stock_balance", "Saldos de estoque"],
    ["request_record", "Registros de requisições"],
    ["change_record", "Registros de alterações"],
    ["scale", "Balanças"],
    ["ticket", "Tickets"],
    ["participant_alias", "Participantes da balança"],
    ["product_alias", "Produtos da balança"],
    ["discount_alias", "Descontos da balança"],
    ["account", "Contas e caixa"],
    ["transaction", "Lançamentos"],
    ["title", "Contas a pagar e a receber"],
    ["settlement", "Baixas"],
    ["contract", "Contratos"],
    ["fixation", "Fixações"],
    ["contract_link", "Ligações entre contratos"],
    ["purchase", "Compras de grão"],
    ["sale", "Vendas"],
    ["board_price", "Lousa"],
    ["freight", "Fretes"],
    ["withdrawal", "Retiradas"],
    ["input_purchase", "Compras de insumos"],
    ["category", "Categorias"],
    ["finance_report", "Relatórios financeiros"],
  ])("names %s as %s", (resource, label) => {
    expect(resourceLabel(resource)).toBe(label);
  });

  it.each([
    ["invoice", "Notas fiscais"],
    ["tax_rule", "Regras fiscais"],
    ["tax_profile", "Perfis fiscais de cliente"],
    ["partner_tax_profile", "Perfis fiscais dos parceiros"],
    ["product_tax", "Dados fiscais dos produtos"],
  ])("names the fiscal resource %s as %s", (resource, label) => {
    expect(resourceLabel(resource)).toBe(label);
  });

  it("builds the label of a permission as the action then the resource", () => {
    expect(`${actionLabel("partner", "read")} ${resourceLabel("partner")}`).toBe("Ver Parceiros");
    expect(`${actionLabel("integration_key", "delete")} ${resourceLabel("integration_key")}`).toBe(
      "Revogar Chaves de integração",
    );
  });

  it("parses a code whose resource has underscores, and refuses empty parts", () => {
    expect(parsePermission("partner_tax_profile:update")).toEqual({
      resource: "partner_tax_profile",
      action: "update",
    });
    expect(parsePermission(":read")).toBe(null);
    expect(parsePermission("partner:")).toBe(null);
    expect(parsePermission("")).toBe(null);
  });
});
