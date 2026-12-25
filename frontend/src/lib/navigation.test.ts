import { CalendarCheck, Scale } from "lucide-react";
import { describe, expect, it } from "vitest";

import type { Membership } from "@/lib/permissions";

import {
  NAV_ITEMS,
  activeNavHref,
  homeHref,
  isActiveHref,
  visibleNavigation,
  type NavItem,
} from "./navigation";

const owner: Membership = { role: "owner", permissions: [] };
const restricted = (...permissions: string[]): Membership => ({
  role: "restricted",
  permissions,
});

function labels(sections: ReturnType<typeof visibleNavigation>) {
  return sections.map((section) => [
    section.label,
    section.items.map((item) => item.label),
  ]);
}

describe("visibleNavigation", () => {
  const STOCK = ["Estoque", ["Saldos", "Dívidas de grão", "Movimentos", "Produtos", "Safras"]];
  const COMMERCIAL = [
    "Comercial",
    ["Contratos", "Compras", "Vendas", "Posição da safra", "Padrões de classificação"],
  ];
  const MERCHANT_COMMERCIAL = [
    "Comercial",
    [
      "Contratos",
      "Lousa",
      "Capacidade de recebimento",
      "Compras",
      "Vendas",
      "Retiradas",
      "Posição da safra",
      "Padrões de classificação",
    ],
  ];
  const FARM_FINANCE = [
    "Financeiro",
    [
      "Contas a pagar",
      "Contas a receber",
      "Contas e caixa",
      "Lançamentos",
      "Fechamento",
      "Compras de insumos",
      "Fretes",
      "Comissões",
      "Pagamentos a funcionários",
      "Categorias",
      "Resumo por categoria",
      "Relatório de gastos",
    ],
  ];
  const FINANCE = [
    "Financeiro",
    [
      "Contas a pagar",
      "Contas a receber",
      "Contas e caixa",
      "Lançamentos",
      "Fechamento",
      "Compras de insumos",
      "Fretes",
      "Impostos retidos",
      "Comissões",
      "Pagamentos a funcionários",
      "Categorias",
      "Resumo por categoria",
      "Relatório de gastos",
      "Posição dos sócios",
      "Configurações",
    ],
  ];
  const FISCAL = [
    "Fiscal",
    ["Notas", "Regras fiscais", "Perfis de cliente", "NCM dos produtos", "Perfil fiscal"],
  ];
  const REST = [
    ["Tarefas", ["Minhas tarefas", "Tarefas", "Observações", "Áreas e setores"]],
    ["Fichas e formulários", ["Modelos", "Formulários emitidos"]],
    ["Equipe", ["Funcionários", "Ponto"]],
    ["Cadastros", ["Parceiros"]],
    ["Companhia", ["Dados da companhia", "Membros", "Chaves de integração", "Assistentes conectados"]],
    ["Auditoria", ["Alterações", "Requisições"]],
  ];

  it("shows every item to an owner, in group order, with the scale only for a cerealista", () => {
    expect(labels(visibleNavigation("farm", owner))).toEqual([
      ["Geral", ["Dashboard"]],
      ["Lavoura", ["Aplicações", "Colheitas", "Comparação da safra", "Talhões"]],
      STOCK,
      COMMERCIAL,
      FARM_FINANCE,
      FISCAL,
      ...REST,
    ]);
    expect(labels(visibleNavigation("grain_merchant", owner))).toEqual([
      ["Geral", ["Dashboard"]],
      ["Balança", ["Tickets", "Para revisar", "Códigos da balança", "Balanças"]],
      ["Secagem", ["Turnos", "Custo da secagem", "Secadores e silos"]],
      STOCK,
      MERCHANT_COMMERCIAL,
      FINANCE,
      FISCAL,
      ...REST,
    ]);
  });

  it("links every entry to its route, each behind its read permission", () => {
    const routes = visibleNavigation("grain_merchant", owner)
      .flatMap((section) => section.items)
      .map((item) => [item.href, item.requires ?? null]);

    expect(routes).toEqual([
      [
        "/painel",
        [
          "account:read",
          "title:read",
          "stock_balance:read",
          "contract:read",
          "finance_report:read",
          "receiving_capacity:read",
          "board_price:read",
        ],
      ],
      ["/balanca/tickets", "ticket:read"],
      ["/balanca/revisao", "ticket:read"],
      ["/balanca/codigos", ["participant_alias:read", "product_alias:read", "discount_alias:read"]],
      ["/balanca/balancas", "scale:read"],
      ["/secagem/turnos", "drying_shift:read"],
      ["/secagem/custo", "drying_cost:read"],
      ["/secagem/secadores", "dryer:read"],
      ["/estoque/saldos", "stock_balance:read"],
      ["/estoque/dividas-de-grao", "stock_balance:read"],
      ["/estoque/movimentos", "movement:read"],
      ["/estoque/produtos", "product:read"],
      ["/estoque/safras", "harvest:read"],
      ["/comercial/contratos", ["contract:read", "service_contract:read"]],
      ["/comercial/lousa", "board_price:read"],
      ["/comercial/capacidade-de-recebimento", "receiving_capacity:read"],
      ["/comercial/compras", ["purchase:read", "purchase_request:read"]],
      ["/comercial/vendas", "sale:read"],
      ["/comercial/retiradas", "withdrawal:read"],
      ["/comercial/posicao-da-safra", "finance_report:read"],
      ["/comercial/padroes-de-classificacao", "quality_standard:read"],
      ["/financeiro/contas-a-pagar", "title:read"],
      ["/financeiro/contas-a-receber", "title:read"],
      ["/financeiro/contas", "account:read"],
      ["/financeiro/lancamentos", "transaction:read"],
      ["/financeiro/fechamento", "account:read"],
      ["/financeiro/compras-de-insumos", "input_purchase:read"],
      ["/financeiro/fretes", "freight:read"],
      ["/financeiro/impostos-retidos", ["purchase:read", "withholding_tax:read"]],
      ["/financeiro/comissoes", "commission:read"],
      ["/financeiro/pagamentos-a-funcionarios", "employee_payment:read"],
      ["/financeiro/categorias", "category:read"],
      ["/financeiro/resumo-por-categoria", "finance_report:read"],
      ["/financeiro/relatorio-de-gastos", "finance_report:read"],
      ["/financeiro/posicao-de-socios", "shareholder_account:read"],
      ["/financeiro/configuracoes", ["sale:read", "withdrawal:read"]],
      ["/fiscal/notas", "invoice:read"],
      ["/fiscal/regras", "tax_rule:read"],
      ["/fiscal/perfis", ["tax_profile:read", "partner_tax_profile:read"]],
      ["/fiscal/produtos", "product_tax:read"],
      ["/fiscal/perfil", "owner"],
      ["/tarefas/minhas", null],
      ["/tarefas", "task:read"],
      ["/tarefas/observacoes", "observation:read"],
      ["/tarefas/areas", ["sector:create", "sector:update", "sector:delete"]],
      ["/formularios/modelos", ["printable_form:read", "printable_form:issue", "printable_form_template:manage"]],
      ["/formularios/emitidos", ["printable_form:read", "printable_form:issue"]],
      ["/funcionarios", "employee:read"],
      ["/ponto", "time_punch:read"],
      ["/parceiros", "partner:read"],
      ["/companhia", null],
      ["/membros", "member:read"],
      ["/chaves-de-integracao", "integration_key:read"],
      ["/assistentes", null],
      ["/auditoria/alteracoes", "change_record:read"],
      ["/auditoria/requisicoes", "request_record:read"],
    ]);
  });

  it("shows Fechamento after Lançamentos to the owner or account:read, in both kinds (#129)", () => {
    const finance = (kind: "farm" | "grain_merchant", membership: Membership) =>
      visibleNavigation(kind, membership)
        .find((section) => section.label === "Financeiro")
        ?.items ?? [];

    for (const kind of ["farm", "grain_merchant"] as const) {
      const ownerLabels = finance(kind, owner).map((item) => item.label);
      expect(ownerLabels.indexOf("Fechamento")).toBe(ownerLabels.indexOf("Lançamentos") + 1);
      expect(finance(kind, restricted("account:read")).map((item) => [item.label, item.href])).toContainEqual([
        "Fechamento",
        "/financeiro/fechamento",
      ]);
      expect(
        finance(kind, restricted("bank_statement:create", "bank_statement:reconcile")).map((item) => item.label),
      ).not.toContain("Fechamento");
    }
    expect(NAV_ITEMS.find((item) => item.href === "/financeiro/fechamento")?.icon).toBe(CalendarCheck);
  });

  it("shows the farm's Posição da safra to whoever reads the production or the contracts (AC-11)", () => {
    const commercial = (kind: "farm" | "grain_merchant", ...permissions: string[]) =>
      visibleNavigation(kind, restricted(...permissions))
        .find((section) => section.label === "Comercial")
        ?.items.map((item) => item.label) ?? [];

    expect(commercial("farm", "field_cost:read")).toEqual(["Posição da safra"]);
    expect(commercial("farm", "contract:read")).toContain("Posição da safra");
    expect(commercial("farm", "finance_report:read")).not.toContain("Posição da safra");
    expect(commercial("farm", "sale:read")).not.toContain("Posição da safra");
    expect(commercial("grain_merchant", "field_cost:read")).not.toContain("Posição da safra");
    expect(commercial("grain_merchant", "finance_report:read")).toContain("Posição da safra");
  });

  it("shows Novo ticket manual to a clerk who creates manual tickets but cannot read the list", () => {
    const weighing = (...permissions: string[]) =>
      visibleNavigation("grain_merchant", restricted(...permissions)).find((section) => section.label === "Balança")
        ?.items.map((item) => [item.label, item.href]) ?? [];

    expect(weighing("manual_ticket:create")).toEqual([["Novo ticket manual", "/balanca/tickets/novo"]]);
    expect(weighing("manual_ticket:create", "ticket:read").map(([label]) => label)).not.toContain(
      "Novo ticket manual",
    );
    expect(weighing("ticket:read").map(([label]) => label)).not.toContain("Novo ticket manual");
    expect(
      visibleNavigation("farm", restricted("manual_ticket:create")).find((section) => section.label === "Balança"),
    ).toBeUndefined();
  });

  it("shows the receiving capacity alone to the person at the scale, and never to a farm", () => {
    expect(labels(visibleNavigation("grain_merchant", restricted("receiving_capacity:read")))).toContainEqual([
      "Comercial",
      ["Capacidade de recebimento"],
    ]);
    expect(
      visibleNavigation("farm", restricted("receiving_capacity:read")).find((section) => section.label === "Comercial"),
    ).toBeUndefined();
  });

  it("never shows the fiscal profile to a restricted member, whatever they hold", () => {
    const fiscal = visibleNavigation(
      "farm",
      restricted("invoice:read", "tax_rule:read", "tax_profile:read", "product_tax:read", "owner"),
    ).find((section) => section.label === "Fiscal");

    expect(fiscal?.items.map((item) => item.label)).toEqual([
      "Notas",
      "Regras fiscais",
      "Perfis de cliente",
      "NCM dos produtos",
    ]);
  });

  it("shows the finance settings to whoever works with sales or withdrawals", () => {
    expect(labels(visibleNavigation("grain_merchant", restricted("withdrawal:read")))).toEqual([
      ["Comercial", ["Retiradas"]],
      ["Financeiro", ["Configurações"]],
      ["Tarefas", ["Minhas tarefas"]],
      ["Companhia", ["Dados da companhia", "Assistentes conectados"]],
    ]);
    expect(labels(visibleNavigation("farm", restricted("withdrawal:read", "sale:read")))).toEqual([
      ["Comercial", ["Vendas"]],
      ["Tarefas", ["Minhas tarefas"]],
      ["Companhia", ["Dados da companhia", "Assistentes conectados"]],
    ]);
  });

  it("shows the withheld taxes to whoever reads purchases or the taxes", () => {
    expect(labels(visibleNavigation("grain_merchant", restricted("withholding_tax:read")))).toEqual([
      ["Financeiro", ["Impostos retidos"]],
      ["Tarefas", ["Minhas tarefas"]],
      ["Companhia", ["Dados da companhia", "Assistentes conectados"]],
    ]);
    expect(labels(visibleNavigation("grain_merchant", restricted("purchase:read")))).toEqual([
      ["Comercial", ["Compras"]],
      ["Financeiro", ["Impostos retidos"]],
      ["Tarefas", ["Minhas tarefas"]],
      ["Companhia", ["Dados da companhia", "Assistentes conectados"]],
    ]);
  });

  it("shows the scale codes with any of the three code permissions, and never to a farm", () => {
    expect(labels(visibleNavigation("grain_merchant", restricted("discount_alias:read")))).toEqual([
      ["Balança", ["Códigos da balança"]],
      ["Tarefas", ["Minhas tarefas"]],
      ["Companhia", ["Dados da companhia", "Assistentes conectados"]],
    ]);
    expect(labels(visibleNavigation("farm", restricted("ticket:read", "scale:read")))).toEqual([
      ["Tarefas", ["Minhas tarefas"]],
      ["Companhia", ["Dados da companhia", "Assistentes conectados"]],
    ]);
  });

  it("shows a stock or audit entry only with its read permission", () => {
    expect(
      labels(
        visibleNavigation(
          "farm",
          restricted("movement:read", "harvest:read", "request_record:read"),
        ),
      ),
    ).toEqual([
      ["Estoque", ["Movimentos", "Safras"]],
      ["Tarefas", ["Minhas tarefas"]],
      ["Companhia", ["Dados da companhia", "Assistentes conectados"]],
      ["Auditoria", ["Requisições"]],
    ]);
  });

  it("shows only what a restricted member may read", () => {
    expect(
      labels(visibleNavigation("grain_merchant", restricted("member:read"))),
    ).toEqual([
      ["Tarefas", ["Minhas tarefas"]],
      ["Companhia", ["Dados da companhia", "Membros", "Assistentes conectados"]],
    ]);
  });

  it("hides items of modules that do not serve the company kind", () => {
    const scale: NavItem = {
      group: "weighing",
      label: "Tickets",
      href: "/balanca",
      icon: Scale,
      kinds: ["grain_merchant"],
    };

    expect(labels(visibleNavigation("farm", owner, [scale]))).toEqual([]);
    expect(labels(visibleNavigation("grain_merchant", owner, [scale]))).toEqual([
      ["Balança", ["Tickets"]],
    ]);
  });

  it("shows an item that requires a list when the member holds any of them", () => {
    const codes: NavItem = {
      group: "weighing",
      label: "Códigos da balança",
      href: "/balanca/codigos",
      icon: Scale,
      kinds: ["grain_merchant"],
      requires: ["participant_alias:read", "product_alias:read"],
    };

    expect(
      labels(
        visibleNavigation(
          "grain_merchant",
          restricted("product_alias:read"),
          [codes],
        ),
      ),
    ).toEqual([["Balança", ["Códigos da balança"]]]);
    expect(
      labels(visibleNavigation("grain_merchant", restricted("partner:read"), [codes])),
    ).toEqual([]);
  });
});

