import { screen, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { aCompany } from "@/test/factories";
import { resetNavigation, setLocation } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { PartnerSectionNav } from "./partner-section-nav";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

beforeEach(() => {
  resetNavigation();
  setLocation("/parceiros/p1");
});

describe("PartnerSectionNav", () => {
  it("links the partner's three pages for an owner, marking the current one", () => {
    renderInCompany(<PartnerSectionNav partnerId="p1" />);

    const nav = screen.getByRole("navigation", { name: "Páginas do parceiro" });
    const links = within(nav).getAllByRole("link");
    expect(links.map((link) => [link.textContent, link.getAttribute("href")])).toEqual([
      ["Dados", "/parceiros/p1"],
      ["Contas para pagamento", "/parceiros/p1/contas-para-pagamento"],
      ["Impostos retidos", "/parceiros/p1/impostos-retidos"],
    ]);
    expect(links[0]).toHaveAttribute("aria-current", "page");
  });

  it("shows only the pages the member may open", () => {
    renderInCompany(<PartnerSectionNav partnerId="p1" />, {
      membership: restrictedTo("partner:read", "withholding_tax:read"),
    });

    const nav = screen.getByRole("navigation", { name: "Páginas do parceiro" });
    expect(within(nav).getAllByRole("link").map((link) => link.textContent)).toEqual([
      "Dados",
      "Impostos retidos",
    ]);
  });

  it("leaves the withheld taxes out in a farm, which has none", () => {
    renderInCompany(<PartnerSectionNav partnerId="p1" />, { company: aCompany({ kind: "farm" }) });

    const nav = screen.getByRole("navigation", { name: "Páginas do parceiro" });
    expect(within(nav).getAllByRole("link").map((link) => link.textContent)).toEqual([
      "Dados",
      "Contas para pagamento",
    ]);
  });

  it("is not drawn when only Dados would show", () => {
    renderInCompany(<PartnerSectionNav partnerId="p1" />, {
      membership: restrictedTo("partner:read"),
    });

    expect(screen.queryByRole("navigation")).not.toBeInTheDocument();
  });
});
