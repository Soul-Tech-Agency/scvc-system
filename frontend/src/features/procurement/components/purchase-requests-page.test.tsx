import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { setViewportWidth } from "@/test/match-media";
import { resetNavigation, setLocation } from "@/test/navigation";

import { aChoice, aListItem, aRequest } from "../test/factories";
import { BUYER, member, renderPage, serveList, serveMe, serveNames, servePost, serveRequest, serveSettings } from "../test/helpers";
import { PurchaseRequestsPage } from "./purchase-requests-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const OPEN = "waiting,quoting,awaiting_approval,approved,rejected";

const ROWS = [
  aListItem({
    id: "r14",
    number: "014/2026",
    item: "Óleo 15W40",
    quantity: "2",
    unit: "gallon",
    requested_by: "Zé",
    status: "awaiting_approval",
    product_id: "p1",
    choice: aChoice({ store_name: "Loja C", amount: 27000 }),
    quotes_count: 3,
  }),
  aListItem({
    id: "r13",
    number: "013/2026",
    item: "Solda do eixo da carreta",
    quantity: "1",
    unit: "service",
    requested_by: "Marcelino",
    status: "quoting",
    lowest_total: 18000,
    quotes_count: 2,
  }),
  aListItem({
    id: "r11",
    number: "011/2026",
    item: "Lâmpadas de LED",
    quantity: "2.5",
    unit: "meter",
    status: "bought",
    choice: aChoice({ quote_id: null, store_name: "Mercado Z", amount: 8500 }),
  }),
];

