import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { setDefaultHarvestId } from "@/lib/default-harvest";
import { aHarvest, aStockBalance, errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import {
  activeCompany,
  isNegativeCountQuery,
  lastQuery,
  renderPage,
  serveBalances,
  serveHarvests,
} from "../test/helpers";
import { StockBalancesPage } from "./stock-balances-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const NOTICE =
  "Algum saldo está abaixo de zero. Para cobrir o de um parceiro, registre a entrada do produto para ele, a venda da empresa para ele ou uma transferência de outro parceiro. Para cobrir o do estoque da companhia, registre uma entrada ou um ajuste de «Aumentar o saldo»; no fechamento da safra, ele vira sobra técnica.";

const ureiaJoao = aStockBalance({
  product_id: "u1",
  product_name: "Ureia 46%",
  category: "fertilizer",
  subcategory: "urea",
  unit: "kilogram",
  owner_id: "p1",
  owner_name: "João da Silva",
  harvest_id: null,
  harvest_name: null,
  quantity: -250_000,
  negative: true,
  value: 0,
  average_cost: null,
});
const sojaMaria = aStockBalance({
  owner_id: "p2",
  owner_name: "Maria Souza",
  quantity: -1_200_000,
  negative: true,
});
const diesel = aStockBalance({
  product_id: "d1",
  product_name: "Diesel S10",
  category: "fuel",
  subcategory: "diesel_s10",
  unit: "liter",
  harvest_id: null,
  harvest_name: null,
  quantity: 3_000_000,
  value: 1_830_000,
  average_cost: 610,
});

describe("StockBalancesPage: negative balances (AC-18 to AC-21)", () => {
  beforeEach(() => resetNavigation());

  it("shows a negative row of any product with its minus sign, the badge, and no average cost", async () => {
    serveBalances(() => [ureiaJoao, sojaMaria, diesel]);
    renderPage(<StockBalancesPage />);

    const table = await screen.findByRole("table", { name: "Saldos de estoque" });
    const rows = within(table).getAllByRole("row");

    expect(rows[1]).toHaveTextContent("−250 kg");
    expect(within(rows[1]).getByText("Saldo negativo")).toBeInTheDocument();
    expect(within(rows[1]).getAllByText("negativo:").length).toBeGreaterThan(0);
    expect(within(rows[1]).queryByText(/R\$ \d.* \/ kg/)).toBeNull();
    expect(rows[1]).toHaveTextContent("R$ 0,00");

    expect(rows[2]).toHaveTextContent("−1.200 kg");
    expect(rows[2]).toHaveTextContent("−20,00 sc");
    expect(within(rows[2]).getByText("Saldo negativo")).toBeInTheDocument();

    expect(within(rows[3]).queryByText("Saldo negativo")).toBeNull();
    expect(within(rows[3]).queryByText("negativo:")).toBeNull();
  });

  it("shows the company's own grain stock below zero like a partner's, with only Registrar movimento (#145, N21, Q2)", async () => {
    const companySoja = aStockBalance({
      harvest_name: "Milho safrinha 2026",
      product_name: "Milho",
      quantity: -24_414_130,
      negative: true,
    });
    serveBalances(() => [companySoja]);
    renderPage(<StockBalancesPage />);

    const table = await screen.findByRole("table", { name: "Saldos de estoque" });
    const row = within(table).getAllByRole("row")[1];
    expect(row).toHaveTextContent("Estoque da companhia");
    expect(row).toHaveTextContent("−24.414,13 kg");
    expect(row).toHaveTextContent("−406,90 sc");
    expect(within(row).getByText("Saldo negativo")).toBeInTheDocument();
    expect(within(row).getAllByText("negativo:").length).toBeGreaterThan(0);

    await userEvent.click(
      screen.getByRole("button", { name: "Ações de Milho, Estoque da companhia, Milho safrinha 2026" }),
    );
    expect(screen.getByRole("menuitem", { name: "Registrar movimento" })).toHaveAttribute(
      "href",
      expect.stringContaining("dono=companhia"),
    );
    expect(screen.queryByRole("menuitem", { name: "Registrar transferência" })).toBeNull();
  });

  it("shows the notice with the company-wide count, whatever filter is on, and no dismiss", async () => {
    const served = serveBalances(() => [ureiaJoao, sojaMaria, diesel]);
    renderPage(<StockBalancesPage />, { searchParams: "?categoria=fuel" });

    expect(await screen.findByText("2 saldos negativos.")).toBeInTheDocument();
    const alert = screen.getByText(NOTICE).closest("[role=status]");
    expect(alert).not.toBeNull();
    const buttons = within(alert as HTMLElement).getAllByRole("button");
    expect(buttons.map((button) => button.textContent)).toEqual(["Ver saldos negativos"]);

    const count = served.countQueries.at(-1);
    expect(count?.get("negative")).toBe("true");
    expect(count?.get("per_page")).toBe("1");
    expect(count?.has("category")).toBe(false);
    expect(count?.has("harvest_id")).toBe(false);
  });

  it("says 1 saldo negativo for one", async () => {
    serveBalances(() => [ureiaJoao, diesel]);
    renderPage(<StockBalancesPage />);

    expect(await screen.findByText("1 saldo negativo.")).toBeInTheDocument();
  });

  it("shows no notice while no balance is negative", async () => {
    const served = serveBalances(() => [diesel]);
    renderPage(<StockBalancesPage />);

    await screen.findByRole("table", { name: "Saldos de estoque" });
    await waitFor(() => expect(served.countQueries.length).toBeGreaterThan(0));
    expect(screen.queryByText(NOTICE)).toBeNull();
    expect(screen.queryByRole("button", { name: "Ver saldos negativos" })).toBeNull();
  });

  it("applies the filter from the notice: negativo=sim, negative=true, the helper, and no action any more", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const served = serveBalances(() => [ureiaJoao, sojaMaria, diesel]);
    renderPage(<StockBalancesPage />, { searchParams: "?zerados=true&pagina=2", onUrlUpdate });

    await userEvent.click(await screen.findByRole("button", { name: "Ver saldos negativos" }));

    await waitFor(() => expect(lastQuery(served).get("negative")).toBe("true"));
    expect(lastQuery(served).has("include_zero")).toBe(false);
    const queryString = onUrlUpdate.mock.lastCall?.[0].queryString ?? "";
    expect(queryString).toContain("negativo=sim");
    expect(queryString).not.toContain("zerados");
    expect(queryString).not.toContain("pagina=2");

    expect(await screen.findByText("Mostrando só os saldos abaixo de zero.")).toBeInTheDocument();
    expect(screen.getByRole("switch", { name: "Só saldos negativos" })).toBeChecked();
    expect(screen.getByText("2 saldos negativos.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Ver saldos negativos" })).toBeNull();
    const table = screen.getByRole("table", { name: "Saldos de estoque" });
    expect(within(table).getAllByRole("row")).toHaveLength(3);
  });

  it("turns the filter on and off with its switch", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const served = serveBalances(() => [ureiaJoao, diesel]);
    renderPage(<StockBalancesPage />, { onUrlUpdate });

    await userEvent.click(await screen.findByRole("switch", { name: "Só saldos negativos" }));
    await waitFor(() => expect(lastQuery(served).get("negative")).toBe("true"));
    expect(onUrlUpdate.mock.lastCall?.[0].queryString ?? "").toContain("negativo=sim");

    await userEvent.click(screen.getByRole("switch", { name: "Só saldos negativos" }));
    await waitFor(() => expect(lastQuery(served).has("negative")).toBe(false));
  });

  it("disables Mostrar saldos zerados while the filter is on, and shows a removable chip", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const served = serveBalances(() => [ureiaJoao, diesel]);
    renderPage(<StockBalancesPage />, { searchParams: "?negativo=sim&zerados=true", onUrlUpdate });

    await screen.findByRole("table", { name: "Saldos de estoque" });
    expect(lastQuery(served).get("negative")).toBe("true");
    expect(lastQuery(served).has("include_zero")).toBe(false);

    await userEvent.click(screen.getByRole("button", { name: /^Mais filtros/ }));
    const zero = screen.getByRole("switch", { name: "Mostrar saldos zerados" });
    expect(zero).toBeDisabled();
    expect(zero).not.toBeChecked();
    expect(zero).toHaveAccessibleDescription("Não vale com saldos negativos.");
    await userEvent.keyboard("{Escape}");

    await userEvent.click(screen.getByRole("button", { name: "Saldo negativo: só negativos (remover filtro)" }));
    await waitFor(() => expect(lastQuery(served).has("negative")).toBe(false));
    expect(onUrlUpdate.mock.lastCall?.[0].queryString ?? "").not.toContain("negativo");
  });

  it("ignores a negativo value that is not sim", async () => {
    const served = serveBalances(() => [diesel]);
    renderPage(<StockBalancesPage />, { searchParams: "?negativo=true" });

    await screen.findByRole("table", { name: "Saldos de estoque" });
    expect(lastQuery(served).has("negative")).toBe(false);
    expect(screen.getByRole("switch", { name: "Só saldos negativos" })).not.toBeChecked();
  });

  it("says no balance is negative when the filter alone finds none, and clears it", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    serveBalances(() => [diesel]);
    renderPage(<StockBalancesPage />, { searchParams: "?negativo=sim", onUrlUpdate });

    expect(await screen.findByText("Nenhum saldo negativo")).toBeInTheDocument();
    expect(screen.getByText("Nenhum saldo está negativo agora.")).toBeInTheDocument();
    expect(screen.queryByText(NOTICE)).toBeNull();

    const clear = screen.getAllByRole("button", { name: "Limpar filtros" }).at(-1);
    if (!clear) throw new Error("No Limpar filtros");
    await userEvent.click(clear);
    await waitFor(() =>
      expect(onUrlUpdate.mock.lastCall?.[0].queryString ?? "").not.toContain("negativo"),
    );
  });

  it("ends the owner line with the badge at 360 px, with the notice and its full-width action", async () => {
    setViewportWidth(360);
    serveBalances(() => [ureiaJoao, diesel]);
    renderPage(<StockBalancesPage />);

    const list = await screen.findByRole("list", { name: "Saldos de estoque" });
    const items = within(list).getAllByRole("listitem");
    expect(items[0]).toHaveTextContent("João da SilvaSaldo negativo");
    expect(items[0]).toHaveTextContent("−250 kg");
    expect(within(items[0]).getByText("Saldo negativo")).toBeInTheDocument();
    expect(within(items[1]).queryByText("Saldo negativo")).toBeNull();
    expect(await screen.findByRole("button", { name: "Ver saldos negativos" })).toBeInTheDocument();
  });
});

