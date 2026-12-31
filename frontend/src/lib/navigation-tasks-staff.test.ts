import { describe, expect, it } from "vitest";

import type { Membership } from "@/lib/permissions";

import { activeNavHref, homeHref, NAV_ITEMS, visibleNavigation } from "./navigation";

const owner: Membership = { role: "owner", permissions: [] };
const restricted = (...permissions: string[]): Membership => ({
  role: "restricted",
  permissions,
});

function section(
  sections: ReturnType<typeof visibleNavigation>,
  id: string,
): string[] | undefined {
  return sections.find((each) => each.id === id)?.items.map((item) => item.label);
}

describe("tasks and staff entries", () => {
  it.each(["farm", "grain_merchant"] as const)("shows every entry to the owner of a %s", (kind) => {
    const sections = visibleNavigation(kind, owner, NAV_ITEMS, { isEmployee: true });
    expect(section(sections, "my_work")).toEqual(["Início", "Meu ponto"]);
    expect(section(sections, "tasks")).toEqual([
      "Hoje",
      "Minhas tarefas",
      "Vistoria",
      "Tarefas",
      "Observações",
      "Relatório do dia",
      "Rotinas",
      "Áreas e setores",
    ]);
    expect(section(sections, "team")).toEqual(["Funcionários", "Ponto"]);
  });

  it("gives a member without permissions only Início and Minhas tarefas before his account is linked", () => {
    const sections = visibleNavigation("farm", restricted());
    expect(sections.flatMap((each) => each.items).map((item) => item.label)).toEqual(["Início", "Minhas tarefas"]);
    expect(section(visibleNavigation("farm", restricted("product:read")), "my_work")).toBeUndefined();
  });

  it("draws Meu trabalho only for a linked employee", () => {
    const sections = visibleNavigation("grain_merchant", restricted(), NAV_ITEMS, {
      isEmployee: true,
    });
    expect(section(sections, "my_work")).toEqual(["Início", "Meu ponto"]);
  });

  it("keeps the menu of an employee without permissions short, and today's with one permission", () => {
    const labels = (...permissions: string[]) =>
      visibleNavigation("farm", restricted(...permissions), NAV_ITEMS, { isEmployee: true })
        .flatMap((each) => each.items)
        .map((item) => item.label);
    expect(labels()).toEqual(["Início", "Meu ponto", "Minhas tarefas"]);
    expect(labels("product:read")).toEqual(expect.arrayContaining(["Produtos", "Hoje", "Dados da companhia"]));
    expect(labels("product:read", "stock_balance:read")).toContain("Dashboard");
  });

  it("shows each entry for its own permission", () => {
    const sections = visibleNavigation(
      "farm",
      restricted("task:read", "observation:read", "employee:read", "time_punch:read"),
    );
    expect(section(sections, "tasks")).toEqual(["Hoje", "Minhas tarefas", "Tarefas", "Observações", "Relatório do dia"]);
    expect(section(sections, "team")).toEqual(["Funcionários", "Ponto"]);
    expect(section(visibleNavigation("farm", restricted("routine:read")), "tasks")).toEqual(["Hoje", "Minhas tarefas", "Rotinas"]);
    expect(section(visibleNavigation("farm", restricted("routine:create")), "tasks")).toEqual(["Hoje", "Minhas tarefas"]);
  });

  it.each(["sector:create", "sector:update", "sector:delete"])(
    "shows Áreas e setores for %s",
    (permission) => {
      expect(section(visibleNavigation("farm", restricted(permission)), "tasks")).toContain(
        "Áreas e setores",
      );
    },
  );

  it("shows Vistoria to who records observations, and opens on it when there is no other work", () => {
    expect(section(visibleNavigation("farm", restricted("observation:create")), "tasks")).toEqual([
      "Hoje",
      "Minhas tarefas",
      "Vistoria",
    ]);
    expect(homeHref("farm", restricted("observation:create"))).toBe("/tarefas/vistoria");
    expect(homeHref("farm", restricted("observation:create", "field:read"))).toBe("/lavoura/talhoes");
  });

  it.each([
    ["/tarefas", "/tarefas"],
    ["/tarefas/resumo", "/tarefas"],
    ["/tarefas/nova", "/tarefas"],
    ["/tarefas/7f0c", "/tarefas"],
    ["/tarefas/7f0c/editar", "/tarefas"],
    ["/tarefas/hoje", "/tarefas/hoje"],
    ["/tarefas/minhas", "/tarefas/minhas"],
    ["/tarefas/vistoria", "/tarefas/vistoria"],
    ["/tarefas/observacoes/7f0c", "/tarefas/observacoes"],
    ["/tarefas/relatorio", "/tarefas/relatorio"],
    ["/tarefas/rotinas", "/tarefas/rotinas"],
    ["/tarefas/rotinas/nova", "/tarefas/rotinas"],
    ["/tarefas/rotinas/7f0c", "/tarefas/rotinas"],
    ["/tarefas/execucoes", "/tarefas/rotinas"],
    ["/tarefas/execucoes/7f0c", "/tarefas/rotinas"],
    ["/tarefas/areas", "/tarefas/areas"],
    ["/tarefas/setores/novo", "/tarefas/areas"],
    ["/funcionarios/7f0c/ponto/2026-10/folha", "/funcionarios"],
    ["/meu-ponto", "/meu-ponto"],
  ])("marks %s under %s", (pathname, href) => {
    expect(activeNavHref(pathname, NAV_ITEMS)).toBe(href);
  });

  it("marks Hoje on a routine's run for who doesn't see Rotinas", () => {
    const active = (...permissions: string[]) =>
      activeNavHref(
        "/tarefas/execucoes/7f0c",
        visibleNavigation("farm", restricted(...permissions)).flatMap(({ items }) => items),
      );
    expect(active("task:read")).toBe("/tarefas/hoje");
    expect(active("task:read", "routine:read")).toBe("/tarefas/rotinas");
    expect(active()).toBeNull();
  });

  it("sends an employee with nothing else to Início, and a member with nothing to Início too", () => {
    expect(homeHref("farm", restricted(), NAV_ITEMS, { isEmployee: true })).toBe("/inicio");
    expect(homeHref("farm", restricted())).toBe("/inicio");
    expect(homeHref("farm", restricted("employee:read"), NAV_ITEMS, { isEmployee: true })).toBe(
      "/funcionarios",
    );
  });
});