describe("PurchaseRequestsPage", () => {
  beforeEach(() => {
    resetNavigation();
    setLocation("/comercial/compras/pedidos");
    setViewportWidth(1024);
    serveMe();
    serveNames();
  });

  it("opens on the open requests, with values and the strip (AC-15)", async () => {
    serveSettings(true);
    const recorded = serveList(ROWS, { awaiting_approval: 2, approved: 1, rejected: 0 });
    renderPage(<PurchaseRequestsPage />);

    expect(await screen.findByRole("link", { name: "Pedido 014/2026" })).toBeInTheDocument();
    expect(recorded.queries[0].get("status")).toBe(OPEN);
    expect(recorded.queries[0].get("from")).toBeNull();
    expect(screen.getByText("3 pedidos")).toBeInTheDocument();
    expect(screen.getByText("2 pedidos esperam a sua aprovação.")).toBeInTheDocument();
    expect(screen.getByText("1 pedido aprovado espera a compra.")).toBeInTheDocument();
    expect(screen.queryByText(/não foram aprovados/)).not.toBeInTheDocument();

    const table = screen.getByRole("table", { name: "Lista de pedidos de compra" });
    expect(within(table).getByText("Loja C, cotação")).toBeInTheDocument();
    expect(within(table).getByText("a partir de R$ 180,00")).toBeInTheDocument();
    expect(within(table).getByText("2 lojas")).toBeInTheDocument();
    expect(within(table).getByText("Mercado Z, sem cotação")).toBeInTheDocument();
    expect(within(table).getByText(/2,5\smetros lineares/)).toBeInTheDocument();
    expect(within(table).getByText("Produto do estoque")).toBeInTheDocument();
    expect(screen.queryByRole("navigation", { name: "Tipos de compra" })).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("filters by the strip's situation", async () => {
    serveSettings(true);
    const recorded = serveList(ROWS, { awaiting_approval: 2 });
    const user = userEvent.setup();
    renderPage(<PurchaseRequestsPage />);

    await user.click(await screen.findByRole("button", { name: "Ver pedidos" }));
    await waitFor(() => expect(recorded.queries.at(-1)?.get("status")).toBe("awaiting_approval"));
    expect(screen.queryByText("2 pedidos esperam a sua aprovação.")).not.toBeInTheDocument();
  });

  it("hides the value column, the strip, and the tabs from a requester (AC-17)", async () => {
    serveSettings(false);
    serveList(ROWS.map((row) => ({ ...row, choice: null, lowest_total: null, quotes_count: null })));
    renderPage(<PurchaseRequestsPage />, { membership: member(["purchase_request:read", "purchase_request:create"]) });

    expect(await screen.findByRole("link", { name: "Pedido 014/2026" })).toBeInTheDocument();
    expect(screen.queryByRole("columnheader", { name: "Valor" })).not.toBeInTheDocument();
    expect(screen.queryByText("Pedidos que precisam de você")).not.toBeInTheDocument();
    expect(screen.queryByRole("navigation", { name: "Tipos de compra" })).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Novo pedido" })).toBeInTheDocument();
  });

  it("lists the approval statuses only while the company requires approval", async () => {
    serveSettings(false);
    serveList(ROWS);
    const user = userEvent.setup();
    renderPage(<PurchaseRequestsPage />, { membership: BUYER });

    await user.click(await screen.findByRole("combobox", { name: "Situação: Em andamento" }));
    expect(screen.getByRole("option", { name: "Comprado" })).toBeInTheDocument();
    expect(screen.queryByRole("option", { name: "Aguardando aprovação" })).not.toBeInTheDocument();
  });

  it("sends the chosen situation and the search", async () => {
    serveSettings(false);
    const recorded = serveList(ROWS);
    const user = userEvent.setup();
    renderPage(<PurchaseRequestsPage />, { membership: BUYER });

    await user.click(await screen.findByRole("combobox", { name: "Situação: Em andamento" }));
    await user.click(screen.getByRole("option", { name: "Todas" }));
    await waitFor(() => expect(recorded.queries.at(-1)?.has("status")).toBe(false));
    await user.type(within(screen.getByRole("search", { name: "Buscar pedidos" })).getByRole("textbox"), "12/2026");
    await waitFor(() => expect(recorded.queries.at(-1)?.get("search")).toBe("12/2026"));
  });

  it("searches the requester names on the server, not only the first names", async () => {
    serveSettings(false);
    serveList(ROWS);
    const terms: string[] = [];
    server.use(
      http.get("/purchase-requests/person-names", ({ request, response }) => {
        const term = new URL(request.url).searchParams.get("search") ?? "";
        terms.push(term);
        return response(200).json({ data: term === "" ? ["Ana"] : ["Zuleide Prado"] });
      }),
    );
    const user = userEvent.setup();
    renderPage(<PurchaseRequestsPage />, { membership: BUYER });

    await user.click(await screen.findByRole("combobox", { name: "Solicitado por: Todos" }));
    expect(await screen.findByRole("option", { name: "Ana" })).toBeInTheDocument();
    await user.type(screen.getByRole("combobox", { name: "Buscar quem pediu" }), "zul");

    expect(await screen.findByRole("option", { name: "Zuleide Prado" })).toBeInTheDocument();
    expect(screen.queryByRole("option", { name: "Ana" })).not.toBeInTheDocument();
    expect(terms.at(-1)).toBe("zul");
  });

  it("trims the requester search term and shows a loading cue while the new term is fetched", async () => {
    serveSettings(false);
    serveList(ROWS);
    const terms: string[] = [];
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      http.get("/purchase-requests/person-names", async ({ request, response }) => {
        const term = new URL(request.url).searchParams.get("search") ?? "";
        terms.push(term);
        if (term !== "") await gate;
        return response(200).json({ data: term === "" ? ["Ana"] : ["Zuleide Prado"] });
      }),
    );
    const user = userEvent.setup();
    renderPage(<PurchaseRequestsPage />, { membership: BUYER });

    await user.click(await screen.findByRole("combobox", { name: "Solicitado por: Todos" }));
    expect(await screen.findByRole("option", { name: "Ana" })).toBeInTheDocument();
    await user.type(screen.getByRole("combobox", { name: "Buscar quem pediu" }), " zul ");

    await waitFor(() => expect(screen.getByRole("listbox")).toHaveAttribute("aria-busy", "true"));
    expect(screen.queryByRole("option", { name: "Ana" })).not.toBeInTheDocument();
    release();

    expect(await screen.findByRole("option", { name: "Zuleide Prado" })).toBeInTheDocument();
    expect(terms.filter((term) => term !== "")).not.toContain(" zul ");
    expect(terms.at(-1)).toBe("zul");
  });

  it("tells a company with no request yet", async () => {
    serveSettings(false);
    serveList([], { all: 0 });
    renderPage(<PurchaseRequestsPage />, { membership: BUYER });
    expect(await screen.findByText("Nenhum pedido de compra ainda")).toBeInTheDocument();
  });

  it("tells when every request is finished", async () => {
    serveSettings(false);
    serveList([], { all: 4 });
    renderPage(<PurchaseRequestsPage />, { membership: BUYER });
    expect(await screen.findByText("Nenhum pedido em andamento")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Ver todos" })).toBeInTheDocument();
  });

  it("cancels a request from the row menu with a reason (AC-14)", async () => {
    serveSettings(false);
    serveList(ROWS);
    serveRequest(aRequest({ id: "r13", number: "013/2026", item: "Solda do eixo da carreta", quantity: "1", unit: "service" }));
    const recorded = servePost("cancel", aRequest({ status: "canceled" }));
    const user = userEvent.setup();
    renderPage(<PurchaseRequestsPage />, { membership: BUYER });

    await user.click(await screen.findByRole("button", { name: "Ações do pedido 013/2026" }));
    await user.click(screen.getByRole("menuitem", { name: "Cancelar pedido" }));
    const dialog = await screen.findByRole("dialog", { name: "Cancelar o pedido 013/2026?" });
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
    await user.click(within(dialog).getByRole("button", { name: "Cancelar pedido" }));
    expect(await within(dialog).findByText("Informe o motivo do cancelamento.")).toBeInTheDocument();
    await user.type(within(dialog).getByRole("textbox", { name: "Motivo do cancelamento" }), "Feito pela equipe");
    await user.click(within(dialog).getByRole("button", { name: "Cancelar pedido" }));
    await waitFor(() => expect(recorded.bodies[0]).toEqual({ reason: "Feito pela equipe", version: 3 }));
  });

  it("keeps Situação in the sheet draft on a phone until Aplicar", async () => {
    setViewportWidth(360);
    serveSettings(false);
    const recorded = serveList(ROWS);
    renderPage(<PurchaseRequestsPage />, { membership: BUYER });

    await userEvent.click(await screen.findByRole("button", { name: "Filtros" }));
    const sheet = await screen.findByRole("dialog", { name: "Filtros" });
    await userEvent.click(within(sheet).getByRole("combobox", { name: /^Situação/ }));
    await userEvent.click(await screen.findByRole("option", { name: "Todas" }));

    expect(recorded.queries.every((query) => query.get("status") === OPEN)).toBe(true);
    await userEvent.click(within(sheet).getByRole("button", { name: "Aplicar" }));

    await waitFor(() => expect(recorded.queries.at(-1)?.get("status")).toBeNull());
  });

  it("keeps the Período in the sheet draft on a phone: closing without Aplicar sends no new request", async () => {
    setViewportWidth(360);
    serveSettings(false);
    const recorded = serveList(ROWS);
    renderPage(<PurchaseRequestsPage />, { membership: BUYER });

    await userEvent.click(await screen.findByRole("button", { name: "Filtros" }));
    const sheet = await screen.findByRole("dialog", { name: "Filtros" });
    const before = recorded.queries.length;
    await userEvent.click(within(sheet).getByRole("button", { name: /^Período/ }));
    await userEvent.click(await screen.findByRole("radio", { name: "Hoje" }));
    await userEvent.keyboard("{Escape}");

    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Filtros" })).not.toBeInTheDocument());
    expect(recorded.queries.length).toBe(before);
    expect(recorded.queries.at(-1)?.has("from")).toBe(false);
  });

  it("shows the phone item with its money line", async () => {
    setViewportWidth(360);
    serveSettings(false);
    serveList(ROWS);
    renderPage(<PurchaseRequestsPage />, { membership: BUYER });
    expect(await screen.findByText("Mercado Z, R$ 85,00, sem cotação")).toBeInTheDocument();
    expect(screen.getByText("a partir de R$ 180,00 · 2 lojas")).toBeInTheDocument();
  });
});
