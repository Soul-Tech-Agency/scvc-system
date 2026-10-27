import { describe, expect, it } from "vitest";

import type { Membership } from "@/lib/permissions";

import { visibleNavigation } from "./navigation";

const owner: Membership = { role: "owner", permissions: [] };

function hrefs(kind: "farm" | "grain_merchant", membership: Membership = owner): string[] {
  return visibleNavigation(kind, membership).flatMap((section) => section.items.map((item) => item.href));
}

describe("navigation by company kind", () => {
  it.each([
    "/comercial/lousa",
    "/comercial/retiradas",
    "/comercial/capacidade-de-recebimento",
    "/comercial/compras",
    "/financeiro/impostos-retidos",
    "/financeiro/configuracoes",
  ])("hides %s from a farm and shows it to a grain merchant", (href) => {
    expect(hrefs("farm")).not.toContain(href);
    expect(hrefs("grain_merchant")).toContain(href);
  });

  it("keeps the sales, contracts, and the rest of finance on a farm", () => {
    expect(hrefs("farm")).toEqual(
      expect.arrayContaining([
        "/comercial/contratos",
        "/comercial/vendas",
        "/comercial/posicao-da-safra",
        "/comercial/padroes-de-classificacao",
        "/financeiro/contas-a-pagar",
        "/fiscal/notas",
      ]),
    );
  });

  it("opens the purchase requests from Compras on a farm that can read them", () => {
    const member: Membership = { role: "restricted", permissions: ["purchase_request:read"] };
    expect(hrefs("farm", member)).toContain("/comercial/compras/pedidos");
    expect(hrefs("farm", member)).not.toContain("/comercial/compras");
    expect(hrefs("farm", { role: "restricted", permissions: ["purchase:read"] })).not.toContain(
      "/comercial/compras/pedidos",
    );
  });
});
