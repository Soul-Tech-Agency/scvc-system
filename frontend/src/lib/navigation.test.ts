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
  it("shows every foundation item to an owner, in group order", () => {
    expect(labels(visibleNavigation("farm", owner))).toEqual([
      ["Cadastros", ["Parceiros"]],
      ["Companhia", ["Dados da companhia", "Membros", "Chaves de integração"]],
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
    expect(homeHref("farm", owner)).toBe("/parceiros");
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
