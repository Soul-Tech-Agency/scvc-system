import { configure, screen, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { aStockBalance } from "@/test/factories";
import { resetNavigation } from "@/test/navigation";

import { renderPage, serveBalances } from "../test/helpers";
import { StockBalancesPage } from "./stock-balances-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const companyMilho = aStockBalance({
  product_id: "m1",
  product_name: "Milho",
  subcategory: "corn",
  harvest_id: "hm",
  harvest_name: "Milho safrinha 2026",
  quantity: -24_414_130,
  negative: true,
});

const partnerNegative = aStockBalance({
  owner_id: "pj",
  owner_name: "João da Silva",
  quantity: -3_000_000,
  negative: true,
});

const diesel = aStockBalance({
  product_id: "d1",
  product_name: "Diesel",
  category: "fuel",
  subcategory: null,
  unit: "liter",
  harvest_id: null,
  harvest_name: null,
  quantity: 3_000_000,
});

describe("StockBalancesPage, QA of #145 AC-15", () => {
  beforeEach(() => resetNavigation());

  it("shows a negative partner's grain row with the sacas on top, the kilos below, and the same badge", async () => {
    serveBalances(() => [partnerNegative]);
    renderPage(<StockBalancesPage />);

    const table = await screen.findByRole("table", { name: "Saldos de estoque" });
    const row = within(table).getAllByRole("row")[1];
    expect(row.textContent).toMatch(/negativo:\s*−50,00\s+sc\s*−3\.000\s+kg/);
    expect(within(row).getByText("Saldo negativo")).toBeInTheDocument();
  });

  it("keeps a product that is not grain in its own unit only", async () => {
    serveBalances(() => [diesel]);
    renderPage(<StockBalancesPage />);

    const table = await screen.findByRole("table", { name: "Saldos de estoque" });
    const row = within(table).getAllByRole("row")[1];
    expect(row.textContent).toMatch(/3\.000\s+L/);
    expect(row.textContent).not.toMatch(/\bsc\b/);
  });

  it("asks the API for the negative balances alone, the company's included, when the filter is on", async () => {
    const served = serveBalances(() => [companyMilho, partnerNegative]);
    renderPage(<StockBalancesPage />, { searchParams: "?negativo=sim" });

    const table = await screen.findByRole("table", { name: "Saldos de estoque" });
    expect(within(table).getAllByRole("row")).toHaveLength(3);
    expect(served.queries.at(-1)?.get("negative")).toBe("true");
    expect(served.queries.at(-1)?.get("company_stock")).toBeNull();
  });

  it("has no serious accessibility violation with the notice and a company negative row", async () => {
    serveBalances(() => [companyMilho, partnerNegative, diesel]);
    renderPage(<StockBalancesPage />);

    await screen.findByRole("table", { name: "Saldos de estoque" });
    await screen.findByText("2 saldos negativos.");
    expect(await seriousAxeViolations()).toEqual([]);
  });
});
