import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { setDefaultHarvestId } from "@/lib/default-harvest";
import { aHarvest } from "@/test/factories";

import { activeCompany, lastQuery, renderPage, serveContracts, serveHarvests, servePurchases } from "../test/helpers";
import { ContractsPage } from "./contracts-page";
import { PurchasesPage } from "./purchases-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

const USER = "01960000-0000-7000-8000-0000000000b1";
const soy = aHarvest();
const corn = aHarvest({ id: "01960000-0000-7000-8000-0000000000f2", name: "Milho 2025", starts_on: "2025-02-01" });

function chooseDefault(harvestId: string) {
  setDefaultHarvestId({ userId: USER, companyId: activeCompany.id }, harvestId);
}

describe("the default harvest on the contracts list", () => {
  it("starts filtered by the default harvest", async () => {
    serveHarvests([soy, corn]);
    chooseDefault(corn.id);
    const contracts = serveContracts(() => []);
    renderPage(<ContractsPage />, { userId: USER });

    await waitFor(() => expect(lastQuery(contracts).get("harvest_id")).toBe(corn.id));
    expect(await screen.findByRole("combobox", { name: "Safra: Milho 2025" })).toBeInTheDocument();
    const bar = screen.getByRole("group", { name: "Filtros da lista" });
    expect(within(bar).queryByRole("button", { name: "Limpar filtros" })).not.toBeInTheDocument();
  });

  it("lets an explicit safra in the URL win over the default", async () => {
    serveHarvests([soy, corn]);
    chooseDefault(corn.id);
    const contracts = serveContracts(() => []);
    renderPage(<ContractsPage />, { userId: USER, searchParams: `?safra=${soy.id}` });

    await waitFor(() => expect(lastQuery(contracts).get("harvest_id")).toBe(soy.id));
    expect(contracts.queries.every((query) => query.get("harvest_id") !== corn.id)).toBe(true);
  });

  it("shows all harvests when the screen chooses them, without changing the default", async () => {
    serveHarvests([soy, corn]);
    chooseDefault(corn.id);
    const contracts = serveContracts(() => []);
    const urls: string[] = [];
    renderPage(<ContractsPage />, {
      userId: USER,
      onUrlUpdate: (event) => urls.push(event.queryString),
    });
    const user = userEvent.setup();

    await user.click(await screen.findByRole("combobox", { name: "Safra: Milho 2025" }));
    await user.click(await screen.findByRole("option", { name: "Todas as safras" }));

    await waitFor(() => expect(lastQuery(contracts).has("harvest_id")).toBe(false));
    expect(urls.at(-1)).toContain("safra=todas");
    expect(window.localStorage.getItem(`safra_padrao:${USER}:${activeCompany.id}`)).toBe(corn.id);
  });

  it("keeps all harvests without a default", async () => {
    serveHarvests([soy, corn]);
    const contracts = serveContracts(() => []);
    renderPage(<ContractsPage />, { userId: USER });

    expect(await screen.findByRole("combobox", { name: "Safra: Todas" })).toBeInTheDocument();
    expect(lastQuery(contracts).has("harvest_id")).toBe(false);
  });
});

describe("the default harvest on the purchases list", () => {
  it("starts filtered by the default harvest and shows it as a chip", async () => {
    serveHarvests([soy, corn]);
    chooseDefault(soy.id);
    const purchases = servePurchases(() => []);
    renderPage(<PurchasesPage />, { userId: USER });

    await waitFor(() => expect(purchases.queries.some((query) => query.get("harvest_id") === soy.id)).toBe(true));
    expect(await screen.findByRole("button", { name: "Safra: Soja 2025/26 (remover filtro)" })).toBeInTheDocument();
  });

  it("ignores the default when the list comes from a contract", async () => {
    serveHarvests([soy, corn]);
    chooseDefault(soy.id);
    serveContracts(() => []);
    const purchases = servePurchases(() => []);
    renderPage(<PurchasesPage />, { userId: USER, searchParams: "?contrato=01960000-0000-7000-8000-0000000000e1" });

    await waitFor(() => expect(purchases.queries.length).toBeGreaterThan(0));
    await screen.findByRole("button", { name: /Só deste contrato/ });
    expect(purchases.queries.some((query) => query.has("harvest_id"))).toBe(false);
  });
});
