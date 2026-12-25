import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http as mswHttp, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import type { PurchaseRequest } from "../api/purchase-requests";
import { aChoice, aMark, anApproval, cameras } from "../test/factories";
import { BUYER, errorJson, member, renderPage, serveMe, serveNames, servePost, serveSettings } from "../test/helpers";
import { TaskQuotes } from "./task-quotes";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const INVITE = /^Precisa comprar algo para esta tarefa\?/;
const TASK = { id: "task-1", title: "Cotação das câmeras" };
const NOBODY = member([]);

function serveTaskRequests(read: () => PurchaseRequest[]) {
  const queries: string[] = [];
  server.use(
    mswHttp.get(`${API_URL}/purchase-requests`, ({ request }) => {
      queries.push(new URL(request.url).search);
      const data = read().map((row) => ({ ...row, quotes_count: row.quotes?.length ?? null }));
      return HttpResponse.json({ data, meta: { page: 1, per_page: 100, total: data.length } });
    }),
  );
  return queries;
}

type Options = { membership?: Parameters<typeof member>[0]; responsible?: boolean; isOpen?: boolean };

function renderQuotes({ membership, responsible = false, isOpen = true }: Options = {}) {
  const onChange = vi.fn();
  const view = renderPage(<TaskQuotes task={TASK} isOpen={isOpen} responsible={responsible} onChange={onChange} />, {
    membership: membership ? member(membership) : responsible ? NOBODY : BUYER,
  });
  return { ...view, onChange };
}

const rowsOf = async () => within(await screen.findByRole("table")).getAllByRole("row").slice(1);

