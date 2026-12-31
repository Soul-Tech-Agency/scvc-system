import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, setLocation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { purchaseWithholdingKeys } from "../api/keys";
import { renderPage } from "../test/helpers";
import {
  MONTH_TITLE_ID,
  aGuideWaitingForNote,
  aPurchaseWaitingForNote,
  aTotal,
  aWithheldAmount,
  aWithholdingTax,
  servePurchaseWithholdings,
  serveWaitingForNote,
  serveWithholdingTaxes,
} from "../test/withholdings";
import { WaitingForNote } from "./waiting-for-note";
import { WithholdingsPage } from "./withholdings-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const PATH = "/financeiro/impostos-retidos";
const DECEMBER_ID = "01960000-0000-7000-8000-0000000004b2";
const TITLE = "Compras à espera de nota";
const NOVEMBER_TABLE = "Compras à espera de nota da guia Funrural retido em 11/2026";
const DECEMBER_TABLE = "Compras à espera de nota da guia Funrural retido em 12/2026";
const FAILURE = "Erro interno. Tente novamente.";
const LEAD =
  "Confira se a nota do produtor já existe e não foi lançada. Uma compra respondida «Tem nota» fica aqui até a nota ser lançada no sistema.";

const november = aGuideWaitingForNote();
const december = aGuideWaitingForNote({
  title_id: DECEMBER_ID,
  title_description: "Funrural retido em 12/2026",
  due_on: "2027-01-20",
  purchases_count: 11,
  amount: 182_550,
});
const october = aGuideWaitingForNote({
  title_description: "Funrural retido em 10/2026",
  due_on: "2026-11-20",
  guide_paid: true,
  purchases_count: 1,
  amount: 32_600,
});

const pedro = aPurchaseWaitingForNote();
const ana = aPurchaseWaitingForNote({
  purchase_id: "01960000-0000-7000-8000-0000000002e2",
  producer_name: "Ana",
  purchased_on: "2026-11-05",
  product_name: null,
  gross_value: 1_600_000,
  amount: 26_080,
  producer_note: null,
});

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/\u00a0/g, " ");
}

function refuseOnce(path = "") {
  return http.get(
    `/purchase-withholdings/waiting-for-note${path}` as "/purchase-withholdings/waiting-for-note",
    ({ response }) => response(500).json(errorBody("internal", FAILURE)),
    { once: true },
  );
}

function numbered(count: number) {
  return Array.from({ length: count }, (_, index) =>
    aPurchaseWaitingForNote({ purchase_id: `purchase-${index + 1}`, producer_name: `Produtor ${index + 1}` }),
  );
}

async function choose(filter: string, option: string): Promise<void> {
  await userEvent.click(await screen.findByRole("combobox", { name: filter }));
  await userEvent.click(await screen.findByRole("option", { name: option }));
}

