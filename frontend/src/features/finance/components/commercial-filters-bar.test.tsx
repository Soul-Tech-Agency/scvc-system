import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";

import { aHarvest, aProduct } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";

import { aPurchase, aSale, aWithdrawal } from "../test/factories";
import {
  renderPage,
  servePartners,
  servePurchases,
  serveHarvests,
  serveProducts,
  serveSales,
  serveWithdrawals,
} from "../test/helpers";
import { PurchasesPage } from "./purchases-page";
import { SalesPage } from "./sales-page";
import { WithdrawalsPage } from "./withdrawals-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const product = aProduct();
const harvest = aHarvest();

function setup(searchParams = "") {
  const purchases = servePurchases(() => [aPurchase()]);
  servePartners([]);
  serveProducts([product]);
  serveHarvests([harvest]);
  const updates: URLSearchParams[] = [];
  renderPage(<PurchasesPage />, { searchParams, onUrlUpdate: (event) => updates.push(event.searchParams) });
  return { purchases, updates };
}

afterEach(() => setViewportWidth(1280));

function lastList(served: { queries: URLSearchParams[] }): URLSearchParams {
  const lists = served.queries.filter((query) => query.get("per_page") !== "1");
  return lists[lists.length - 1] ?? new URLSearchParams();
}

describe("commercial lists filter bar (6.26)", () => {
  it("shows Período, Produtor and Situação and keeps Produto and Safra in Mais filtros", async () => {
    setup();
    await screen.findByRole("table", { name: "Lista de compras de grão" });
    const bar = screen.getByRole("group", { name: "Filtros da lista" });

    expect(within(bar).getByRole("button", { name: /Período/ })).toBeInTheDocument();
    expect(within(bar).getByRole("combobox", { name: /Produtor/ })).toBeInTheDocument();
    expect(within(bar).getByRole("combobox", { name: /Situação/ })).toBeInTheDocument();
    expect(within(bar).queryByRole("combobox", { name: /^Produto:/ })).not.toBeInTheDocument();
    expect(within(bar).queryByRole("combobox", { name: /^Safra:/ })).not.toBeInTheDocument();

    await userEvent.click(within(bar).getByRole("button", { name: "Mais filtros" }));
    const panel = await screen.findByRole("dialog", { name: "Mais filtros" });
    expect(within(panel).getByRole("combobox", { name: /^Produto:/ })).toBeInTheDocument();
    expect(within(panel).getByRole("combobox", { name: /^Safra:/ })).toBeInTheDocument();
  });

  it("uses the Compradores label on sales and the same split on withdrawals", async () => {
    serveSales(() => [aSale()]);
    servePartners([]);
    serveProducts([product]);
    serveHarvests([harvest]);
    const sales = renderPage(<SalesPage />);
    await screen.findByRole("table");
    expect(screen.getByRole("combobox", { name: /Comprador/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Mais filtros" })).toBeInTheDocument();
    sales.unmount();

    serveWithdrawals(() => [aWithdrawal()]);
    renderPage(<WithdrawalsPage />);
    await screen.findByRole("table");
    expect(screen.getByRole("combobox", { name: /Produtor/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Mais filtros" })).toBeInTheDocument();
  });

  it("shows a hidden active filter as a chip with the count, and removes it", async () => {
    const { purchases, updates } = setup(`?produto=${product.id}&safra=${harvest.id}`);
    await screen.findByRole("table", { name: "Lista de compras de grão" });
    expect(lastList(purchases).get("product_id")).toBe(product.id);

    const trigger = screen.getByRole("button", { name: /^Mais filtros/ });
    expect(trigger).toHaveAccessibleName("Mais filtros 2 filtros ativos");
    const chips = screen.getByRole("list", { name: "Filtros aplicados" });
    const productChip = await within(chips).findByRole("button", {
      name: `Produto: ${product.name} (remover filtro)`,
    });
    expect(
      within(chips).getByRole("button", { name: `Safra: ${harvest.name} (remover filtro)` }),
    ).toBeInTheDocument();

    await userEvent.click(productChip);
    await waitFor(() => expect(lastList(purchases).has("product_id")).toBe(false));
    expect(updates.at(-1)?.get("produto")).toBeNull();
    expect(lastList(purchases).get("harvest_id")).toBe(harvest.id);
    expect(screen.getByRole("button", { name: /^Mais filtros/ })).toHaveAccessibleName(
      "Mais filtros 1 filtro ativo",
    );
  });

  it("clears the hidden filters with Limpar filtros", async () => {
    const { purchases } = setup(`?produto=${product.id}`);
    await screen.findByRole("table", { name: "Lista de compras de grão" });
    await userEvent.click(screen.getByRole("button", { name: "Limpar filtros" }));
    await waitFor(() => expect(lastList(purchases).has("product_id")).toBe(false));
    expect(screen.queryByRole("list", { name: "Filtros aplicados" })).not.toBeInTheDocument();
  });

  it("keeps every filter reachable in the sheet on a phone, applying on Aplicar", async () => {
    setViewportWidth(375);
    const { purchases } = setup();
    await screen.findByRole("button", { name: /^Filtros/ });
    const bar = screen.getByRole("group", { name: "Filtros da lista" });
    expect(within(bar).queryByRole("combobox", { name: /Situação/ })).not.toBeInTheDocument();

    await userEvent.click(within(bar).getByRole("button", { name: "Filtros" }));
    const sheet = await screen.findByRole("dialog", { name: "Filtros" });
    expect(within(sheet).getByRole("heading", { name: "Principais" })).toBeInTheDocument();
    expect(within(sheet).getByRole("heading", { name: "Outros" })).toBeInTheDocument();
    for (const name of [/Produtor/, /Situação/, /^Produto:/, /^Safra:/]) {
      expect(within(sheet).getByRole("combobox", { name })).toBeInTheDocument();
    }

    await userEvent.click(within(sheet).getByRole("combobox", { name: /Situação/ }));
    await userEvent.click(await screen.findByRole("option", { name: "Sem preço" }));
    expect(lastList(purchases).has("status")).toBe(false);
    await userEvent.click(within(sheet).getByRole("button", { name: "Aplicar" }));
    await waitFor(() => expect(lastList(purchases).get("status")).toBe("pending"));
    expect(
      await screen.findByRole("button", { name: "Situação: Sem preço (remover filtro)" }),
    ).toBeInTheDocument();
  });
});
