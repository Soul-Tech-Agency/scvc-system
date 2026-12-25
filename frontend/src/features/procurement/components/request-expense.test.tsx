import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http as mswHttp, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { setViewportWidth } from "@/test/match-media";
import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import type { PurchaseRequest } from "../api/purchase-requests";
import { expenseDescription, expenseState } from "../lib/expense";
import { aChoice, aListItem, cameras, quoting } from "../test/factories";
import { BUYER, member, renderPage, serveList, serveMe, serveNames, serveRequest, serveSettings } from "../test/helpers";
import { PurchaseRequestPage } from "./purchase-request-page";
import { PurchaseRequestsPage } from "./purchase-requests-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type Expense = NonNullable<PurchaseRequest["expense"]>;

const expense = (overrides: Partial<Expense> = {}): Expense => ({
  origin: "title",
  origin_id: "title-1",
  amount: 40000,
  recorded: true,
  payment: "open",
  ...overrides,
});

const bought = (overrides: Partial<PurchaseRequest> = {}) =>
  quoting({
    status: "bought",
    pending_expense: true,
    choice: aChoice({ quote_id: "quote-b", store_name: "Loja B", amount: 41000, lowest: true, reason: null }),
    bought: { bought_on: "2026-10-14", bought_by: "Ana" },
    ...overrides,
  });

const paidRequest = (overrides: Partial<Expense> = {}) => bought({ pending_expense: false, expense: expense(overrides) });

const openRequest = (request: PurchaseRequest, membership?: readonly string[], searchParams?: string) => {
  serveRequest(request);
  return renderPage(<PurchaseRequestPage id="request-12" />, { membership: membership && member([...membership]), searchParams });
};

describe("the expense of a request", () => {
  beforeEach(() => {
    resetNavigation();
    serveMe();
    serveNames();
    serveSettings(false);
  });

  it.each([
    ["open", "Despesa lançada: R$ 400,00"],
    [null, "Despesa lançada: R$ 400,00"],
    ["partial", "Pago em parte"],
    ["paid", "Pago: R$ 400,00"],
  ] as const)("says the state of the account: %s (AC-14c)", (payment, text) => {
    expect(expenseState(paidRequest({ payment }))?.replaceAll("\u00a0", " ")).toBe(text);
  });

  it("keeps the description within the account's limit", () => {
    const text = expenseDescription(bought({ item: "x".repeat(200) }));
    expect([...text]).toHaveLength(200);
    expect(text).toMatch(/^Pedido 012\/2026: 10 Saco x+…$/);
  });

  it("offers the suggested form and the other one", async () => {
    openRequest(bought());
    expect(await screen.findByRole("heading", { level: 2, name: "Falta lançar" })).toBeInTheDocument();
    expect(screen.getByText("A compra de R$ 410,00 ainda não virou despesa no financeiro.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Lançar despesa" })).toHaveAttribute("href", "/financeiro/contas-a-pagar/nova?pedido=request-12");
    expect(screen.getByRole("link", { name: "Lançar como compra de insumos" })).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("offers no form without the permission (AC-26)", async () => {
    openRequest(bought(), BUYER?.permissions);
    expect(await screen.findByText("Falta lançar")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Lançar despesa" })).not.toBeInTheDocument();
  });

  it("links to the account only for who may read it", async () => {
    const { unmount } = openRequest(paidRequest({ payment: "paid" }));
    expect(await screen.findByText("Pago: R$ 400,00 · Loja B, cotação de R$ 410,00")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver a conta a pagar" })).toHaveAttribute("href", "/financeiro/contas-a-pagar/title-1");
    unmount();
    openRequest(paidRequest({ payment: "paid" }), BUYER?.permissions);
    expect(await screen.findByText(/^Pago: R\$ 400,00/)).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ver a conta a pagar" })).not.toBeInTheDocument();
  });

  it("says only that the expense exists to who can't see prices", async () => {
    openRequest(bought({ pending_expense: false, choice: null, quotes: null, lowest_total: null }), ["purchase_request:read"]);
    expect(await screen.findByText("Despesa lançada.")).toBeInTheDocument();
    expect(document.body).not.toHaveTextContent("R$");
  });

  it("offers it again when the expense was undone (AC-24)", async () => {
    openRequest(bought({ expense: expense({ recorded: false, payment: null }) }));
    expect(await screen.findByRole("heading", { level: 2, name: "Despesa desfeita" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Lançar despesa" })).toBeInTheDocument();
  });

  it("waits for the expense just launched, and announces it", async () => {
    let reads = 0;
    server.use(
      mswHttp.get(`${API_URL}/purchase-requests/request-12`, () => {
        reads += 1;
        return HttpResponse.json({ data: reads > 1 ? paidRequest() : bought() });
      }),
    );
    renderPage(<PurchaseRequestPage id="request-12" />, { searchParams: "?despesa=lancada" });
    expect(await screen.findByText("Estamos atualizando o pedido.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Lançar despesa" })).not.toBeInTheDocument();
    expect(await screen.findByText("Despesa lançada: R$ 400,00.")).toBeInTheDocument();
    expect(reads).toBe(2);
  });

  it.each([
    ["a purchase with no expense", bought()],
    ["a request not bought", cameras({ id: "request-12" })],
  ])("claims no expense when the address was typed by hand: %s", async (_name, request) => {
    openRequest(request, undefined, "?despesa=lancada");
    expect(await screen.findByRole("heading", { level: 1, name: `Pedido ${request.number}` })).toBeInTheDocument();
    expect(document.body).not.toHaveTextContent("Despesa lançada");
  });

  it("lists the state, the queue of what is missing and its action", async () => {
    setViewportWidth(1280);
    const rows = [
      aListItem({ ...bought(), quotes: undefined, id: "r1", number: "001/2026" }),
      aListItem({ ...paidRequest({ payment: "partial" }), quotes: undefined, id: "r2", number: "002/2026", task: { id: "task-1", number: 12, title: null } }),
    ];
    const recorded = serveList(rows);
    server.use(
      mswHttp.get(`${API_URL}/purchase-requests`, ({ request }) => {
        const query = new URL(request.url).searchParams;
        if (query.get("per_page") === "1") {
          return HttpResponse.json({ data: [], meta: { page: 1, per_page: 1, total: query.has("pending_expense") ? 1 : 0 } });
        }
        recorded.queries.push(query);
        return HttpResponse.json({ data: rows, meta: { page: 1, per_page: 20, total: 2 } });
      }),
    );
    renderPage(<PurchaseRequestsPage />);
    const table = within(await screen.findByRole("table"));
    expect(table.getByRole("columnheader", { name: "Despesa" })).toBeInTheDocument();
    expect(table.getAllByText("Pago em parte").length).toBeGreaterThan(0);
    expect(table.getByText("Falta lançar")).toBeInTheDocument();
    expect(table.getByText("Da tarefa nº 12")).toBeInTheDocument();
    await userEvent.click(table.getByRole("button", { name: "Ações do pedido 001/2026" }));
    expect(await screen.findByRole("menuitem", { name: "Lançar despesa" })).toHaveAttribute("href", "/financeiro/contas-a-pagar/nova?pedido=r1");
    await userEvent.keyboard("{Escape}");

    expect(screen.getByText("1 pedido comprado ainda falta lançar como despesa.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Ver pedidos" }));
    await waitFor(() => expect(recorded.queries.at(-1)?.get("pending_expense")).toBe("true"));
    expect(recorded.queries.at(-1)?.get("status")).toBeNull();
  });
});
