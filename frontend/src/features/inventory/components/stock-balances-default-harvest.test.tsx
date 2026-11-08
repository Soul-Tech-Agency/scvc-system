import { configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { setDefaultHarvestId } from "@/lib/default-harvest";
import { aHarvest } from "@/test/factories";

import { activeCompany, lastQuery, renderPage, serveBalances, serveHarvests } from "../test/helpers";
import { StockBalancesPage } from "./stock-balances-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const USER = "01960000-0000-7000-8000-0000000000b1";
const soy = aHarvest();

describe("the default harvest on the stock balances", () => {
  it("starts filtered by the default harvest", async () => {
    serveHarvests(() => [soy]);
    setDefaultHarvestId({ userId: USER, companyId: activeCompany.id }, soy.id);
    const balances = serveBalances(() => []);
    renderPage(<StockBalancesPage />, { userId: USER });

    await waitFor(() => expect(lastQuery(balances).get("harvest_id")).toBe(soy.id));
    expect(await screen.findByRole("combobox", { name: "Safra: Soja 2025/26" })).toBeInTheDocument();
  });

  it("shows every harvest of a product opened from a link", async () => {
    serveHarvests(() => [soy]);
    setDefaultHarvestId({ userId: USER, companyId: activeCompany.id }, soy.id);
    const balances = serveBalances(() => []);
    renderPage(<StockBalancesPage />, { userId: USER, searchParams: "?produto=p1&safra=todas" });

    await waitFor(() => expect(balances.queries.length).toBeGreaterThan(0));
    expect(lastQuery(balances).has("harvest_id")).toBe(false);
    expect(await screen.findByRole("combobox", { name: "Safra: Todas" })).toBeInTheDocument();
  });

  it("counts the default as a filter, shows the chip and clears to all harvests", async () => {
    serveHarvests(() => [soy]);
    setDefaultHarvestId({ userId: USER, companyId: activeCompany.id }, soy.id);
    const balances = serveBalances(() => []);
    const user = userEvent.setup();
    renderPage(<StockBalancesPage />, { userId: USER });

    await waitFor(() => expect(lastQuery(balances).get("harvest_id")).toBe(soy.id));
    await user.click((await screen.findAllByRole("button", { name: /Limpar filtros/ }))[0]);

    await waitFor(() => expect(lastQuery(balances).has("harvest_id")).toBe(false));
    await waitFor(() => expect(screen.queryByRole("button", { name: /Limpar filtros/ })).not.toBeInTheDocument());
  });

  it("does not count the main-row safra in the Mais filtros badge", async () => {
    serveHarvests(() => [soy]);
    setDefaultHarvestId({ userId: USER, companyId: activeCompany.id }, soy.id);
    const balances = serveBalances(() => []);
    renderPage(<StockBalancesPage />, { userId: USER });

    await waitFor(() => expect(lastQuery(balances).get("harvest_id")).toBe(soy.id));
    const more = await screen.findByRole("button", { name: /Mais filtros/ });
    expect(more).not.toHaveTextContent(/filtro ativo|filtros ativos/);
  });
});
