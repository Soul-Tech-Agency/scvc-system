import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { aPartner, errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, setLocation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { PRODUCER_ID } from "../test/factories";
import { lastQuery, renderPage, servePartners } from "../test/helpers";
import {
  FUNRURAL_ID,
  MONTH_TITLE_ID,
  PIS_ID,
  aTotal,
  aWithheldAmount,
  aWithholdingTax,
  servePurchaseWithholdings,
  serveWithholdingTaxes,
} from "../test/withholdings";
import { WithholdingsPage } from "./withholdings-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 6_000 });

const pedro = aWithheldAmount();
const luiz = aWithheldAmount({
  purchase_id: "01960000-0000-7000-8000-0000000002e2",
  purchased_on: "2026-03-25",
  producer_name: "Luiz",
  product_name: "Milho",
  gross_value: 2_196_000,
  amount: 35_795,
  status: "reverted",
  title_status: "settled",
});

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/ /g, " ");
}

describe("WithholdingsPage: the list of the period", () => {
  beforeEach(() => {
    resetNavigation();
    setLocation("/financeiro/impostos-retidos");
  });

  it("keeps the API's order and shows a reverted row where its date puts it, with a single tax and no total row", async () => {
    servePurchaseWithholdings(
      () => [luiz, pedro],
      [aTotal({ amount: 84_695, reverted: 35_795 })],
    );
    serveWithholdingTaxes([aWithholdingTax()]);
    renderPage(<WithholdingsPage />);
    const table = await screen.findByRole("table", { name: "Impostos retidos no período" });
    const rows = within(table).getAllByRole("row");
    expect(within(rows[1]).getByRole("link", { name: "Luiz" })).toBeInTheDocument();
    expect(within(rows[1]).getByText("Revertido")).toBeInTheDocument();
    expect(within(rows[2]).getByRole("link", { name: "Pedro" })).toBeInTheDocument();
    expect(within(rows[2]).getByText("Retido")).toBeInTheDocument();
    const totals = within(screen.getByRole("table", { name: "Totais do período por imposto" }));
    expect(totals.getAllByRole("row").map(plain)).toEqual([
      "ImpostoRetido no períodoRevertido",
      "FunruralR$ 846,95R$ 357,95",
    ]);
    expect(totals.queryByRole("rowheader", { name: "Total" })).not.toBeInTheDocument();
  });

  it("does not explain a reverted amount when no tax has one", async () => {
    servePurchaseWithholdings(() => [pedro], [aTotal()]);
    serveWithholdingTaxes([aWithholdingTax()]);
    renderPage(<WithholdingsPage />);
    await screen.findByRole("table", { name: "Impostos retidos no período" });
    expect(screen.queryByText(/^Revertido: a compra foi desfeita/)).not.toBeInTheDocument();
    expect(
      screen.getByText("Compras desfeitas antes de o mês ser pago saem desta lista, e o valor sai da conta do mês."),
    ).toBeInTheDocument();
  });

  it("says when the producer or the product was removed", async () => {
    servePurchaseWithholdings(
      () => [aWithheldAmount({ producer_name: null, product_name: null })],
      [aTotal()],
    );
    serveWithholdingTaxes([aWithholdingTax()]);
    renderPage(<WithholdingsPage />);
    const table = await screen.findByRole("table", { name: "Impostos retidos no período" });
    const row = within(table).getAllByRole("row")[1];
    expect(within(row).getByRole("link", { name: "Produtor removido" })).toBeInTheDocument();
    expect(within(row).getByText("Produto removido")).toBeInTheDocument();
  });

  it("shows the competence alone for the month with no conta and the real link to purchases and conta in the row menu", async () => {
    servePurchaseWithholdings(
      () => [aWithheldAmount({ title_id: null, title_status: null, due_on: null }), aWithheldAmount({ tax_id: PIS_ID, tax_name: "PIS", rate: "0.2" })],
      [aTotal(), aTotal({ tax_id: PIS_ID, name: "PIS" })],
    );
    serveWithholdingTaxes([aWithholdingTax()]);
    renderPage(<WithholdingsPage />);
    const table = await screen.findByRole("table", { name: "Impostos retidos no período" });
    const rows = within(table).getAllByRole("row");
    expect(within(rows[1]).queryByRole("link", { name: /Competência/ })).not.toBeInTheDocument();
    expect(within(rows[1]).getAllByText("Competência 03/2026").length).toBeGreaterThan(0);
    expect(within(rows[1]).queryByText("—")).not.toBeInTheDocument();

    await userEvent.click(within(rows[2]).getByRole("button", { name: "Ações do imposto PIS da compra de Pedro" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getByRole("menuitem", { name: "Ver compra" })).toHaveAttribute(
      "href",
      expect.stringMatching(/^\/comercial\/compras\//),
    );
    expect(within(menu).getByRole("menuitem", { name: "Ver a conta do mês" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar/${MONTH_TITLE_ID}`,
    );
  });

  it("offers no way to the month's conta in the row menu without title:read", async () => {
    servePurchaseWithholdings(() => [pedro], [aTotal()]);
    serveWithholdingTaxes([aWithholdingTax()]);
    renderPage(<WithholdingsPage />, { membership: restrictedTo("purchase:read", "withholding_tax:read") });
    await userEvent.click(await screen.findByRole("button", { name: "Ações do imposto Funrural da compra de Pedro" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual(["Ver compra"]);
  });

  it("asks for the next page and goes back to the first when a filter changes", async () => {
    const served = servePurchaseWithholdings(() => [pedro], [aTotal()]);
    serveWithholdingTaxes([aWithholdingTax(), aWithholdingTax({ id: PIS_ID, name: "PIS" })]);
    renderPage(<WithholdingsPage />, { searchParams: "?pagina=2" });
    await screen.findByRole("table", { name: "Impostos retidos no período" });
    expect(lastQuery(served).get("page")).toBe("2");
    await userEvent.click(screen.getByRole("combobox", { name: "Imposto: Todos" }));
    await userEvent.click(await screen.findByRole("option", { name: "PIS" }));
    await waitFor(() => expect(lastQuery(served).get("tax_id")).toBe(PIS_ID));
    expect(lastQuery(served).get("page")).toBe("1");
  });

  it("filters by situation with the control and clears everything back to this month", async () => {
    const served = servePurchaseWithholdings(() => [pedro], [aTotal()]);
    serveWithholdingTaxes([aWithholdingTax()]);
    renderPage(<WithholdingsPage />, { searchParams: "?periodo=mes-passado" });
    await screen.findByRole("table", { name: "Impostos retidos no período" });
    expect(screen.getByRole("button", { name: "Período: Mês passado" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("combobox", { name: "Situação: Todas" }));
    await userEvent.click(await screen.findByRole("option", { name: "Revertidas" }));
    await waitFor(() => expect(lastQuery(served).get("status")).toBe("reverted"));
    await userEvent.click(screen.getByRole("button", { name: "Limpar filtros" }));
    await waitFor(() => expect(lastQuery(served).has("status")).toBe(false));
    expect(await screen.findByRole("button", { name: "Período: Este mês" })).toBeInTheDocument();
    expect(lastQuery(served).get("from")).toMatch(/-01$/);
  });

  it("opens the month of a purchase from the link the purchase's page draws, with both dates", async () => {
    const served = servePurchaseWithholdings(() => [pedro], [aTotal()]);
    serveWithholdingTaxes([aWithholdingTax()]);
    renderPage(<WithholdingsPage />, { searchParams: "?periodo=personalizado&de=2026-03-01&ate=2026-03-31" });
    await screen.findByRole("table", { name: "Impostos retidos no período" });
    expect(lastQuery(served).get("from")).toBe("2026-03-01");
    expect(lastQuery(served).get("to")).toBe("2026-03-31");
    expect(screen.getByRole("button", { name: /^Período: / })).toHaveTextContent("01/03/2026");
    expect(screen.queryByRole("radio", { name: "Todo o período" })).not.toBeInTheDocument();
  });

  it("offers last month and no 'Todo o período' among the periods", async () => {
    servePurchaseWithholdings(() => [pedro], [aTotal()]);
    serveWithholdingTaxes([aWithholdingTax()]);
    renderPage(<WithholdingsPage />);
    await screen.findByRole("table", { name: "Impostos retidos no período" });
    await userEvent.click(screen.getByRole("button", { name: "Período: Este mês" }));
    const names = (await screen.findAllByRole("radio")).map((radio) => radio.getAttribute("aria-label") ?? radio.textContent);
    expect(names).toEqual(
      expect.arrayContaining(["Hoje", "Ontem", "Últimos 7 dias", "Últimos 30 dias", "Este mês", "Mês passado", "Personalizado"]),
    );
    expect(names).not.toContain("Todo o período");
  });

  it("names the producer filter as not found when the id is unknown", async () => {
    servePurchaseWithholdings(() => []);
    serveWithholdingTaxes([aWithholdingTax()]);
    servePartners([aPartner({ id: PRODUCER_ID, name: "Pedro" })]);
    server.use(
      http.get("/partners/{id}", ({ response }) => response(404).json(errorBody("not_found", "Registro não encontrado."))),
    );
    renderPage(<WithholdingsPage />, { searchParams: "?produtor=sumido" });
    expect(await screen.findByRole("heading", { name: "Nada encontrado" })).toBeInTheDocument();
    expect(await screen.findByText("Produtor: Parceiro não encontrado")).toBeInTheDocument();
  });

  it("shows the permission message when the API answers 403", async () => {
    serveWithholdingTaxes([]);
    server.use(
      http.get("/purchase-withholdings", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage(<WithholdingsPage />);
    expect(await screen.findByRole("heading", { name: /permissão/i })).toBeInTheDocument();
    expect(screen.queryByRole("table", { name: "Impostos retidos no período" })).not.toBeInTheDocument();
  });

  it("shows the network failure with a retry and keeps the filters", async () => {
    serveWithholdingTaxes([]);
    server.use(http.get("/purchase-withholdings", () => HttpResponse.error()));
    renderPage(<WithholdingsPage />, { searchParams: "?situacao=reverted" });
    expect(await screen.findByText("Sem conexão com o servidor. Confira a internet e tente de novo.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Situação: Revertidas" })).toBeInTheDocument();
  });

  it("keeps the header, the navigation, and the filters while the first load runs", () => {
    server.use(http.get("/purchase-withholdings", () => new Promise(() => undefined)));
    serveWithholdingTaxes([aWithholdingTax()]);
    renderPage(<WithholdingsPage />);
    expect(screen.getByRole("heading", { level: 1, name: "Impostos retidos" })).toBeInTheDocument();
    expect(screen.getByRole("navigation", { name: "Impostos retidos" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Período: Este mês" })).toBeInTheDocument();
    expect(screen.getAllByTestId("loading-row")).toHaveLength(8);
  });

  it("filters from the sheet on a phone and keeps the period and the situation inline", async () => {
    setViewportWidth(360);
    const served = servePurchaseWithholdings(() => [pedro], [aTotal()]);
    serveWithholdingTaxes([aWithholdingTax()]);
    renderPage(<WithholdingsPage />);
    await screen.findByRole("link", { name: "Pedro" });
    expect(screen.queryByRole("combobox", { name: "Situação: Todas" })).not.toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Imposto: Todos" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Filtros" }));
    const sheet = await screen.findByRole("dialog");
    expect(within(sheet).getByRole("button", { name: "Período: Este mês" })).toBeInTheDocument();
    expect(within(sheet).getByRole("combobox", { name: "Situação: Todas" })).toBeInTheDocument();
    expect(within(sheet).getByRole("combobox", { name: "Imposto: Todos" })).toBeInTheDocument();
    expect(within(sheet).getByRole("combobox", { name: "Produtor: Todos" })).toBeInTheDocument();
    expect(lastQuery(served).has("tax_id")).toBe(false);
  });
});

describe("WithholdingsPage: accessibility", () => {
  beforeEach(() => {
    resetNavigation();
    setLocation("/financeiro/impostos-retidos");
  });

  it("has no serious or critical axe violation with totals, a reverted row, and the explanation", async () => {
    servePurchaseWithholdings(
      () => [pedro, luiz, aWithheldAmount({ tax_id: PIS_ID, tax_name: "PIS", rate: "0.2", amount: 6_000 })],
      [aTotal({ amount: 84_695, reverted: 35_795 }), aTotal({ tax_id: PIS_ID, name: "PIS", amount: 6_000 })],
    );
    serveWithholdingTaxes([aWithholdingTax(), aWithholdingTax({ id: PIS_ID, name: "PIS" })]);
    renderPage(<WithholdingsPage />);
    await screen.findByRole("table", { name: "Impostos retidos no período" });

    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("has no serious or critical axe violation on a phone", async () => {
    setViewportWidth(360);
    servePurchaseWithholdings(() => [pedro, luiz], [aTotal({ amount: 84_695, reverted: 35_795 })]);
    serveWithholdingTaxes([aWithholdingTax()]);
    renderPage(<WithholdingsPage />);
    await screen.findByRole("list", { name: "Totais do período por imposto" });

    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("has no serious or critical axe violation while loading, empty, filtered, and failing", async () => {
    server.use(http.get("/purchase-withholdings", () => new Promise(() => undefined)));
    serveWithholdingTaxes([]);
    const loading = renderPage(<WithholdingsPage />);
    expect(await seriousAxeViolations()).toEqual([]);
    loading.unmount();

    server.resetHandlers();
    servePurchaseWithholdings(() => []);
    serveWithholdingTaxes([aWithholdingTax()]);
    const empty = renderPage(<WithholdingsPage />);
    await screen.findByRole("heading", { name: "Nenhum imposto retido neste período" });
    expect(await seriousAxeViolations()).toEqual([]);
    empty.unmount();

    server.resetHandlers();
    servePurchaseWithholdings(() => []);
    serveWithholdingTaxes([aWithholdingTax()]);
    const filtered = renderPage(<WithholdingsPage />, { searchParams: `?imposto=${FUNRURAL_ID}` });
    await screen.findByRole("heading", { name: "Nada encontrado" });
    expect(await seriousAxeViolations()).toEqual([]);
    filtered.unmount();

    server.resetHandlers();
    serveWithholdingTaxes([]);
    server.use(
      http.get("/purchase-withholdings", ({ response }) => response(500).json(errorBody("internal", "Erro interno. Tente novamente."))),
    );
    renderPage(<WithholdingsPage />);
    await screen.findByText("Erro interno. Tente novamente.");
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("reaches the filters, the producer's link, and the row menu with the keyboard in that order", async () => {
    servePurchaseWithholdings(() => [pedro], [aTotal()]);
    serveWithholdingTaxes([aWithholdingTax()]);
    renderPage(<WithholdingsPage />);
    await screen.findByRole("table", { name: "Impostos retidos no período" });
    const order = [
      screen.getByRole("link", { name: "Retenções" }),
      screen.getByRole("link", { name: "Impostos cadastrados" }),
      screen.getByRole("button", { name: "Período: Este mês" }),
      screen.getByRole("combobox", { name: "Imposto: Todos" }),
    ];
    for (const target of order) {
      await userEvent.tab();
      if (document.activeElement !== target) {
        for (let stop = 0; stop < 6 && document.activeElement !== target; stop += 1) await userEvent.tab();
      }
      expect(target).toHaveFocus();
    }
    const menu = screen.getByRole("button", { name: "Ações do imposto Funrural da compra de Pedro" });
    menu.focus();
    await userEvent.keyboard("{Enter}");
    expect(await screen.findByRole("menu")).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(menu).toHaveFocus());
  });
});