describe("WaitingForNote", () => {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-12-10T12:00:00Z"));
    resetNavigation();
    setLocation(PATH);
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("lists the guides with the total first, and reads only the purchases of the open one (AC-1)", async () => {
    const asked = serveWaitingForNote(() => [november, december], { purchases: () => [pedro, ana] });
    renderPage(<WaitingForNote />);

    expect(screen.getByRole("heading", { level: 2, name: TITLE })).toBeInTheDocument();
    expect(await screen.findByText("14 compras · R$ 2.412,30 de imposto · 2 guias")).toBeInTheDocument();
    expect(screen.getByText(LEAD)).toBeInTheDocument();
    expect(Object.fromEntries(asked.guides[0])).toEqual({ guides: "open" });

    const first = screen.getByRole("button", { name: /^Funrural retido em 11\/2026/ });
    expect(plain(first)).toBe("Funrural retido em 11/2026 · vence 18/12/2026 · 3 compras · R$ 586,80");
    expect(first).toHaveAttribute("aria-expanded", "true");
    expect(first.closest("h3")).not.toBeNull();
    expect(screen.getByText("Ainda dá tempo de conferir: vence em 8 dias.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Abrir a guia: Funrural retido em 11/2026" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar/${MONTH_TITLE_ID}`,
    );

    const table = await screen.findByRole("table", { name: NOVEMBER_TABLE });
    const cells = (row: HTMLElement) => within(row).getAllByRole("cell").map(plain);
    const [, firstRow, secondRow] = within(table).getAllByRole("row");
    expect(cells(firstRow)).toEqual([
      "Pedro03/11/2026R$ 20.000,00",
      "Soja",
      "R$ 20.000,00",
      "Funrural · 1,63%R$ 326,00",
      "Tem nota",
      "Lançar nota da compra de Pedro em 03/11/2026",
    ]);
    expect(cells(secondRow)).toEqual([
      "Ana05/11/2026R$ 16.000,00",
      "Produto removido",
      "R$ 16.000,00",
      "Funrural · 1,63%R$ 260,80",
      "Não informado",
      "Lançar nota da compra de Ana em 05/11/2026",
    ]);
    expect(within(firstRow).getByRole("link", { name: "Pedro" })).toHaveAttribute(
      "href",
      `/comercial/compras/${pedro.purchase_id}`,
    );

    const second = screen.getByRole("button", { name: /^Funrural retido em 12\/2026/ });
    expect(second).toHaveAttribute("aria-expanded", "false");
    expect(asked.purchases.map((query) => query.get("title_id"))).toEqual([MONTH_TITLE_ID]);
    await userEvent.click(second);
    expect(await screen.findByRole("table", { name: DECEMBER_TABLE })).toBeInTheDocument();
    expect(asked.purchases.map((query) => query.get("title_id"))).toEqual([MONTH_TITLE_ID, DECEMBER_ID]);
    expect(screen.getByRole("table", { name: NOVEMBER_TABLE })).toBeInTheDocument();
  });

  it("marks an overdue guide, without saying there is time left (AC-4)", async () => {
    serveWaitingForNote(() => [aGuideWaitingForNote({ due_on: "2026-12-09" })]);
    renderPage(<WaitingForNote />);
    expect(await screen.findByText("Vencida")).toBeInTheDocument();
    expect(screen.queryByText(/Ainda dá tempo/)).not.toBeInTheDocument();
  });

  it("goes to the guides already paid, and says that nothing changes there (AC-4, M-1)", async () => {
    const urls: string[] = [];
    const asked = serveWaitingForNote((query) => (query.get("guides") === "paid" ? [october] : [november]), {
      meta: { paid_purchases_count: 27 },
    });
    renderPage(<WaitingForNote />, { onUrlUpdate: (event) => urls.push(event.queryString) });

    expect(await screen.findByText("Há também 27 compras sem nota em guias já pagas.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Ver essas compras" }));

    expect(await screen.findByText("Guia paga")).toBeInTheDocument();
    expect(
      screen.getByText(`Estas guias já foram pagas. Lançar a nota não muda o valor pago. ${LEAD}`),
    ).toBeInTheDocument();
    expect(screen.queryByText("Vencida")).not.toBeInTheDocument();
    expect(screen.queryByText(/^Há também/)).not.toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Guias: Já pagas" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 2, name: TITLE })).toHaveFocus();
    expect(await screen.findByText("1 compra à espera de nota")).toBeInTheDocument();
    expect(asked.guides.at(-1)?.get("guides")).toBe("paid");
    await waitFor(() => expect(urls.at(-1)).toBe("?nota_guias=pagas"));
  });

  it("chooses a month among the ones the API sends, and opens its guide", async () => {
    const urls: string[] = [];
    const asked = serveWaitingForNote(
      (query) => (query.get("competence") === "2026-12-01" ? [december] : [november, december]),
      { purchases: () => [pedro] },
    );
    renderPage(<WaitingForNote />, { onUrlUpdate: (event) => urls.push(event.queryString) });
    await userEvent.click(await screen.findByRole("combobox", { name: "Mês: Todos" }));
    expect(screen.getAllByRole("option").map((option) => option.textContent)).toEqual([
      "Todos os meses",
      "12/2026",
      "11/2026",
    ]);
    await userEvent.click(screen.getByRole("option", { name: "12/2026" }));

    expect(await screen.findByText("11 compras · R$ 1.825,50 de imposto · 1 guia")).toBeInTheDocument();
    expect(Object.fromEntries(asked.guides.at(-1) ?? [])).toEqual({ guides: "open", competence: "2026-12-01" });
    expect(await screen.findByRole("table", { name: DECEMBER_TABLE })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Mês: 12/2026" })).toBeInTheDocument();
    await waitFor(() => expect(urls.at(-1)).toBe("?nota_mes=2026-12"));
  });

  it("says in one line that nothing waits, with the way back to what may wait (AC-6)", async () => {
    serveWaitingForNote();
    renderPage(<WaitingForNote />);
    expect(await screen.findByText("Nenhuma compra à espera de nota nas guias a pagar.")).toBeInTheDocument();
    expect(screen.queryByRole("combobox")).not.toBeInTheDocument();
    expect(screen.queryByText(LEAD)).not.toBeInTheDocument();
    expect(screen.queryByText(/^Há também/)).not.toBeInTheDocument();
  });

  it("leads out of an empty month and of an empty list of paid guides", async () => {
    serveWaitingForNote((query) => (query.get("guides") === "open" && !query.has("competence") ? [november] : []));
    renderPage(<WaitingForNote />, { searchParams: "?nota_guias=pagas&nota_mes=2026-08" });
    expect(await screen.findByText("Nenhuma compra à espera de nota em 08/2026.")).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Mês: 08/2026" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Ver todos os meses" }));
    expect(await screen.findByText("Nenhuma compra à espera de nota nas guias já pagas.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Ver guias a pagar" }));
    expect(await screen.findByRole("button", { name: /^Funrural retido em 11\/2026/ })).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 2, name: TITLE })).toHaveFocus();
  });

  it("opens and focuses the guide the bill's link asks for, until a filter changes (AC-5)", async () => {
    const urls: string[] = [];
    serveWaitingForNote(() => [november, december]);
    renderPage(<WaitingForNote />, {
      searchParams: `?nota_guia=${DECEMBER_ID}`,
      onUrlUpdate: (event) => urls.push(event.queryString),
    });
    const linked = await screen.findByRole("button", { name: /^Funrural retido em 12\/2026/ });
    await waitFor(() => expect(linked).toHaveFocus());
    expect(linked).toHaveAttribute("aria-expanded", "true");
    expect(screen.getByRole("button", { name: /^Funrural retido em 11\/2026/ })).toHaveAttribute(
      "aria-expanded",
      "false",
    );
    await choose("Mês: Todos", "11/2026");
    await waitFor(() => expect(urls.at(-1)).toBe("?nota_mes=2026-11"));
  });

  it("leads each purchase to its note and back to the open guide", async () => {
    setLocation(PATH, "nota_mes=2026-11");
    serveWaitingForNote(() => [november], { purchases: () => [pedro] });
    renderPage(<WaitingForNote />, { searchParams: "?nota_mes=2026-11" });
    const link = await screen.findByRole("link", { name: "Lançar nota da compra de Pedro em 03/11/2026" });
    const href = new URL(link.getAttribute("href") ?? "", "https://app.test");
    expect(href.pathname).toBe("/fiscal/notas/anexar");
    expect(Object.fromEntries(href.searchParams)).toEqual({
      operacao: "purchase",
      operacao_id: pedro.purchase_id,
      retorno: `${PATH}?nota_mes=2026-11&nota_guia=${MONTH_TITLE_ID}`,
    });
  });

  it("shows no way to the note nor to the guide to a member who cannot use them", async () => {
    serveWaitingForNote(() => [november], { purchases: () => [pedro] });
    renderPage(<WaitingForNote />, { membership: restrictedTo("purchase:read") });
    const table = await screen.findByRole("table", { name: NOVEMBER_TABLE });
    expect(within(table).queryByRole("columnheader", { name: "Ações" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /Lançar nota/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /Abrir a guia/ })).not.toBeInTheDocument();
  });

  it("shows more purchases of the guide and takes the focus to the first new one", async () => {
    const asked = serveWaitingForNote(() => [november], { purchases: () => numbered(31) });
    renderPage(<WaitingForNote />);
    await userEvent.click(await screen.findByRole("button", { name: "Mostrar mais (mais 11)" }));
    const next = await screen.findByRole("link", { name: "Produtor 21" });
    await waitFor(() => expect(next).toHaveFocus());
    expect(screen.queryByRole("button", { name: /^Mostrar mais/ })).not.toBeInTheDocument();
    expect(asked.purchases.map((query) => [query.get("page"), query.get("per_page")])).toEqual([
      ["1", "20"],
      ["2", "20"],
    ]);
  });

  it("keeps the purchases already shown when the next ones fail, and asks again", async () => {
    serveWaitingForNote(() => [november], { purchases: () => numbered(21) });
    renderPage(<WaitingForNote />);
    const more = await screen.findByRole("button", { name: "Mostrar mais (mais 1)" });
    server.use(refuseOnce("/purchases"));
    await userEvent.click(more);
    expect(await screen.findByText(FAILURE)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Produtor 20" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    const next = await screen.findByRole("link", { name: "Produtor 21" });
    await waitFor(() => expect(next).toHaveFocus());
    expect(screen.queryByText(FAILURE)).not.toBeInTheDocument();
  });

  it("shows a guide's error inside it, and the rest stays", async () => {
    serveWaitingForNote(() => [november, december], { purchases: () => [pedro] });
    server.use(refuseOnce("/purchases"));
    renderPage(<WaitingForNote />);
    expect(await screen.findByText(FAILURE)).toBeInTheDocument();
    expect(screen.getByText("14 compras · R$ 2.412,30 de imposto · 2 guias")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /^Funrural retido em 12\/2026/ })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("table", { name: NOVEMBER_TABLE })).toBeInTheDocument();
  });

  it("shows each purchase as a card on a phone, with its action", async () => {
    setViewportWidth(360);
    serveWaitingForNote(() => [november], { purchases: () => [pedro] });
    renderPage(<WaitingForNote />);
    const list = await screen.findByRole("list", { name: NOVEMBER_TABLE });
    const card = within(list).getByRole("listitem");
    expect(plain(card)).toBe(
      "Pedro03/11/2026SojaCompra de R$ 20.000,00Funrural · 1,63%: R$ 326,00Resposta: Tem notaLançar nota da compra de Pedro em 03/11/2026",
    );
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("reads the guides again when the taxes change", async () => {
    let guides = [november, december];
    serveWaitingForNote(() => guides, { purchases: () => [pedro] });
    const { queryClient } = renderPage(<WaitingForNote />);
    await screen.findByRole("table", { name: NOVEMBER_TABLE });
    guides = [december];
    await act(() => queryClient.invalidateQueries({ queryKey: purchaseWithholdingKeys.all }));
    expect(await screen.findByRole("table", { name: DECEMBER_TABLE })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Funrural retido em 11\/2026/ })).not.toBeInTheDocument();
  });
});

describe("WithholdingsPage: the purchases that wait for a note", () => {
  beforeEach(() => {
    resetNavigation();
    setLocation(PATH);
    servePurchaseWithholdings(() => [aWithheldAmount()], [aTotal()]);
    serveWithholdingTaxes([aWithholdingTax()]);
  });

  it("comes before the page's list, and each one works when the other fails", async () => {
    serveWaitingForNote(() => [november], { purchases: () => [pedro] });
    server.use(refuseOnce());
    renderPage(<WithholdingsPage />);
    expect(await screen.findByRole("table", { name: "Impostos retidos no período" })).toBeInTheDocument();
    const block = screen.getByRole("region", { name: TITLE });
    expect(await within(block).findByText(FAILURE)).toBeInTheDocument();
    await userEvent.click(within(block).getByRole("button", { name: "Tentar de novo" }));
    expect(await within(block).findByRole("table", { name: NOVEMBER_TABLE })).toBeInTheDocument();
    expect(screen.getAllByRole("table")[0]).toHaveAccessibleName(NOVEMBER_TABLE);
  });

  it("keeps the block's month when the page's filters are cleared", async () => {
    const urls: string[] = [];
    serveWaitingForNote(() => [november], { purchases: () => [pedro] });
    renderPage(<WithholdingsPage />, {
      searchParams: "?situacao=reverted&nota_mes=2026-11",
      onUrlUpdate: (event) => urls.push(event.queryString),
    });
    await screen.findByRole("table", { name: NOVEMBER_TABLE });
    await userEvent.click(await screen.findByRole("button", { name: "Limpar filtros" }));
    await waitFor(() => expect(urls.at(-1)).toBe("?nota_mes=2026-11"));
    expect(screen.getByRole("combobox", { name: "Mês: 11/2026" })).toBeInTheDocument();
  });

  it("draws nothing of it where the API does not have it", async () => {
    server.use(
      http.get("/purchase-withholdings/waiting-for-note", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderPage(<WithholdingsPage />);
    await screen.findByRole("table", { name: "Impostos retidos no período" });
    await waitFor(() => expect(screen.queryByRole("heading", { name: TITLE })).not.toBeInTheDocument());
    expect(screen.queryByText("Registro não encontrado.")).not.toBeInTheDocument();
  });

  it("has no serious or critical axe violation with a guide open and another closed", async () => {
    serveWaitingForNote(() => [november, december], {
      purchases: () => [pedro, ana],
      meta: { paid_purchases_count: 27 },
    });
    renderPage(<WithholdingsPage />);
    await screen.findByRole("table", { name: NOVEMBER_TABLE });
    await screen.findByRole("table", { name: "Impostos retidos no período" });
    expect(await seriousAxeViolations()).toEqual([]);
  });
});
