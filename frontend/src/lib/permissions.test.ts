import { describe, expect, it } from "vitest";

import {
  ACCOUNTANT_PERMISSIONS,
  RESOURCE_LABELS,
  RESOURCE_MODULES,
  actionLabel,
  hasPermission,
  impliedLockText,
  isOwnerGrantedPermission,
  lockedCodes,
  parsePermission,
  permissionLabel,
  permissionLines,
  permissionsForKind,
  resourceLabel,
  servesKind,
} from "./permissions";

describe("permissionsForKind (Q66)", () => {
  const catalog = [
    "company:update",
    "partner:read",
    "product:read",
    "ticket:read",
    "ticket:update",
    "scale:read",
    "participant_alias:read",
    "product_alias:update",
    "discount_alias:read",
    "account:read",
    "invoice:read",
    "change_record:read",
    "livestock:read",
  ];

  it("hides the scale's permissions from a farm, whose kind the scale does not serve", () => {
    expect(permissionsForKind(catalog, "farm")).toEqual([
      "company:update",
      "partner:read",
      "product:read",
      "account:read",
      "invoice:read",
      "change_record:read",
      "livestock:read",
    ]);
  });

  it("keeps every permission for a grain merchant", () => {
    expect(permissionsForKind(catalog, "grain_merchant")).toEqual(catalog);
  });

  it("keeps a resource of an unknown module, shown with its code", () => {
    expect(servesKind("livestock", "farm")).toBe(true);
    expect(servesKind("ticket", "farm")).toBe(false);
    expect(servesKind("ticket", "grain_merchant")).toBe(true);
  });

  it("shows each contract of sócio or service only to a grain merchant, and the fields only to a farm", () => {
    const merchant = ["partner_contract:read", "service_contract:read", "service_statement:read"];
    const farm = ["field:read", "field_application:read", "field_harvest:read", "field_cost:read"];
    expect(permissionsForKind([...merchant, ...farm], "grain_merchant")).toEqual(merchant);
    expect(permissionsForKind([...merchant, ...farm], "farm")).toEqual(farm);
  });

  it("hides the receiving capacity from a farm, although finance serves both kinds", () => {
    expect(servesKind("receiving_capacity", "farm")).toBe(false);
    expect(servesKind("receiving_capacity", "grain_merchant")).toBe(true);
    expect(servesKind("finance_report", "farm")).toBe(true);
  });
});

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

  it("names the two codes of each person's pay", () => {
    expect(permissionLabel("title_without_salary:read")).toBe("Ver Contas a pagar e a receber, sem os salários");
    expect(permissionLabel("salary:read")).toBe("Ver Salário de cada pessoa");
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
    ["partner_payment_account", "Contas para pagamento dos parceiros"],
    ["integration_key", "Chaves de integração"],
    ["product", "Produtos"],
    ["harvest", "Safras"],
    ["movement", "Movimentos"],
    ["stock_entry_exit", "Entradas e saídas de estoque"],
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
    ["partner_contract", "Contratos de sócios"],
    ["service_contract", "Contratos de prestação de serviço"],
    ["service_statement", "Medições dos contratos de serviço"],
    ["fixation", "Fixações"],
    ["contract_link", "Ligações entre contratos"],
    ["purchase", "Compras de grão"],
    ["sale", "Vendas"],
    ["board_price", "Lousa"],
    ["freight", "Fretes"],
    ["withdrawal", "Retiradas"],
    ["input_purchase", "Compras de insumos"],
    ["input_receipt", "Receber insumos"],
    ["category", "Categorias"],
    ["finance_report", "Relatórios financeiros"],
    ["receiving_capacity", "Capacidade de recebimento"],
    ["withholding_tax", "Impostos retidos"],
  ])("names %s as %s", (resource, label) => {
    expect(resourceLabel(resource)).toBe(label);
  });

  it.each([
    ["invoice", "Notas fiscais"],
    ["invoice_import", "Notas fiscais: importar notas recebidas"],
    ["tax_rule", "Regras fiscais"],
    ["tax_profile", "Perfis fiscais de cliente"],
    ["partner_tax_profile", "Perfis fiscais dos parceiros"],
    ["product_tax", "Dados fiscais dos produtos"],
    ["fiscal_profile", "Perfil fiscal"],
    ["payroll", "Folha"],
    ["payroll_summary", "Custos de pessoal (totais)"],
    ["field", "Talhões, propriedades e plantios"],
    ["field_application", "Aplicações nos talhões"],
    ["field_harvest", "Colheitas dos talhões"],
    ["field_cost", "Custos dos talhões"],
  ])("names the resource %s as %s", (resource, label) => {
    expect(resourceLabel(resource)).toBe(label);
  });

  it("builds the label of a permission as the action then the resource", () => {
    expect(`${actionLabel("partner", "read")} ${resourceLabel("partner")}`).toBe("Ver Parceiros");
    expect(`${actionLabel("integration_key", "delete")} ${resourceLabel("integration_key")}`).toBe(
      "Revogar Chaves de integração",
    );
  });

  it("gives the accountant no removal, no partner data and, outside the fiscal module, only the list of products", () => {
    expect(ACCOUNTANT_PERMISSIONS).toHaveLength(10);
    expect(ACCOUNTANT_PERMISSIONS).toContain("product:read");
    for (const code of ACCOUNTANT_PERMISSIONS.filter((held) => held !== "product:read")) {
      const parsed = parsePermission(code);
      expect(parsed && RESOURCE_MODULES[parsed.resource]).toBe("fiscal");
      expect(parsed?.action).not.toBe("delete");
      expect(parsed?.resource).not.toBe("partner_tax_profile");
    }
  });

  it("knows the module of every resource that has a label", () => {
    expect(Object.keys(RESOURCE_MODULES).sort()).toEqual(Object.keys(RESOURCE_LABELS).sort());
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

describe("Criar ticket manual", () => {
  it("is owner-granted", () => {
    expect(isOwnerGrantedPermission("manual_ticket:create")).toBe(true);
  });

  it("has its own label and line", () => {
    expect(permissionLabel("manual_ticket:create")).toBe("Criar ticket manual");
    expect(permissionLines(["ticket:read", "manual_ticket:create"])).toEqual([
      "Tickets: Ver",
      "Criar ticket manual",
    ]);
  });
});

describe("Aprovar ticket manual", () => {
  it("is owner-granted, with its own label and line", () => {
    expect(isOwnerGrantedPermission("manual_ticket:manage")).toBe(true);
    expect(permissionLabel("manual_ticket:manage")).toBe("Aprovar ticket manual");
    expect(permissionLines(["manual_ticket:manage", "manual_ticket:create"])).toEqual([
      "Criar ticket manual",
      "Aprovar ticket manual",
    ]);
  });
});

describe("Desfazer ticket ligado a nota, contrato ou conta (#173)", () => {
  const code = "linked_ticket:manage";

  it("is owner-granted, with its own label, and its line comes after Aprovar ticket manual", () => {
    expect(isOwnerGrantedPermission(code)).toBe(true);
    expect(permissionLabel(code)).toBe("Desfazer ticket ligado a nota, contrato ou conta");
    expect(permissionLines(["payroll_guide:manage", code, "manual_ticket:manage"])).toEqual([
      "Aprovar ticket manual",
      "Desfazer ticket ligado a nota, contrato ou conta",
      "Registrar as guias de encargos da folha",
    ]);
  });

  it("is kept only for a grain merchant, whose kind the scale serves", () => {
    expect(permissionsForKind([code], "grain_merchant")).toEqual([code]);
    expect(permissionsForKind([code], "farm")).toEqual([]);
  });
});

describe("Registrar as guias de encargos da folha", () => {
  it("is owner-granted, with its own label and line", () => {
    expect(isOwnerGrantedPermission("payroll_guide:manage")).toBe(true);
    expect(permissionLabel("payroll_guide:manage")).toBe("Registrar as guias de encargos da folha");
    expect(permissionLines(["payroll_guide:manage"])).toEqual(["Registrar as guias de encargos da folha"]);
  });
});

describe("Enviar extrato and Conciliar extrato (PER-09)", () => {
  it("are owner-granted, each with its own label and line, on both kinds", () => {
    const codes = ["bank_statement:create", "bank_statement:reconcile"];
    for (const code of codes) expect(isOwnerGrantedPermission(code)).toBe(true);
    expect(codes.map(permissionLabel)).toEqual(["Enviar extrato", "Conciliar extrato"]);
    expect(permissionLines(["bank_statement:reconcile", "account:read", "bank_statement:create"])).toEqual([
      "Contas e caixa: Ver",
      "Enviar extrato",
      "Conciliar extrato",
    ]);
    expect(permissionsForKind(codes, "farm")).toEqual(codes);
    expect(permissionsForKind(codes, "grain_merchant")).toEqual(codes);
  });
});

describe("permissionLines", () => {
  it("writes one line per resource, in the order given, with the actions in pt-BR", () => {
    expect(
      permissionLines([
        "ticket:read",
        "partner:read",
        "ticket:create",
        "integration_key:delete",
        "partner:update",
      ]),
    ).toEqual([
      "Tickets: Ver, Criar",
      "Parceiros: Ver, Editar",
      "Chaves de integração: Revogar",
    ]);
  });

  it("shows an unknown resource by its code and skips what is not a permission", () => {
    expect(permissionLines(["livestock:read", "nonsense", ":read", "partner:approve"])).toEqual([
      "livestock: Ver",
    ]);
  });

  it("is empty without permissions", () => {
    expect(permissionLines([])).toEqual([]);
  });
});

describe("effective permissions", () => {
  it("reads effective_permissions and falls back to permissions on an older answer", () => {
    expect(
      hasPermission({ role: "restricted", permissions: ["camera:watch"], effective_permissions: ["camera:read", "camera:watch"] }, "camera:read"),
    ).toBe(true);
    expect(hasPermission({ role: "restricted", permissions: ["camera:watch"] }, "camera:read")).toBe(false);
    expect(hasPermission({ role: "restricted", permissions: ["camera:watch"] }, "camera:watch")).toBe(true);
  });
});

describe("lockedCodes", () => {
  const implied = { "camera:watch": ["camera:read"] };

  it("locks the implied code while its source is selected, from the map only", () => {
    expect(lockedCodes(implied, ["camera:watch"]).get("camera:read")).toBe("camera:watch");
    expect(lockedCodes(implied, ["camera:read"]).size).toBe(0);
    expect(lockedCodes({}, ["camera:watch"]).size).toBe(0);
    expect(impliedLockText("camera:watch")).toBe("Incluído em “Assistir às câmeras ao vivo”.");
  });

  it("lists an extra permission in the read-only lines", () => {
    expect(permissionLines(["camera:read", "camera:watch"])).toEqual(["Câmeras: Ver", "Assistir às câmeras ao vivo"]);
  });
});

describe("the sócio permissions (#128 S0)", () => {
  it("are labelled, listed after the other lines, and kept only for a cerealista", () => {
    expect(permissionLabel("shareholder_account:read")).toBe("Ver conta corrente de sócios");
    expect(permissionLabel("shareholder_account:post")).toBe("Lançar na conta corrente de sócios");
    expect(
      permissionLines(["shareholder_account:post", "partner:read", "shared_account:use", "shareholder_account:read"]),
    ).toEqual([
      "Parceiros: Ver",
      "Usar conta de outra companhia",
      "Ver conta corrente de sócios",
      "Lançar na conta corrente de sócios",
    ]);
    const catalog = ["partner:read", "shareholder_account:read", "shareholder_account:post", "shared_account:use"];
    expect(permissionsForKind(catalog, "farm")).toEqual(["partner:read", "shared_account:use"]);
    expect(permissionsForKind(catalog, "grain_merchant")).toEqual(catalog);
  });
});

describe("Negociar preço (#97)", () => {
  it("has its own label and line, is not owner-granted, and is kept only for a grain merchant", () => {
    const catalog = ["partner:read", "price:negotiate"];

    expect(permissionLabel("price:negotiate")).toBe("Negociar preço");
    expect(permissionLines(catalog)).toEqual(["Parceiros: Ver", "Negociar preço"]);
    expect(isOwnerGrantedPermission("price:negotiate")).toBe(false);
    expect(permissionsForKind(catalog, "farm")).toEqual(["partner:read"]);
    expect(permissionsForKind(catalog, "grain_merchant")).toEqual(catalog);
  });

  it("is always the owner's, and a restricted member's only when granted", () => {
    expect(hasPermission({ role: "owner", permissions: [] }, "price:negotiate")).toBe(true);
    expect(hasPermission({ role: "restricted", permissions: ["purchase:create"] }, "price:negotiate")).toBe(false);
    expect(hasPermission({ role: "restricted", permissions: ["price:negotiate"] }, "price:negotiate")).toBe(true);
  });
});