describe("TaskQuotes", () => {
  beforeEach(() => {
    resetNavigation();
    vi.spyOn(notify, "success");
    vi.spyOn(notify, "error");
    serveMe("Ana");
    serveNames();
    serveSettings(false);
  });

  it("orders the quotes by total and compares inside the model (AC-4)", async () => {
    const queries = serveTaskRequests(() => [cameras()]);
    renderQuotes();
    const rows = await rowsOf();
    expect(rows.map((row) => within(row).getAllByRole("button")[0].textContent)).toEqual(["Loja B", "Loja A", "Loja C"]);
    expect(within(rows[0]).queryByText(/Menor preço/)).not.toBeInTheDocument();
    expect(within(rows[1]).getByText("Menor preço do modelo")).toBeInTheDocument();
    expect(within(rows[2]).getByText("R$ 80,00 a mais")).toBeInTheDocument();
    expect(queries[0]).toBe("?task_id=task-1&per_page=100");

    await userEvent.click(screen.getByRole("button", { name: "Modelo 1" }));
    expect(screen.getByRole("button", { name: "Modelo 1" })).toHaveAttribute("aria-pressed", "true");
    const filtered = await rowsOf();
    expect(filtered).toHaveLength(2);
    expect(within(filtered[0]).getByText("Menor preço")).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("lets a responsible with no permission quote and choose, and nothing else (AC-14)", async () => {
    let request = cameras();
    serveTaskRequests(() => [request]);
    const recorded: unknown[] = [];
    server.use(
      mswHttp.post(`${API_URL}/purchase-requests/:id/mark`, async ({ request: sent }) => {
        recorded.push(await sent.json());
        request = cameras({ mark: aMark(), version: 4 });
        return HttpResponse.json({ data: request });
      }),
    );
    const { onChange } = renderQuotes({ responsible: true });
    await userEvent.click(await screen.findByRole("button", { name: "Escolher Loja A" }));
    await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Escolher esta" }));

    expect(await screen.findByText("Escolhida: Loja A, R$ 2.080,00 · R$ 280,00 a mais que o menor preço.")).toBeInTheDocument();
    expect(recorded).toEqual([{ quote_id: "cam-a", version: 3 }]);
    expect(screen.queryByRole("button", { name: "Transformar em compra" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Pedido 020/2026" })).not.toBeInTheDocument();
    expect(onChange).toHaveBeenLastCalledWith({ nextStep: false });

    await userEvent.click(screen.getByRole("button", { name: "Loja A" }));
    const sheet = within(await screen.findByRole("dialog", { name: "Loja A" }));
    expect(sheet.getAllByRole("button").map((button) => button.textContent)).toEqual(["Tirar a escolha", "Corrigir cotação", "Fechar"]);
    expect(sheet.getByText("Total com frete")).toBeInTheDocument();
  });

  it("shows nothing and asks nothing to who can't see prices, and everything once he can", async () => {
    const queries = serveTaskRequests(() => [cameras()]);
    const seeing = renderQuotes({ membership: ["purchase_request:read", "quote:read", "task:read"] });
    expect(await screen.findByRole("heading", { name: "Cotações" })).toBeInTheDocument();
    expect(await screen.findByRole("button", { name: "Loja A" })).toBeInTheDocument();
    expect(queries).toHaveLength(1);
    seeing.unmount();
    queries.length = 0;

    const { onChange } = renderQuotes({ membership: ["purchase_request:read", "task:read"] });
    await waitFor(() => expect(onChange).toHaveBeenCalledWith({ nextStep: false }));
    expect(screen.queryByRole("heading", { name: "Cotações" })).not.toBeInTheDocument();
    expect(queries).toEqual([]);
  });

  it("turns the chosen quote into a purchase, with the reason filled (AC-8, AC-9)", async () => {
    serveTaskRequests(() => [cameras({ mark: aMark({ reason: "Entrega antes" }) })]);
    const recorded = servePost("buy", cameras({ status: "bought", version: 4 }));
    const { onChange } = renderQuotes();
    await userEvent.click(await screen.findByRole("button", { name: "Transformar em compra" }));
    expect(onChange).toHaveBeenLastCalledWith({ nextStep: true });
    const dialog = within(await screen.findByRole("dialog", { name: "Marcar compra na Loja A?" }));
    expect(dialog.getByText("Há uma mais barata: Loja B, Modelo 2, R$ 1.800,00.")).toBeInTheDocument();
    expect(dialog.getByRole("textbox", { name: "Por que não escolheu o menor preço?" })).toHaveValue("Entrega antes");
    await waitFor(() => expect(dialog.getByRole("combobox", { name: "Quem comprou" })).toHaveValue("Ana"));
    await userEvent.click(dialog.getByRole("button", { name: "Marcar compra" }));
    await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Compra marcada."));
    expect(recorded.bodies).toEqual([{ quote_id: "cam-a", reason: "Entrega antes", bought_by: "Ana", version: 3 }]);
  });

  it("sends for approval when the company requires it, and buys after it (AC-10)", async () => {
    serveSettings(true);
    let request = cameras({ mark: aMark({ quote_id: "cam-b" }) });
    serveTaskRequests(() => [request]);
    const { unmount } = renderQuotes();
    servePost("choose", cameras({ status: "awaiting_approval", version: 4 }));
    await userEvent.click(await screen.findByRole("button", { name: "Enviar para aprovação" }));
    const dialog = within(await screen.findByRole("dialog", { name: "Enviar para aprovação" }));
    await userEvent.click(dialog.getByRole("button", { name: "Enviar para aprovação" }));
    await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Enviado para aprovação."));
    unmount();

    request = cameras({
      status: "approved",
      choice: aChoice({ quote_id: "cam-b", store_name: "Loja B", amount: 180000, lowest: true, reason: null }),
      approval: anApproval({ quote_id: "cam-b", store_name: "Loja B", amount: 180000 }),
    });
    renderQuotes();
    expect(await screen.findByText("Aprovado: Loja B, R$ 1.800,00")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Marcar compra" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Adicionar cotação" })).not.toBeInTheDocument();
  });

  it("invites to the first quote only while the task is open", async () => {
    serveTaskRequests(() => []);
    const { unmount } = renderQuotes({ responsible: true });
    expect(await screen.findByText(INVITE)).toBeInTheDocument();
    unmount();
    const { onChange } = renderQuotes({ responsible: true, isOpen: false });
    await waitFor(() => expect(onChange).toHaveBeenCalled());
    await waitFor(() => expect(screen.queryByRole("heading", { name: "Cotações" })).not.toBeInTheDocument());
  });

  it("fails alone, with a retry", async () => {
    let fail = true;
    server.use(
      mswHttp.get(`${API_URL}/purchase-requests`, () =>
        fail
          ? HttpResponse.json(errorJson("internal", "Erro interno. Tente novamente."), { status: 500 })
          : HttpResponse.json({ data: [], meta: { page: 1, per_page: 100, total: 0 } }),
      ),
    );
    renderQuotes();
    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    fail = false;
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByText(INVITE)).toBeInTheDocument();
  });
});

async function fillFirstQuote() {
  await userEvent.click(await screen.findByRole("button", { name: "Adicionar cotação" }));
  const dialog = within(await screen.findByRole("dialog", { name: "Adicionar cotação" }));
  expect(dialog.getByRole("textbox", { name: "O que comprar" })).toHaveValue("Cotação das câmeras");
  await userEvent.clear(dialog.getByRole("textbox", { name: "O que comprar" }));
  await userEvent.type(dialog.getByRole("textbox", { name: "O que comprar" }), "Câmera externa");
  await userEvent.type(dialog.getByRole("textbox", { name: "Quantidade" }), "8");
  await userEvent.click(dialog.getByRole("combobox", { name: "Unidade" }));
  await userEvent.click(await screen.findByRole("option", { name: "Unidade" }));
  await userEvent.type(await dialog.findByRole("textbox", { name: "Loja" }), "Loja A");
  await userEvent.type(dialog.getByRole("textbox", { name: /^Preço por unidade/ }), "25000");
  return dialog;
}

describe("the first quote of a task", () => {
  beforeEach(() => {
    resetNavigation();
    vi.spyOn(notify, "success");
    vi.spyOn(notify, "error");
    serveMe("Ana");
    serveNames();
    serveSettings(false);
  });

  it("creates the request and its quote in one step (AC-1)", async () => {
    let rows: PurchaseRequest[] = [];
    serveTaskRequests(() => rows);
    const bodies: unknown[] = [];
    server.use(
      mswHttp.post(`${API_URL}/purchase-requests`, async ({ request }) => {
        bodies.push(await request.json());
        if (bodies.length === 1) return HttpResponse.json(errorJson("invalid", "O link é inválido.", "quote.link"), { status: 422 });
        rows = [cameras()];
        return HttpResponse.json({ data: rows[0] }, { status: 201 });
      }),
    );
    renderQuotes({ responsible: true });
    const dialog = await fillFirstQuote();
    await userEvent.click(dialog.getByRole("button", { name: "Salvar cotação" }));
    expect(await dialog.findByText("O link é inválido.")).toBeInTheDocument();
    await userEvent.click(dialog.getByRole("button", { name: "Salvar cotação" }));

    expect(await screen.findByRole("heading", { level: 3, name: "Câmera externa" })).toBeInTheDocument();
    expect(bodies[1]).toEqual({
      task_id: "task-1",
      item: "Câmera externa",
      quantity: "8",
      unit: "unit",
      requested_by: "Ana",
      quote: { store_name: "Loja A", product_unit_price: 25000, service_unit_price: 0 },
    });
    expect(notify.success).toHaveBeenCalledWith("Cotação adicionada.");
  });

  it("reads the items again when the answer never comes, and finds what was saved", async () => {
    let rows: PurchaseRequest[] = [];
    serveTaskRequests(() => rows);
    let sent = 0;
    server.use(
      mswHttp.post(`${API_URL}/purchase-requests`, () => {
        sent += 1;
        rows = [cameras()];
        return HttpResponse.error();
      }),
    );
    renderQuotes({ responsible: true });
    const dialog = await fillFirstQuote();
    await userEvent.click(dialog.getByRole("button", { name: "Salvar cotação" }));
    expect(await screen.findByRole("heading", { level: 3, name: "Câmera externa" })).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(sent).toBe(1);
  });

  it("holds the form while the items can't be read after a lost answer", async () => {
    let offline = false;
    serveTaskRequests(() => []);
    renderQuotes({ responsible: true });
    const dialog = await fillFirstQuote();
    server.use(
      mswHttp.post(`${API_URL}/purchase-requests`, () => HttpResponse.error()),
      mswHttp.get(`${API_URL}/purchase-requests`, () =>
        offline ? HttpResponse.error() : HttpResponse.json({ data: [], meta: { page: 1, per_page: 100, total: 0 } }),
      ),
    );
    offline = true;
    await userEvent.click(dialog.getByRole("button", { name: "Salvar cotação" }));
    const retry = await dialog.findByRole("button", { name: "Tentar de novo" });
    expect(dialog.getByRole("button", { name: "Salvar cotação" })).toBeDisabled();
    offline = false;
    await userEvent.click(retry);
    await waitFor(() => expect(dialog.getByRole("button", { name: "Salvar cotação" })).toBeEnabled());
    expect(dialog.getByRole("textbox", { name: "Loja" })).toHaveValue("Loja A");
  });
});
