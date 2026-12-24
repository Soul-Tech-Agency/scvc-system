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
      "Minhas tarefas",
      "Tarefas",
      "Observações",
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
    expect(labels("product:read")).toEqual(expect.arrayContaining(["Resumo", "Produtos", "Dados da companhia"]));
  });

  it("shows each entry for its own permission", () => {
    const sections = visibleNavigation(
      "farm",
      restricted("task:read", "observation:read", "employee:read", "time_punch:read"),
    );
    expect(section(sections, "tasks")).toEqual(["Minhas tarefas", "Tarefas", "Observações"]);
    expect(section(sections, "team")).toEqual(["Funcionários", "Ponto"]);
  });

  it.each(["sector:create", "sector:update", "sector:delete"])(
    "shows Áreas e setores for %s",
    (permission) => {
      expect(section(visibleNavigation("farm", restricted(permission)), "tasks")).toContain(
        "Áreas e setores",
      );
    },
  );

  it("does not draw Hoje, Vistoria, Relatório do dia or Rotinas", () => {
    const labels = NAV_ITEMS.map((item) => item.label);
    for (const missing of ["Hoje", "Vistoria", "Relatório do dia", "Rotinas"]) {
      expect(labels).not.toContain(missing);
    }
  });

  it.each([
    ["/tarefas", "/tarefas"],
    ["/tarefas/resumo", "/tarefas"],
    ["/tarefas/nova", "/tarefas"],
    ["/tarefas/7f0c", "/tarefas"],
    ["/tarefas/7f0c/editar", "/tarefas"],
    ["/tarefas/minhas", "/tarefas/minhas"],
    ["/tarefas/observacoes/7f0c", "/tarefas/observacoes"],
    ["/tarefas/areas", "/tarefas/areas"],
    ["/tarefas/setores/novo", "/tarefas/areas"],
    ["/funcionarios/7f0c/ponto/2026-10/folha", "/funcionarios"],
    ["/meu-ponto", "/meu-ponto"],
  ])("marks %s under %s", (pathname, href) => {
    expect(activeNavHref(pathname, NAV_ITEMS)).toBe(href);
  });

  it("sends an employee with nothing else to Início, and a member with nothing to Início too", () => {
    expect(homeHref("farm", restricted(), NAV_ITEMS, { isEmployee: true })).toBe("/inicio");
    expect(homeHref("farm", restricted())).toBe("/inicio");
    expect(homeHref("farm", restricted("employee:read"), NAV_ITEMS, { isEmployee: true })).toBe(
      "/funcionarios",
    );
  });
});

describe("drying entries", () => {
  it("shows Secagem to a cerealista only, each entry behind its permission", () => {
    expect(section(visibleNavigation("grain_merchant", owner), "drying")).toEqual([
      "Turnos",
      "Custo da secagem",
      "Secadores e silos",
    ]);
    expect(section(visibleNavigation("farm", owner), "drying")).toBeUndefined();
    expect(section(visibleNavigation("grain_merchant", restricted("dryer:read")), "drying")).toEqual([
      "Secadores e silos",
    ]);
  });

  it("opens the dryer operator's phone on Turnos and keeps Secadores e silos active on Silos", () => {
    expect(homeHref("grain_merchant", restricted("drying_shift:read", "stock_balance:read"))).toBe(
      "/secagem/turnos",
    );
    expect(activeNavHref("/secagem/silos", NAV_ITEMS)).toBe("/secagem/secadores");
    expect(activeNavHref("/secagem/custo/o-que-entra", NAV_ITEMS)).toBe("/secagem/custo");
  });
});
