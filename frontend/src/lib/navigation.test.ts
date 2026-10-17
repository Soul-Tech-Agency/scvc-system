import { Scale } from "lucide-react";
import { describe, expect, it } from "vitest";

import type { Membership } from "@/lib/permissions";

import {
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
  const STOCK = ["Estoque", ["Saldos", "Movimentos", "Produtos", "Safras"]];
  const COMMERCIAL = [
    "Comercial",
    ["Contratos", "Lousa", "Compras", "Vendas", "Retiradas", "Padrões de classificação"],
  ];
  const FINANCE = [
    "Financeiro",
    [
      "Contas a pagar",
      "Contas a receber",
      "Contas e caixa",
      "Lançamentos",
      "Compras de insumos",
      "Fretes",
      "Impostos retidos",
      "Comissões",
      "Categorias",
      "Resumo por categoria",
      "Configurações",
    ],
  ];
  const FISCAL = [
    "Fiscal",
    ["Notas", "Regras fiscais", "Perfis de cliente", "NCM dos produtos", "Perfil fiscal"],
  ];
  const REST = [
    ["Cadastros", ["Parceiros"]],
    ["Companhia", ["Dados da companhia", "Membros", "Chaves de integração"]],
    ["Auditoria", ["Alterações", "Requisições"]],
  ];

  it("shows every item to an owner, in group order, with the scale only for a cerealista", () => {
    expect(labels(visibleNavigation("farm", owner))).toEqual([
      STOCK,
      COMMERCIAL,
      FINANCE,
      FISCAL,
      ...REST,
    ]);
    expect(labels(visibleNavigation("grain_merchant", owner))).toEqual([
      ["Balança", ["Tickets", "Códigos da balança", "Balanças"]],
      STOCK,
      COMMERCIAL,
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
      ["/balanca/tickets", "ticket:read"],
      ["/balanca/codigos", ["participant_alias:read", "product_alias:read", "discount_alias:read"]],
      ["/balanca/balancas", "scale:read"],
      ["/estoque/saldos", "stock_balance:read"],
      ["/estoque/movimentos", "movement:read"],
      ["/estoque/produtos", "product:read"],
      ["/estoque/safras", "harvest:read"],
      ["/comercial/contratos", "contract:read"],
      ["/comercial/lousa", "board_price:read"],
      ["/comercial/compras", ["purchase:read", "purchase_request:read"]],
      ["/comercial/vendas", "sale:read"],
      ["/comercial/retiradas", "withdrawal:read"],
      ["/comercial/padroes-de-classificacao", "quality_standard:read"],
      ["/financeiro/contas-a-pagar", "title:read"],
      ["/financeiro/contas-a-receber", "title:read"],
      ["/financeiro/contas", "account:read"],
      ["/financeiro/lancamentos", "transaction:read"],
      ["/financeiro/compras-de-insumos", "input_purchase:read"],
      ["/financeiro/fretes", "freight:read"],
      ["/financeiro/impostos-retidos", ["purchase:read", "withholding_tax:read"]],
      ["/financeiro/comissoes", "commission:read"],
      ["/financeiro/categorias", "category:read"],
      ["/financeiro/resumo-por-categoria", "finance_report:read"],
      ["/financeiro/configuracoes", ["sale:read", "withdrawal:read"]],
      ["/fiscal/notas", "invoice:read"],
      ["/fiscal/regras", "tax_rule:read"],
      ["/fiscal/perfis", ["tax_profile:read", "partner_tax_profile:read"]],
      ["/fiscal/produtos", "product_tax:read"],
      ["/fiscal/perfil", "owner"],
      ["/parceiros", "partner:read"],
      ["/companhia", null],
      ["/membros", "member:read"],
      ["/chaves-de-integracao", "integration_key:read"],
      ["/auditoria/alteracoes", "change_record:read"],
      ["/auditoria/requisicoes", "request_record:read"],
    ]);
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
    expect(labels(visibleNavigation("farm", restricted("withdrawal:read")))).toEqual([
      ["Comercial", ["Retiradas"]],
      ["Financeiro", ["Configurações"]],
      ["Companhia", ["Dados da companhia"]],
    ]);
  });

  it("shows the withheld taxes to whoever reads purchases or the taxes", () => {
    expect(labels(visibleNavigation("farm", restricted("withholding_tax:read")))).toEqual([
      ["Financeiro", ["Impostos retidos"]],
      ["Companhia", ["Dados da companhia"]],
    ]);
    expect(labels(visibleNavigation("grain_merchant", restricted("purchase:read")))).toEqual([
      ["Comercial", ["Compras"]],
      ["Financeiro", ["Impostos retidos"]],
      ["Companhia", ["Dados da companhia"]],
    ]);
  });

  it("shows the scale codes with any of the three code permissions, and never to a farm", () => {
    expect(labels(visibleNavigation("grain_merchant", restricted("discount_alias:read")))).toEqual([
      ["Balança", ["Códigos da balança"]],
      ["Companhia", ["Dados da companhia"]],
    ]);
    expect(labels(visibleNavigation("farm", restricted("ticket:read", "scale:read")))).toEqual([
      ["Companhia", ["Dados da companhia"]],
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
      ["Companhia", ["Dados da companhia"]],
      ["Auditoria", ["Requisições"]],
    ]);
  });

  it("shows only what a restricted member may read", () => {
    expect(
      labels(visibleNavigation("grain_merchant", restricted("member:read"))),
    ).toEqual([["Companhia", ["Dados da companhia", "Membros"]]]);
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

describe("homeHref", () => {
  it("is the first visible item", () => {
    expect(homeHref("grain_merchant", owner)).toBe("/balanca/tickets");
    expect(homeHref("farm", owner)).toBe("/estoque/saldos");
    expect(homeHref("grain_merchant", restricted("stock_balance:read"))).toBe("/estoque/saldos");
    expect(homeHref("farm", restricted("contract:read", "partner:read"))).toBe(
      "/comercial/contratos",
    );
    expect(homeHref("grain_merchant", restricted("movement:read", "partner:read"))).toBe(
      "/estoque/movimentos",
    );
    expect(homeHref("farm", restricted("partner:read"))).toBe("/parceiros");
  });

  it("falls back to Dados da companhia when nothing else is visible", () => {
    expect(homeHref("farm", restricted())).toBe("/companhia");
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
