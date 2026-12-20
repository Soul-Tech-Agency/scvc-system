import { configure, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { aCompany, aStockBalance } from "@/test/factories";
import { resetNavigation } from "@/test/navigation";

import { renderPage, serveBalances } from "../test/helpers";
import { StockBalancesPage } from "./stock-balances-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const COVER_ADVICE =
  "Algum saldo está abaixo de zero. Para cobrir o de um parceiro, registre a entrada do produto para ele, a venda da empresa para ele ou uma transferência de outro parceiro. Para cobrir o do estoque da companhia, registre uma entrada ou um ajuste de «Aumentar o saldo»";
const MERCHANT_NOTICE = `${COVER_ADVICE}; no fechamento da safra, você escolhe se ele vira sobra técnica ou se cobre com uma entrada.`;
const FARM_NOTICE = `${COVER_ADVICE}.`;

const companyMilho = aStockBalance({
  product_id: "m1",
  product_name: "Milho",
  subcategory: "corn",
  harvest_id: "hm",
  harvest_name: "Milho safrinha 2026",
  quantity: -24_414_130,
  negative: true,
});

const partnerSoja = aStockBalance({
  owner_id: "pj",
  owner_name: "João da Silva",
  quantity: 12_500_000,
});

describe("StockBalancesPage: the company's own grain stock below zero (#145, AC-15)", () => {
  beforeEach(() => resetNavigation());

  it("shows the sacas on top and the kilos below on every grain row, the partners' too", async () => {
    serveBalances(() => [companyMilho, partnerSoja]);
    renderPage(<StockBalancesPage />);

    const table = await screen.findByRole("table", { name: "Saldos de estoque" });
    const rows = within(table).getAllByRole("row");
    expect(rows[1].textContent).toMatch(/negativo:\s*−406,90\s+sc\s*−24\.414,13\s+kg/);
    expect(rows[2].textContent).toMatch(/208,33\s+sc\s*12\.500\s+kg/);
  });

  it("marks the company's negative row with the badge and keeps only Registrar movimento", async () => {
    serveBalances(() => [companyMilho]);
    renderPage(<StockBalancesPage />);

    const table = await screen.findByRole("table", { name: "Saldos de estoque" });
    const row = within(table).getAllByRole("row")[1];
    expect(row).toHaveTextContent("Estoque da companhia");
    expect(within(row).getByText("Saldo negativo")).toBeInTheDocument();
    expect(within(row).getAllByText("—").length).toBeGreaterThan(0);

    await userEvent.click(
      within(row).getByRole("button", { name: "Ações de Milho, Estoque da companhia, Milho safrinha 2026" }),
    );
    const register = await screen.findByRole("menuitem", { name: "Registrar movimento" });
    expect(register.getAttribute("href")).toContain("dono=companhia");
    expect(screen.queryByRole("menuitem", { name: "Registrar transferência" })).toBeNull();
  });

  it("tells a cerealista that the choice comes at the harvest closing", async () => {
    serveBalances(() => [companyMilho]);
    renderPage(<StockBalancesPage />);

    expect(await screen.findByText(MERCHANT_NOTICE)).toBeInTheDocument();
    expect(screen.getByText("1 saldo negativo.")).toBeInTheDocument();
  });

  it("ends a farm's notice after the cover advice, with no sentence about the closing", async () => {
    serveBalances(() => [companyMilho]);
    renderPage(<StockBalancesPage />, { company: aCompany({ kind: "farm" }) });

    expect(await screen.findByText(FARM_NOTICE)).toBeInTheDocument();
    expect(screen.queryByText(MERCHANT_NOTICE)).toBeNull();
  });

  it("says no balance is negative when the filter alone finds none", async () => {
    serveBalances(() => [partnerSoja]);
    renderPage(<StockBalancesPage />, { searchParams: "?negativo=sim" });

    expect(await screen.findByText("Nenhum saldo negativo")).toBeInTheDocument();
    expect(screen.getByText("Nenhum saldo está negativo agora.")).toBeInTheDocument();
  });
});