describe("the entry Contratos", () => {
  const contracts = (kind: "grain_merchant" | "farm", ...permissions: string[]) =>
    visibleNavigation(kind, restricted(...permissions))
      .flatMap((section) => section.items)
      .filter((item) => item.label === "Contratos")
      .map((item) => item.href);

  it("shows to a cerealista member who reads either list", () => {
    expect(contracts("grain_merchant", "contract:read")).toEqual(["/comercial/contratos"]);
    expect(contracts("grain_merchant", "service_contract:read")).toEqual(["/comercial/contratos"]);
  });

  it("shows on a farm only with contract:read", () => {
    expect(contracts("farm", "contract:read")).toEqual(["/comercial/contratos"]);
    expect(contracts("farm", "service_contract:read")).toEqual([]);
  });

  it("is active below /comercial/contratos but not for the partner contracts", () => {
    expect(activeNavHref("/comercial/contratos/servico/abc/medicoes/nova", NAV_ITEMS)).toBe("/comercial/contratos");
    expect(activeNavHref("/comercial/contratos-de-socios/abc", NAV_ITEMS)).not.toBe("/comercial/contratos");
  });
});

describe("homeHref", () => {
  it("is the first visible item", () => {
    expect(homeHref("grain_merchant", owner)).toBe("/balanca/tickets");
    expect(homeHref("farm", owner)).toBe("/lavoura/aplicacoes");
    expect(homeHref("grain_merchant", restricted("stock_balance:read"))).toBe("/estoque/saldos");
    expect(homeHref("farm", restricted("contract:read", "partner:read"))).toBe(
      "/comercial/contratos",
    );
    expect(homeHref("grain_merchant", restricted("movement:read", "partner:read"))).toBe(
      "/estoque/movimentos",
    );
    expect(homeHref("farm", restricted("partner:read"))).toBe("/parceiros");
  });

  it("falls back to Minhas tarefas when nothing else is visible", () => {
    expect(homeHref("farm", restricted())).toBe("/tarefas/minhas");
  });
});

describe("isActiveHref", () => {
  it("matches the item's route and its children", () => {
    expect(isActiveHref("/parceiros", "/parceiros")).toBe(true);
    expect(isActiveHref("/parceiros/novo", "/parceiros")).toBe(true);
  });

  it("does not match a route that only shares the prefix", () => {
    expect(isActiveHref("/companhias", "/companhia")).toBe(false);
  });
});
