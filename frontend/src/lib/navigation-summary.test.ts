import { describe, expect, it } from "vitest";

import type { Membership } from "@/lib/permissions";

import { NAV_ITEMS, activeNavHref, homeHref, visibleNavigation } from "./navigation";

const owner: Membership = { role: "owner", permissions: [] };
const restricted = (...permissions: string[]): Membership => ({ role: "restricted", permissions });

describe("the Resumo entry of the sidebar", () => {
  it("is the first entry for every member of both company kinds, and opens the panel", () => {
    for (const kind of ["farm", "grain_merchant"] as const) {
      for (const membership of [owner, restricted("contract:read"), restricted("partner:read"), restricted()]) {
        const [first] = visibleNavigation(kind, membership, NAV_ITEMS, { isEmployee: true });
        expect(first.label).toBe("Geral");
        expect(first.items.map((item) => [item.label, item.href])).toEqual([["Resumo", "/painel"]]);
      }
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
