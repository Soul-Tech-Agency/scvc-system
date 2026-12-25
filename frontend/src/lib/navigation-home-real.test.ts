import { describe, expect, it } from "vitest";

import type { Membership } from "@/lib/permissions";

import { homeHref, visibleNavigation } from "./navigation";

const restricted = (...permissions: string[]): Membership => ({ role: "restricted", permissions });

describe("the home rule on the real menu (Q144)", () => {
  it("sends a cerealista member who reads tickets to Tickets, and one who reads only balances to Saldos", () => {
    expect(homeHref("grain_merchant", restricted("ticket:read", "stock_balance:read"))).toBe("/balanca/tickets");
    expect(homeHref("grain_merchant", restricted("stock_balance:read"))).toBe("/estoque/saldos");
  });

  it("sends a farm member who reads balances to Saldos, though a farm has no scale", () => {
    expect(homeHref("farm", restricted("ticket:read", "stock_balance:read"))).toBe("/estoque/saldos");
  });

  it("does not count Dados da companhia: a member who reads only the members lands on Membros", () => {
    expect(homeHref("farm", restricted("member:read"))).toBe("/membros");
  });

  it("lands a member without permissions on Início, an employee or not", () => {
    expect(homeHref("farm", restricted())).toBe("/inicio");
    expect(homeHref("farm", restricted(), undefined, { isEmployee: true })).toBe("/inicio");
  });

  it("does not land on Safras a cerealista member who only sees the closings there", () => {
    expect(homeHref("grain_merchant", restricted("finance_report:read", "purchase:read"))).toBe("/comercial/compras");
    expect(homeHref("grain_merchant", restricted("finance_report:read"))).toBe("/tarefas/minhas");
    expect(homeHref("grain_merchant", restricted("finance_report:read", "harvest:read", "purchase:read"))).toBe(
      "/estoque/safras",
    );
  });

  it("draws Meu trabalho right after Geral for a linked employee", () => {
    const sections = visibleNavigation("farm", restricted("partner:read", "stock_balance:read"), undefined, {
      isEmployee: true,
    });

    expect(sections.map((section) => section.label)).toEqual([
      "Geral",
      "Meu trabalho",
      "Estoque",
      "Tarefas",
      "Cadastros",
      "Companhia",
    ]);
  });

  it("shows Compras to a member who reads only the purchase requests", () => {
    const commercial = visibleNavigation("farm", restricted("purchase_request:read")).find(
      (section) => section.id === "commercial",
    );

    expect(commercial?.items.map((item) => item.label)).toEqual(["Compras"]);
  });

  it("shows Comissões only with its own read permission", () => {
    const labels = (...permissions: string[]) =>
      visibleNavigation("farm", restricted(...permissions))
        .flatMap((section) => section.items)
        .map((item) => item.label);

    expect(labels("commission:read")).toContain("Comissões");
    expect(labels("contract:read")).not.toContain("Comissões");
  });
});
