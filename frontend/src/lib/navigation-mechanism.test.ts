import { ClipboardList, Gauge, House, ListTodo, Sun } from "lucide-react";
import { describe, expect, it } from "vitest";

import type { Membership } from "@/lib/permissions";

import {
  EMPLOYEE_ONLY,
  NAV_GROUPS,
  activeNavHref,
  homeHref,
  kindsForHref,
  navItemKinds,
  needsEmployeeLink,
  visibleNavigation,
  type NavItem,
} from "./navigation";

const owner: Membership = { role: "owner", permissions: [] };
const restricted = (...permissions: string[]): Membership => ({ role: "restricted", permissions });
const EVERY: NavItem["kinds"] = ["farm", "grain_merchant"];

const inicio: NavItem = { group: "my_work", label: "Início", href: "/inicio", icon: House, kinds: EVERY, requires: EMPLOYEE_ONLY };
const hoje: NavItem = { group: "tasks", label: "Hoje", href: "/tarefas/hoje", icon: Sun, kinds: EVERY };
const tarefas: NavItem = { group: "tasks", label: "Tarefas", href: "/tarefas", icon: ListTodo, kinds: EVERY, requires: "task:read" };
const capacity: NavItem = {
  group: "commercial",
  label: "Capacidade de recebimento",
  href: "/comercial/capacidade-de-recebimento",
  icon: Gauge,
  kinds: ["grain_merchant"],
  requires: "receiving_capacity:read",
};
const position: NavItem = {
  group: "commercial",
  label: "Posição da safra",
  href: "/comercial/posicao-da-safra",
  icon: ClipboardList,
  kinds: EVERY,
  requires: "finance_report:read",
  alsoActiveFor: ["/comercial/fechamentos-de-safra"],
};
const turnos: NavItem = { group: "drying", label: "Turnos", href: "/secagem/turnos", icon: ClipboardList, kinds: EVERY, requires: "drying_shift:read" };

function labels(sections: ReturnType<typeof visibleNavigation>) {
  return sections.map((section) => [section.label, section.items.map((item) => item.label)]);
}

describe("the groups of the sidebar (4)", () => {
  it("keeps the order of the design system", () => {
    expect(NAV_GROUPS.map((group) => group.label)).toEqual([
      "Geral",
      "Meu trabalho",
      "Lavoura",
      "Balança",
      "Secagem",
      "Estoque",
      "Comercial",
      "Financeiro",
      "Fiscal",
      "Tarefas",
      "Fichas e formulários",
      "Equipe",
      "Monitoramento",
      "Cadastros",
      "Companhia",
      "Auditoria",
    ]);
  });

  it("lets the narrower of the group and the row decide the kinds", () => {
    expect(navItemKinds(capacity)).toEqual(["grain_merchant"]);
    expect(navItemKinds(turnos)).toEqual(["grain_merchant"]);
    expect(labels(visibleNavigation("farm", owner, [capacity, position, turnos]))).toEqual([
      ["Comercial", ["Posição da safra"]],
    ]);
    expect(labels(visibleNavigation("grain_merchant", owner, [capacity, position, turnos]))).toEqual([
      ["Secagem", ["Turnos"]],
      ["Comercial", ["Capacidade de recebimento", "Posição da safra"]],
    ]);
  });

  it("finds the kinds of a row's page, for the not available state", () => {
    expect(kindsForHref("/comercial/capacidade-de-recebimento", [capacity])).toEqual(["grain_merchant"]);
    expect(kindsForHref("/balanca/tickets")).toEqual(["grain_merchant"]);
    expect(kindsForHref("/comercial/posicao-da-safra")).toEqual(expect.arrayContaining(["grain_merchant", "farm"]));
    expect(kindsForHref("/nada")).toBeNull();
  });

  it("shows Meu trabalho only to a linked employee, whatever the role", () => {
    expect(labels(visibleNavigation("farm", owner, [inicio]))).toEqual([]);
    expect(labels(visibleNavigation("farm", restricted(), [inicio], { isEmployee: true }))).toEqual([
      ["Meu trabalho", ["Início"]],
    ]);
    expect(needsEmployeeLink([inicio, hoje])).toBe(true);
    expect(needsEmployeeLink([hoje])).toBe(false);
    expect(needsEmployeeLink()).toBe(true);
  });
});

describe("the active item", () => {
  it("is the longest matching route, counting alsoActiveFor", () => {
    const items = [hoje, tarefas, position];
    expect(activeNavHref("/tarefas/hoje", items)).toBe("/tarefas/hoje");
    expect(activeNavHref("/tarefas/12", items)).toBe("/tarefas");
    expect(activeNavHref("/comercial/fechamentos-de-safra/novo", items)).toBe("/comercial/posicao-da-safra");
    expect(activeNavHref("/comercial/fechamentos", items)).toBeNull();
  });
});

describe("the home rule (Q144)", () => {
  const items = [inicio, turnos, hoje, tarefas];

  it("sends an employee who sees only what every member sees to Início", () => {
    expect(homeHref("farm", restricted(), items, { isEmployee: true })).toBe("/inicio");
  });

  it("sends anyone with a work entry to the first one, employee or not", () => {
    expect(homeHref("grain_merchant", restricted("drying_shift:read", "task:read"), items, { isEmployee: true })).toBe(
      "/secagem/turnos",
    );
    expect(homeHref("farm", restricted("task:read"), items)).toBe("/tarefas");
  });

  it("sends a member who is not an employee and reads nothing to Hoje", () => {
    expect(homeHref("farm", restricted(), items)).toBe("/tarefas/hoje");
  });
});
