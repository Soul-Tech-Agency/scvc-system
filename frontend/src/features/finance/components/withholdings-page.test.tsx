import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { addDays, todayInBrasilia } from "@/lib/period";
import { aPartner } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router, setLocation } from "@/test/navigation";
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

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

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
const pis = aWithheldAmount({
  tax_id: PIS_ID,
  tax_name: "PIS",
  rate: "0.2",
  amount: 6_000,
  title_id: null,
  title_status: null,
  due_on: null,
});

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/ /g, " ");
}

function monthRange(today: string) {
  const start = `${today.slice(0, 8)}01`;
  return start;
}

describe("WithholdingsPage", () => {
  beforeEach(() => {
    resetNavigation();
    setLocation("/financeiro/impostos-retidos");
  });

  it("lists this month's withholdings with the totals per tax and the month's conta (AC-14)", async () => {
    const served = servePurchaseWithholdings(
      () => [pedro, luiz, pis],
      [aTotal({ amount: 84_695, reverted: 35_795 }), aTotal({ tax_id: PIS_ID, name: "PIS", amount: 6_000 })],
    );
    serveWithholdingTaxes([aWithholdingTax()]);
    servePartners([aPartner({ id: PRODUCER_ID, name: "Pedro" })]);
    renderPage(<WithholdingsPage />);
    const table = await screen.findByRole("table", { name: "Impostos retidos no período" });
    const today = todayInBrasilia();
    expect(lastQuery(served).get("from")).toBe(monthRange(today));
    expect(lastQuery(served).get("to")).toMatch(/^\d{4}-\d{2}-\d{2}$/);
    expect(lastQuery(served).get("per_page")).toBe("20");
    expect(screen.getByRole("button", { name: "Período: Este mês" })).toBeInTheDocument();

    const rows = within(table).getAllByRole("row");
    expect(within(rows[0]).getAllByRole("columnheader").map((cell) => cell.textContent)).toEqual([
      "Compra",
      "Produto",
      "Valor da compra",
      "Imposto",
      "Retido",
      "Situação",
      "Competência e vencimento",
      "Ações",
    ]);
    expect(within(rows[0]).getByRole("columnheader", { name: "Produto" })).not.toHaveClass("wrap-anywhere");
    expect(within(rows[1]).getByRole("link", { name: "Pedro" })).toHaveAttribute("href", `/comercial/compras/${pedro.purchase_id}`);
    expect(within(rows[1]).getByText("Funrural · 1,63%")).toBeInTheDocument();
    expect(
      within(rows[1]).getAllByRole("link", { name: "Competência 03/2026 · vence 20/04/2026, abrir a guia do mês" })[0],
    ).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar/${MONTH_TITLE_ID}`,
    );
    expect(within(rows[1]).getAllByText("Em aberto")[0]).toBeInTheDocument();
    expect(within(rows[2]).getByText("Revertido")).toHaveAttribute(
      "title",
      expect.stringContaining("Revertido: a compra foi desfeita"),
    );
    expect(within(rows[2]).getAllByText("Paga")[0]).toBeInTheDocument();
    expect(within(rows[3]).getByText("PIS · 0,20%")).toBeInTheDocument();
    expect(within(rows[3]).queryByRole("link", { name: /Competência/ })).not.toBeInTheDocument();

    const totals = screen.getByRole("table", { name: "Totais do período por imposto" });
    const totalRows = within(totals).getAllByRole("row");
    expect(totalRows.map((row) => plain(row))).toEqual([
      "ImpostoRetido no períodoRevertido",
      "FunruralR$ 846,95R$ 357,95",
      "PISR$ 60,00R$ 0,00",
      "TotalR$ 906,95R$ 357,95",
    ]);
    expect(screen.getByText(/^Revertido: a compra foi desfeita, ou deixou de reter o imposto/)).toBeInTheDocument();
    expect(
      screen.getByText("Compras desfeitas antes de o mês ser pago saem desta lista, e o valor sai da guia do mês."),
    ).toBeInTheDocument();
    expect(
      screen.getByText("O que já foi retido de cada compra também está em Contas a pagar, na categoria “Impostos retidos”."),
    ).toBeInTheDocument();
    const nav = screen.getByRole("navigation", { name: "Impostos retidos" });
    expect(within(nav).getByRole("link", { name: "Retenções" })).toHaveAttribute("aria-current", "page");
  });

  it("filters by tax, producer, and situation through the URL", async () => {
    const served = servePurchaseWithholdings(() => [pedro], [aTotal()]);
    serveWithholdingTaxes([aWithholdingTax(), aWithholdingTax({ id: PIS_ID, name: "PIS", active: false })]);
    servePartners([aPartner({ id: PRODUCER_ID, name: "Pedro" })]);
    renderPage(<WithholdingsPage />, {
      searchParams: `?imposto=${FUNRURAL_ID}&produtor=${PRODUCER_ID}&situacao=withheld`,
    });
    await screen.findByRole("table", { name: "Impostos retidos no período" });
    expect(Object.fromEntries(lastQuery(served))).toMatchObject({
      tax_id: FUNRURAL_ID,
      producer_id: PRODUCER_ID,
      status: "withheld",
    });
    expect(await screen.findByRole("combobox", { name: "Imposto: Funrural" })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Situação: Retidas" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("combobox", { name: "Imposto: Funrural" }));
    expect(screen.getAllByRole("option").map((option) => option.textContent)).toEqual([
      "Todos os impostos",
      "Funrural",
      "PIS (inativo)",
    ]);
  });

  it("chooses last month and announces how many were found", async () => {
    const served = servePurchaseWithholdings(() => [pedro, luiz], [aTotal()]);
    serveWithholdingTaxes([aWithholdingTax()]);
    renderPage(<WithholdingsPage />);
    await screen.findByRole("table", { name: "Impostos retidos no período" });
    await userEvent.click(screen.getByRole("button", { name: "Período: Este mês" }));
    await userEvent.click(await screen.findByRole("radio", { name: "Mês passado" }));
    const today = todayInBrasilia();
    const lastDay = addDays(`${today.slice(0, 8)}01`, -1);
    await waitFor(() => expect(lastQuery(served).get("to")).toBe(lastDay));
    expect(lastQuery(served).get("from")).toBe(`${lastDay.slice(0, 8)}01`);
    expect(await screen.findByText("2 retenções encontradas")).toBeInTheDocument();
  });

  it("says the period has none, with the way to the registry", async () => {
    servePurchaseWithholdings(() => []);
    serveWithholdingTaxes([]);
    renderPage(<WithholdingsPage />);
    expect(await screen.findByRole("heading", { name: "Nenhum imposto retido neste período" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver os impostos cadastrados" })).toHaveAttribute(
      "href",
      "/financeiro/impostos-retidos/impostos",
    );
    expect(screen.queryByRole("table", { name: "Totais do período por imposto" })).not.toBeInTheDocument();
  });

  it("offers to clear filters that match nothing, and says an unknown tax", async () => {
    servePurchaseWithholdings(() => []);
    serveWithholdingTaxes([aWithholdingTax()]);
    renderPage(<WithholdingsPage />, { searchParams: "?imposto=sumido" });
    expect(await screen.findByRole("heading", { name: "Nada encontrado" })).toBeInTheDocument();
    expect(
      screen.getByText(
        "Nenhuma retenção corresponde aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.",
      ),
    ).toBeInTheDocument();
    expect(await screen.findByRole("combobox", { name: "Imposto: Imposto não encontrado" })).toBeInTheDocument();
  });

  it("works for a member who only reads purchases", async () => {
    servePurchaseWithholdings(() => [pedro], [aTotal()]);
    const taxes = serveWithholdingTaxes([aWithholdingTax()]);
    renderPage(<WithholdingsPage />, { membership: restrictedTo("purchase:read") });
    const table = await screen.findByRole("table", { name: "Impostos retidos no período" });
    expect(screen.queryByRole("combobox", { name: /^Imposto:/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("navigation", { name: "Impostos retidos" })).not.toBeInTheDocument();
    expect(within(table).queryByRole("link", { name: /Competência/ })).not.toBeInTheDocument();
    expect(plain(within(table).getAllByRole("row")[1])).toContain("Competência 03/2026 · vence 20/04/2026");
    expect(taxes.queries).toHaveLength(0);
    await userEvent.click(screen.getByRole("button", { name: "Ações do imposto Funrural da compra de Pedro" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual(["Ver compra"]);
  });

  it("refuses a member who reads neither the purchases nor the taxes", async () => {
    renderPage(<WithholdingsPage />, { membership: restrictedTo("title:read") });
    expect(await screen.findByRole("heading", { name: /permissão/i })).toBeInTheDocument();
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    expect(router.replace).not.toHaveBeenCalled();
  });

  it("opens the registry for a member who only reads the taxes", async () => {
    renderPage(<WithholdingsPage />, { membership: restrictedTo("withholding_tax:read") });
    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/financeiro/impostos-retidos/impostos"));
    expect(screen.queryByRole("heading", { name: /permissão/i })).not.toBeInTheDocument();
  });

  it("shows the API's error with a retry", async () => {
    serveWithholdingTaxes([]);
    let calls = 0;
    server.use(
      http.get("/purchase-withholdings", ({ response }) => {
        calls += 1;
        return response(500).json({ error: { code: "internal", message: "Algo deu errado.", field: null } });
      }),
    );
    renderPage(<WithholdingsPage />);
    expect(await screen.findByText("Algo deu errado.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    await waitFor(() => expect(calls).toBe(2));
  });

  it("shows each withholding as a list item on a phone", async () => {
    setViewportWidth(360);
    servePurchaseWithholdings(() => [pedro], [aTotal()]);
    serveWithholdingTaxes([aWithholdingTax()]);
    renderPage(<WithholdingsPage />);
    const item = (await screen.findByRole("link", { name: "Pedro" })).closest("li");
    expect(item).not.toBeNull();
    if (!item) return;
    expect(plain(within(item).getByText(/^Compra de/))).toBe("Compra de R$ 30.000,00");
    expect(plain(item)).toContain("Retido R$ 489,00");
    expect(plain(item)).toContain("Competência 03/2026 · vence 20/04/2026");
    expect(within(item).getByText("Funrural · 1,63%")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Filtros" })).toBeInTheDocument();
    expect(screen.getByRole("list", { name: "Totais do período por imposto" })).toBeInTheDocument();
  });
});