describe("StockBalancesPage: the negative filter shows every harvest (C1)", () => {
  const USER = "01960000-0000-7000-8000-0000000000b1";
  const soy = aHarvest();
  const byHarvest = (query: URLSearchParams) => {
    const harvestId = query.get("harvest_id");
    return [ureiaJoao, diesel].filter((balance) => harvestId === null || balance.harvest_id === harvestId);
  };

  beforeEach(() => {
    resetNavigation();
    serveHarvests(() => [soy]);
    setDefaultHarvestId({ userId: USER, companyId: activeCompany.id }, soy.id);
  });

  it("drops the default harvest when the notice's action is pressed, so a non-grain negative shows", async () => {
    const served = serveBalances(byHarvest);
    renderPage(<StockBalancesPage />, { userId: USER });

    await waitFor(() => expect(lastQuery(served).get("harvest_id")).toBe(soy.id));
    await userEvent.click(await screen.findByRole("button", { name: "Ver saldos negativos" }));

    await waitFor(() => expect(lastQuery(served).get("negative")).toBe("true"));
    expect(lastQuery(served).has("harvest_id")).toBe(false);
    const table = await screen.findByRole("table", { name: "Saldos de estoque" });
    expect(await within(table).findByText("Ureia 46%")).toBeInTheDocument();
    expect(screen.queryByText("Nada encontrado")).toBeNull();
    expect(await screen.findByRole("combobox", { name: "Safra: Todas" })).toBeInTheDocument();
  });

  it("drops the default harvest when the switch turns the filter on, and the harvest can be chosen again", async () => {
    const served = serveBalances(byHarvest);
    renderPage(<StockBalancesPage />, { userId: USER });

    await waitFor(() => expect(lastQuery(served).get("harvest_id")).toBe(soy.id));
    await userEvent.click(await screen.findByRole("switch", { name: "Só saldos negativos" }));

    await waitFor(() => expect(lastQuery(served).get("negative")).toBe("true"));
    expect(lastQuery(served).has("harvest_id")).toBe(false);
    const table = await screen.findByRole("table", { name: "Saldos de estoque" });
    expect(await within(table).findByText("Ureia 46%")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("combobox", { name: "Safra: Todas" }));
    await userEvent.click(await screen.findByRole("option", { name: /Soja 2025\/26/ }));
    await waitFor(() => expect(lastQuery(served).get("harvest_id")).toBe(soy.id));
    expect(lastQuery(served).get("negative")).toBe("true");
  });
});

