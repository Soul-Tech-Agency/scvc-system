import { screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, setLocation } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { PartnerSectionNav } from "./partner-section-nav";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const row = {
  partner_id: "p1",
  partner_name: "Sócio A",
  company_owes_total: 0,
  shareholder_owes_total: 0,
  net: 0,
  grain_value_missing: false,
};

beforeEach(() => {
  resetNavigation();
  setLocation("/parceiros/p1");
  server.use(http.get("/shareholder-positions", ({ response }) => response(200).json({ data: [row] })));
});

describe("PartnerSectionNav for a sócio", () => {
  it("links the position of a current sócio", async () => {
    renderInCompany(<PartnerSectionNav partnerId="p1" />);
    expect(await screen.findByRole("link", { name: "Posição do sócio" })).toHaveAttribute("href", "/parceiros/p1/posicao");
  });

  it("keeps the tab on the position page when the list of sócios fails", () => {
    server.use(http.get("/shareholder-positions", ({ response }) => response.untyped(Response.error())));
    setLocation("/parceiros/p1/posicao");
    renderInCompany(<PartnerSectionNav partnerId="p1" current="position" />);
    expect(screen.getByRole("link", { name: "Posição do sócio" })).toHaveAttribute("aria-current", "page");
  });

  it("has no position without shareholder_account:read", () => {
    renderInCompany(<PartnerSectionNav partnerId="p1" />, {
      membership: restrictedTo("partner:read", "withholding_tax:read"),
    });
    expect(screen.queryByRole("link", { name: "Posição do sócio" })).not.toBeInTheDocument();
  });
});
