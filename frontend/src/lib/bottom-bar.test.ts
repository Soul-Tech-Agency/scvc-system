import { describe, expect, it } from "vitest";

import { bottomBarItems } from "./bottom-bar";
import { NAV_ITEMS, isNavItemVisible, type CompanyKind } from "./navigation";
import type { Membership } from "./permissions";

const owner: Membership = { role: "owner", permissions: [] };
const can = (...permissions: string[]): Membership => ({ role: "restricted", permissions });

type Case = readonly [
  who: string,
  kind: CompanyKind,
  membership: Membership,
  isEmployee: boolean,
  labels: readonly string[],
  hasMore: boolean,
];

const CASES: readonly Case[] = [
  ["the owner of a grain merchant", "grain_merchant", owner, false, ["Dashboard", "Tickets", "A pagar", "Saldos"], true],
  ["the owner of a farm", "farm", owner, false, ["Dashboard", "Aplicações", "Colheitas", "A pagar"], true],
  ["a scale operator", "grain_merchant", can("ticket:read", "stock_balance:read"), false, ["Dashboard", "Tickets", "Saldos", "Minhas tarefas"], true],
  ["whoever only creates manual tickets", "grain_merchant", can("manual_ticket:create"), false, ["Novo ticket", "Minhas tarefas", "Hoje"], true],
  ["whoever reads tickets and nothing else", "grain_merchant", can("ticket:read"), false, ["Tickets", "Minhas tarefas", "Hoje"], true],
  ["a farm manager", "farm", can("field_application:read", "field_harvest:read", "field:read"), false, ["Aplicações", "Colheitas", "Talhões", "Minhas tarefas"], true],
  ["an employee who can't see Dashboard", "farm", can("field_application:read"), true, ["Meu ponto", "Aplicações", "Minhas tarefas", "Início"], true],
  ["an employee who sees Dashboard", "farm", can("title:read"), true, ["Dashboard", "A pagar", "A receber", "Minhas tarefas"], true],
  ["an employee without permissions", "farm", can(), true, ["Início", "Meu ponto", "Minhas tarefas"], false],
  ["a member without permissions", "grain_merchant", can(), false, ["Início", "Minhas tarefas"], false],
  ["whoever only walks the round", "farm", can("observation:create"), false, ["Minhas tarefas", "Hoje", "Vistoria"], true],
  ["whoever walks the round and reads it", "farm", can("observation:create", "observation:read"), false, ["Minhas tarefas", "Hoje", "Vistoria", "Relatório do dia"], true],
  ["an employee who only walks the round", "farm", can("observation:create"), true, ["Meu ponto", "Minhas tarefas", "Início", "Hoje"], true],
  ["whoever is filled from the menu", "farm", can("product:read", "partner:read"), false, ["Minhas tarefas", "Produtos", "Hoje", "Parceiros"], true],
];

describe("bottomBarItems", () => {
  it.each(CASES)("chooses for %s", (_who, kind, membership, isEmployee, labels, hasMore) => {
    const bar = bottomBarItems(kind, membership, { isEmployee });

    expect(bar.destinations.map((each) => each.label)).toEqual(labels);
    expect(bar.hasMore).toBe(hasMore);
  });

  it("gives the place of a missing destination to the next one of the list", () => {
    const { destinations } = bottomBarItems("grain_merchant", can("title:read", "contract:read", "sale:read"));

    expect(destinations.map((each) => each.label)).toEqual(["Dashboard", "A pagar", "Contratos", "A receber"]);
  });

  it("skips a label that does not fit, in favor of the next one", () => {
    const { destinations } = bottomBarItems("farm", can("movement:read", "partner:read"));

    expect(destinations.map((each) => each.label)).toEqual(["Minhas tarefas", "Saídas na cerealista", "Hoje", "Parceiros"]);
  });

  it("never fills with an item that waits for the permission catalog", () => {
    const { destinations } = bottomBarItems("farm", can("camera:read"), { catalog: ["camera:read"] });

    expect(destinations.map((each) => each.label)).toEqual(["Minhas tarefas", "Hoje"]);
  });

  it("never shows what the menu hides, for any single permission", () => {
    const permissions = [...new Set(NAV_ITEMS.flatMap((item) => item.requires ?? []))];
    for (const kind of ["farm", "grain_merchant"] as const) {
      for (const permission of permissions) {
        for (const isEmployee of [true, false]) {
          const { destinations } = bottomBarItems(kind, can(permission), { isEmployee });
          expect(destinations.length).toBeLessThanOrEqual(4);
          for (const { item } of destinations) {
            expect(isNavItemVisible(item, kind, can(permission), { isEmployee })).toBe(true);
          }
        }
      }
    }
  });
});
