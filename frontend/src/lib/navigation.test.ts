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
  const STOCK = [
    "Estoque",
    ["Saldos", "Dívidas de grão", "Movimentos", "Saídas na cerealista", "Produtos", "Safras"],
  ];
  const MERCHANT_STOCK = [
    "Estoque",
    ["Saldos", "Dívidas de grão", "Movimentos", "Produtos", "Resíduo da limpeza", "Safras"],
  ];
  const COMMERCIAL = [
    "Comercial",
    ["Contratos", "Compras", "Vendas", "Retiradas", "Posição da safra"],
  ];
  const MERCHANT_COMMERCIAL = [
    "Comercial",
    [
      "Contratos",
      "Lousa",
      "Compras",
      "Vendas",
      "Retiradas",
    ],
  ];
  const FARM_FINANCE = [
    "Financeiro",
    [
      "Contas a pagar",
      "Contas a receber",
      "Contas e caixa",
      "Previsão do caixa",
      "Lançamentos",
      "Fechamento",
      "Compras de insumos",
      "Fretes",
      "Comissões",
      "Encontros de contas",
      "Pagamentos a funcionários",
      "Categorias",
    ],
  ];
  const FINANCE = [
    "Financeiro",
    [
      "Contas a pagar",
      "Contas a receber",
      "Contas e caixa",
      "Previsão do caixa",
      "Lançamentos",
      "Fechamento",
      "Compras de insumos",
      "Fretes",
      "Impostos retidos",
      "Comissões",
      "Encontros de contas",
      "Pagamentos a funcionários",
      "Categorias",
      "Configurações",
    ],
  ];
  const FISCAL = [
    "Fiscal",
    ["Notas", "Regras fiscais", "Perfis de cliente", "NCM dos produtos", "Perfil fiscal"],
  ];
  const REST = [
    [
      "Tarefas",
      [
        "Hoje",
        "Minhas tarefas",
        "Vistoria",
        "Tarefas",
        "Observações",
        "Relatório do dia",
        "Rotinas",
        "Áreas e setores",
      ],
    ],
    ["Fichas e formulários", ["Modelos", "Formulários emitidos"]],
    ["Equipe", ["Funcionários", "Ponto"]],
    ["Folha", ["Folhas", "Encargos", "Provisões", "Conciliação", "Rateio", "Custo por setor", "Configurações"]],
    ["Cadastros", ["Parceiros"]],
    ["Companhia", ["Dados da companhia", "Membros", "Chaves de integração", "Assistentes conectados"]],
    ["Auditoria", ["Alterações", "Requisições"]],
  ];

  it("shows every item to an owner, in group order, with the scale only for a cerealista", () => {
    expect(labels(visibleNavigation("farm", owner))).toEqual([
      ["Geral", ["Dashboard"]],
      ["Lavoura", ["Aplicações", "Colheitas", "Comparação da safra", "Talhões", "Máquinas"]],
      STOCK,
      COMMERCIAL,
      FARM_FINANCE,
      FISCAL,
      ...REST,
    ]);
    expect(labels(visibleNavigation("grain_merchant", owner))).toEqual([
      ["Geral", ["Dashboard"]],
      ["Balança", ["Tickets", "Para revisar", "Códigos da balança", "Balanças"]],
      MERCHANT_STOCK,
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
      ["/estoque/saldos", "stock_balance:read"],
      ["/estoque/dividas-de-grao", "stock_balance:read"],
      ["/estoque/movimentos", "movement:read"],
      ["/estoque/produtos", "product:read"],
      ["/estoque/residuo-da-limpeza", "product:read"],
      ["/estoque/safras", ["harvest:read", "finance_report:read"]],
      ["/comercial/contratos", ["contract:read", "service_contract:read"]],
      ["/comercial/lousa", "board_price:read"],
      ["/comercial/compras", ["purchase:read", "purchase_request:read"]],
      ["/comercial/vendas", "sale:read"],
      ["/comercial/retiradas", "withdrawal:read"],
      ["/financeiro/contas-a-pagar", "title:read"],
      ["/financeiro/contas-a-receber", "title:read"],
      ["/financeiro/contas", "account:read"],
      ["/financeiro/previsao", "title:read"],
      ["/financeiro/lancamentos", "transaction:read"],
      ["/financeiro/fechamento", "account:read"],
      ["/financeiro/compras-de-insumos", "input_purchase:read"],
      ["/financeiro/fretes", "freight:read"],
      ["/financeiro/impostos-retidos", ["purchase:read", "withholding_tax:read"]],
      ["/financeiro/comissoes", "commission:read"],
      ["/financeiro/encontros-de-contas", "settlement:read"],
      ["/financeiro/pagamentos-a-funcionarios", "employee_payment:read"],
      ["/financeiro/categorias", "category:read"],
      ["/financeiro/configuracoes", ["sale:read", "withdrawal:read"]],
      ["/fiscal/notas", "invoice:read"],
      ["/fiscal/regras", "tax_rule:read"],
      ["/fiscal/perfis", ["tax_profile:read", "partner_tax_profile:read"]],
      ["/fiscal/produtos", "product_tax:read"],
      ["/fiscal/perfil", "fiscal_profile:read"],
      ["/tarefas/hoje", null],
      ["/tarefas/minhas", null],
      ["/tarefas/vistoria", "observation:create"],
      ["/tarefas", "task:read"],
      ["/tarefas/observacoes", "observation:read"],
      ["/tarefas/relatorio", "observation:read"],
      ["/tarefas/rotinas", "routine:read"],
      ["/tarefas/areas", ["sector:create", "sector:update", "sector:delete"]],
      ["/formularios/modelos", ["printable_form:read", "printable_form:issue", "printable_form_template:manage"]],
      ["/formularios/emitidos", ["printable_form:read", "printable_form:issue"]],
      ["/funcionarios", "employee:read"],
      ["/ponto", "time_punch:read"],
      ["/folha", "payroll:read"],
      ["/folha/encargos", ["payroll:read", "payroll_guide:manage"]],
      ["/folha/provisoes", "payroll:read"],
      ["/folha/conciliacao", "payroll:read"],
      ["/folha/rateio", "payroll:read"],
      ["/folha/relatorios/centros-de-custo", "payroll:read"],
      ["/folha/configuracoes", "payroll:read"],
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

  it("shows Previsão do caixa only to who reads both the bills and the accounts", () => {
    const hrefs = (...permissions: string[]) =>
      visibleNavigation("farm", restricted(...permissions)).flatMap((section) => section.items.map((item) => item.href));

    expect(hrefs("title:read")).not.toContain("/financeiro/previsao");
    expect(hrefs("account:read")).not.toContain("/financeiro/previsao");
    expect(hrefs("title:read", "account:read")).toContain("/financeiro/previsao");
  });

  it("keeps Posição da safra on the farm, for whoever reads the production or the contracts, and not on the grain merchant", () => {
    const commercial = (kind: "farm" | "grain_merchant", ...permissions: string[]) =>
      visibleNavigation(kind, restricted(...permissions))
        .find((section) => section.label === "Comercial")
        ?.items.map((item) => item.label) ?? [];

    expect(commercial("farm", "field_cost:read")).toEqual(["Posição da safra"]);
    expect(commercial("farm", "contract:read")).toContain("Posição da safra");
    expect(commercial("farm", "finance_report:read")).not.toContain("Posição da safra");
    expect(commercial("farm", "sale:read")).not.toContain("Posição da safra");
    expect(commercial("grain_merchant", "field_cost:read", "contract:read", "finance_report:read")).not.toContain(
      "Posição da safra",
    );
  });

  it("keeps Safras in the menu of a grain merchant's member who only reads the reports", () => {
    const stock = (kind: "farm" | "grain_merchant") =>
      visibleNavigation(kind, restricted("finance_report:read"))
        .find((section) => section.label === "Estoque")
        ?.items.map((item) => item.label) ?? [];

    expect(stock("grain_merchant")).toEqual(["Safras"]);
    expect(stock("farm")).toEqual([]);
  });

  it.each(["farm", "grain_merchant"] as const)("leads to no removed screen in the menu of a %s", (kind) => {
    const hrefs = visibleNavigation(kind, owner).flatMap((section) => section.items.map((item) => item.href));

    for (const removed of [
      "/secagem",
      "/comercial/capacidade-de-recebimento",
      "/comercial/padroes-de-classificacao",
      "/financeiro/resumo-por-categoria",
    ]) {
      expect(hrefs.filter((href) => href.startsWith(removed))).toEqual([]);
    }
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

  it("shows the fiscal profile to a restricted member only with its permission", () => {
    const fiscal = visibleNavigation(
      "farm",
      restricted("invoice:read", "tax_rule:read", "tax_profile:read", "product_tax:read"),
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
      ["Tarefas", ["Hoje", "Minhas tarefas"]],
      ["Companhia", ["Dados da companhia", "Assistentes conectados"]],
    ]);
    expect(labels(visibleNavigation("farm", restricted("withdrawal:read", "sale:read")))).toEqual([
      ["Comercial", ["Vendas", "Retiradas"]],
      ["Tarefas", ["Hoje", "Minhas tarefas"]],
      ["Companhia", ["Dados da companhia", "Assistentes conectados"]],
    ]);
  });

  it("shows the withheld taxes to whoever reads purchases or the taxes", () => {
    expect(labels(visibleNavigation("grain_merchant", restricted("withholding_tax:read")))).toEqual([
      ["Financeiro", ["Impostos retidos"]],
      ["Tarefas", ["Hoje", "Minhas tarefas"]],
      ["Companhia", ["Dados da companhia", "Assistentes conectados"]],
    ]);
    expect(labels(visibleNavigation("grain_merchant", restricted("purchase:read")))).toEqual([
      ["Comercial", ["Compras"]],
      ["Financeiro", ["Impostos retidos"]],
      ["Tarefas", ["Hoje", "Minhas tarefas"]],
      ["Companhia", ["Dados da companhia", "Assistentes conectados"]],
    ]);
  });

  it("shows the scale codes with any of the three code permissions, and never to a farm", () => {
    expect(labels(visibleNavigation("grain_merchant", restricted("discount_alias:read")))).toEqual([
      ["Balança", ["Códigos da balança"]],
      ["Tarefas", ["Hoje", "Minhas tarefas"]],
      ["Companhia", ["Dados da companhia", "Assistentes conectados"]],
    ]);
    expect(labels(visibleNavigation("farm", restricted("ticket:read", "scale:read")))).toEqual([
      ["Tarefas", ["Hoje", "Minhas tarefas"]],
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
      ["Estoque", ["Movimentos", "Saídas na cerealista", "Safras"]],
      ["Tarefas", ["Hoje", "Minhas tarefas"]],
      ["Companhia", ["Dados da companhia", "Assistentes conectados"]],
      ["Auditoria", ["Requisições"]],
    ]);
  });

  it("shows only what a restricted member may read", () => {
    expect(
      labels(visibleNavigation("grain_merchant", restricted("member:read"))),
    ).toEqual([
      ["Tarefas", ["Hoje", "Minhas tarefas"]],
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

describe("the group Folha", () => {
  const payroll = (kind: "grain_merchant" | "farm", ...permissions: string[]) =>
    visibleNavigation(kind, restricted(...permissions))
      .find((section) => section.label === "Folha")
      ?.items.map((item) => item.label);

  it.each(["farm", "grain_merchant"] as const)("shows whole to whoever reads the payroll of a %s, and to nobody else", (kind) => {
    expect(payroll(kind, "payroll:read")).toEqual(["Folhas", "Encargos", "Provisões", "Conciliação", "Rateio", "Custo por setor", "Configurações"]);
    expect(
      payroll(kind, "payroll_summary:read", "finance_report:read", "title:read", "employee:read", "employee_payment:read"),
    ).toBeUndefined();
    expect(homeHref(kind, restricted("payroll:read"))).toBe("/folha");
  });

  it("shows only Encargos to the accountant who records the guides", () => {
    expect(payroll("farm", "payroll_guide:manage")).toEqual(["Encargos"]);
    expect(homeHref("farm", restricted("payroll_guide:manage"))).toBe("/folha/encargos");
  });

  it.each([
    ["/folha", "/folha"],
    ["/folha/nova", "/folha"],
    ["/folha/importar", "/folha"],
    ["/folha/7f0c", "/folha"],
    ["/folha/encargos", "/folha/encargos"],
    ["/folha/provisoes", "/folha/provisoes"],
    ["/folha/configuracoes/rubricas", "/folha/configuracoes"],
    ["/folha/configuracoes/setores", "/folha/configuracoes"],
  ])("marks %s under %s", (pathname, href) => {
    expect(activeNavHref(pathname, NAV_ITEMS)).toBe(href);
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

  it("goes to Início when the member has no permission", () => {
    expect(homeHref("farm", restricted())).toBe("/inicio");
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