describe("StockBalancesPage: the filter count ignores zerados under the negative filter (S3-N1)", () => {
  beforeEach(() => resetNavigation());

  it("counts one filter for negativo=sim&zerados=true", async () => {
    setViewportWidth(360);
    serveBalances(() => [ureiaJoao, diesel]);
    renderPage(<StockBalancesPage />, { searchParams: "?negativo=sim&zerados=true" });

    expect(await screen.findByRole("button", { name: /^(Mais filtros|Filtros) \(1\)$/ })).toBeInTheDocument();
  });
});

describe("StockBalancesPage: the notice's action keeps the focus (QA F1)", () => {
  beforeEach(() => resetNavigation());

  it("moves the focus to the switch Só saldos negativos when the action is pressed", async () => {
    serveBalances(() => [ureiaJoao, diesel]);
    renderPage(<StockBalancesPage />);

    const action = await screen.findByRole("button", { name: "Ver saldos negativos" });
    action.focus();
    await userEvent.keyboard("{Enter}");

    await waitFor(() => expect(screen.queryByRole("button", { name: "Ver saldos negativos" })).toBeNull());
    const toggle = screen.getByRole("switch", { name: "Só saldos negativos" });
    expect(toggle).toBeChecked();
    expect(toggle).toHaveFocus();
  });

  it("moves the focus to the Filtros button at 360 px, where the switch is in the sheet", async () => {
    setViewportWidth(360);
    serveBalances(() => [ureiaJoao, diesel]);
    renderPage(<StockBalancesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ver saldos negativos" }));

    await waitFor(() => expect(screen.queryByRole("button", { name: "Ver saldos negativos" })).toBeNull());
    expect(screen.getByRole("button", { name: /^Filtros/ })).toHaveFocus();
  });
});

describe("StockBalancesPage: the count and the list fail apart (F2)", () => {
  beforeEach(() => resetNavigation());

  function serveFailing(failing: "count" | "list") {
    server.use(
      http.get("/stock-balances", ({ request, response }) => {
        const count = isNegativeCountQuery(new URL(request.url).searchParams);
        if (count === (failing === "count")) {
          return response(500).json(errorBody("internal", "Erro interno. Tente novamente."));
        }
        return count
          ? response(200).json({ data: [ureiaJoao], meta: { page: 1, per_page: 1, total: 2 } })
          : response(200).json({ data: [ureiaJoao, diesel], meta: { page: 1, per_page: 20, total: 2 } });
      }),
    );
  }

  it("shows the list and no notice when only the count fails", async () => {
    serveFailing("count");
    renderPage(<StockBalancesPage />);

    const table = await screen.findByRole("table", { name: "Saldos de estoque" });
    expect(within(table).getAllByRole("row")).toHaveLength(3);
    expect(screen.queryByText(NOTICE)).toBeNull();
    expect(screen.queryByText("Erro interno. Tente novamente.")).toBeNull();
  });

  it("shows the notice and the list's error with its retry when only the list fails", async () => {
    serveFailing("list");
    renderPage(<StockBalancesPage />);

    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
    expect(await screen.findByText("2 saldos negativos.")).toBeInTheDocument();
    expect(screen.getByText(NOTICE)).toBeInTheDocument();
  });
});
