import { describe, expect, it } from "vitest";

import type { Membership } from "@/lib/permissions";

import { NAV_ITEMS, activeNavHref, homeHref, visibleNavigation } from "./navigation";

const owner: Membership = { role: "owner", permissions: [] };
const restricted = (...permissions: string[]): Membership => ({ role: "restricted", permissions });

const dashboardEntries = (kind: "farm" | "grain_merchant", membership: Membership) =>
  visibleNavigation(kind, membership, NAV_ITEMS, { isEmployee: true })
    .filter((section) => section.label === "Geral")
    .flatMap((section) => section.items.map((item) => [item.label, item.href]));

describe("the Dashboard entry of the sidebar", () => {
  it("is the first entry of whoever may read a figure or a notice, in both kinds", () => {
    const readers = ["account:read", "title:read", "stock_balance:read", "contract:read"].map((code) => restricted(code));
    for (const kind of ["farm", "grain_merchant"] as const) {
      for (const membership of [owner, ...readers]) {
        expect(visibleNavigation(kind, membership)[0].label).toBe("Geral");
        expect(dashboardEntries(kind, membership)).toEqual([["Dashboard", "/painel"]]);
      }
      expect(visibleNavigation(kind, restricted(), NAV_ITEMS, { isEmployee: true })[0].label).toBe("Meu trabalho");
      expect(visibleNavigation(kind, restricted())[0].label).toBe("Meu trabalho");
    }
  });

  it.each(["finance_report:read", "receiving_capacity:read", "board_price:read"])(
    "shows with %s only in a cerealista, where the figure exists",
    (code) => {
      expect(dashboardEntries("grain_merchant", restricted(code))).toEqual([["Dashboard", "/painel"]]);
      expect(dashboardEntries("farm", restricted(code))).toEqual([]);
    },
  );

  it("is hidden from whoever may read no figure and no notice", () => {
    for (const membership of [restricted(), restricted("partner:read", "product:read", "harvest:read")]) {
      expect(dashboardEntries("farm", membership)).toEqual([]);
      expect(dashboardEntries("grain_merchant", membership)).toEqual([]);
    }
  });

  it("is current on the home, on the panel and on its editor, and nowhere else", () => {
    expect(activeNavHref("/", NAV_ITEMS)).toBe("/painel");
    expect(activeNavHref("/painel", NAV_ITEMS)).toBe("/painel");
    expect(activeNavHref("/painel/novo", NAV_ITEMS)).toBe("/painel");
    expect(activeNavHref("/parceiros", NAV_ITEMS)).toBe("/parceiros");
    expect(activeNavHref("/perfil", NAV_ITEMS)).toBeNull();
  });

  it("never becomes the target of the redirect from /", () => {
    for (const membership of [owner, restricted("contract:read"), restricted()]) {
      expect(homeHref("farm", membership, NAV_ITEMS)).not.toBe("/painel");
      expect(homeHref("grain_merchant", membership, NAV_ITEMS)).not.toBe("/painel");
    }
    expect(homeHref("farm", restricted(), NAV_ITEMS, { isEmployee: true })).toBe("/inicio");
  });
});
