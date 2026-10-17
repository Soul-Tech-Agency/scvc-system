import { configure, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { resetNavigation, router, setLocation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { renderPage } from "../test/helpers";
import { aWithholdingTax, servePurchaseWithholdings, serveWithholdingTaxes } from "../test/withholdings";
import { WithholdingsPage } from "./withholdings-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 2_000 });

describe("WithholdingsPage: the entry of the menu for a member who may only read the taxes", () => {
  beforeEach(() => {
    resetNavigation();
    setLocation("/financeiro/impostos-retidos");
  });

  it("opens Impostos cadastrados instead of a dead end (design system, navigation: opens the first tab the member may read)", async () => {
    serveWithholdingTaxes([aWithholdingTax()]);
    renderPage(<WithholdingsPage />, { membership: restrictedTo("withholding_tax:read") });
    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/financeiro/impostos-retidos/impostos"));
  });

  it("does not redirect a member who can read the purchases", async () => {
    serveWithholdingTaxes([aWithholdingTax()]);
    servePurchaseWithholdings(() => []);
    renderPage(<WithholdingsPage />, { membership: restrictedTo("purchase:read", "withholding_tax:read") });
    await screen.findByRole("heading", { level: 1, name: "Impostos retidos" });
    expect(router.replace).not.toHaveBeenCalled();
  });
});
