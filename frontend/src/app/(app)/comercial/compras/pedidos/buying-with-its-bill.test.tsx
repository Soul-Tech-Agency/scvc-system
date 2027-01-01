import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { delay, http as mswHttp, HttpResponse } from "msw";
import type { ReactElement } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { TaskRouteView } from "@/app/(app)/tarefas/[id]/task-route-view";
import { EXPENSE_ID, PARTNER_ID, aCategory, aTitle, anInputPurchase, someSettings } from "@/features/finance/test/factories";
import { serveCategories, servePartners, serveProducts, serveSettings as serveFinanceSettings } from "@/features/finance/test/helpers";
import type { BuyBody, PurchaseRequest } from "@/features/procurement/api/purchase-requests";
import { aChoice, aMark, aQuote, anApproval, quoting } from "@/features/procurement/test/factories";
import { BUYER, errorJson, member, renderPage, serveMe, serveNames, serveSettings } from "@/features/procurement/test/helpers";
import { aTask } from "@/features/tasks/test/factories";
import { serveAreas, serveMemberNames, serveSectors } from "@/features/tasks/test/helpers";
import { serveTask } from "@/features/tasks/test/render-page";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { productQueryOptions } from "@/lib/records/products";
import { seriousAxeViolations } from "@/test/axe";
import { aCompany, aPartner, aProduct } from "@/test/factories";
import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";

import { PurchaseRequestRouteView } from "./[id]/purchase-request-route-view";
import { PurchaseRequestsRouteView } from "./purchase-requests-route-view";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const STORE = "Loja Exemplo";
const BLOCK = "Conta a pagar (opcional)";
const hint = (when: string) =>
  `Com os três preenchidos, a conta é criada junto. Sem eles, o financeiro é avisado para lançar. Se ${when}, deixe os três em branco e, depois de marcar, use “Lançar despesa”.`;
const FILL_IN = "Preencha, ou deixe os três em branco.";
const CLEAR = "Deixar os três em branco";
const AS_TODAY = "Ao marcar, o pedido passa para Comprado e fica em “Falta lançar” até o financeiro lançar a despesa.";
const withBill = (value: string) => `Ao marcar, o pedido passa para Comprado e a conta a pagar de ${value} é criada junto.`;
const OFFLINE = "Sem conexão com o servidor. Confira a internet e tente de novo.";
const ALREADY_BOUGHT = "O pedido já foi comprado. Desfaça a compra antes.";
const LAUNCH = { action: { label: "Lançar despesa", onClick: expect.any(Function) } };
const UNKNOWN = `A compra foi marcada, mas não foi possível saber se a conta foi criada: ${OFFLINE}`;
const another = (purchase: string) => `A conta não foi criada, porque a compra marcada no pedido é outra: ${purchase}.`;

const PERMISSIONS = [...BUYER.permissions, "task:read", "title:create", "title:read", "partner:read", "category:read"];
const ANA = member(PERMISSIONS);

const BILL = {
  kind: "payable",
  partner_id: PARTNER_ID,
  category_id: EXPENSE_ID,
  description: "Pedido 012/2026: 20 pares Luva de raspa",
  installments: [{ due_on: "2026-11-10", amount: 41_000 }],
  purchase_request_id: "request-12",
  purchase_request_version: 4,
};

const STOCK_BLOCK = "Compra de insumos (opcional)";
const STOCK_FILL_IN = "Preencha, ou deixe tudo em branco.";
const STOCK_CLEAR = "Deixar tudo em branco";
const STOCK_PERMISSIONS = [...PERMISSIONS, "input_purchase:create", "input_purchase:read", "product:read"];
const MARIA = member(STOCK_PERMISSIONS);
const FERTILIZER = aProduct({ id: "product-1", name: "Adubo Exemplo", category: "fertilizer", subcategory: null });
const ofStock = (order: PurchaseRequest): PurchaseRequest => ({
  ...order,
  item: "Adubo Exemplo",
  quantity: "2000",
  unit: "kilogram",
  product_id: FERTILIZER.id,
  product_name: FERTILIZER.name,
});
const inputPurchase = (awaits_delivery: boolean) => ({
  supplier_id: PARTNER_ID,
  purchased_on: todayInBrasilia(),
  category_id: EXPENSE_ID,
  items: [{ product_id: FERTILIZER.id, quantity: 2_000_000, cost: 41_000 }],
  awaits_delivery,
  installments: [{ due_on: "2026-11-10", amount: 41_000 }],
  purchase_request_id: "request-12",
  purchase_request_version: 4,
});

const gloves = (overrides: Partial<PurchaseRequest> = {}) =>
  quoting({
    item: "Luva de raspa",
    quantity: "20",
    unit: "pair",
    quotes: [aQuote({ store_name: STORE, total: 41_000, lowest: true })],
    lowest_total: 41_000,
    ...overrides,
  });
const WITHOUT_QUOTES = gloves({ status: "waiting", quotes: [], lowest_total: null });
const OF_A_TASK = gloves({ mark: aMark({ quote_id: "quote-a" }), task: { id: "task-1", number: 12, title: "Comprar luvas" } });
const APPROVED = gloves({
  status: "approved",
  choice: aChoice({ quote_id: "quote-a", store_name: STORE, amount: 44_500, lowest: true, reason: null }),
  approval: anApproval({ quote_id: "quote-a", store_name: STORE, amount: 44_500 }),
});

function bought(order: PurchaseRequest, body: Partial<BuyBody> = {}): PurchaseRequest {
  const { quote_id = null, store_name, amount, bought_on, bought_by } = body;
  return {
    ...order,
    status: "bought",
    pending_expense: true,
    version: order.version + 1,
    choice: order.choice ?? aChoice({ quote_id, store_name: store_name ?? STORE, amount: amount ?? 41_000, lowest: true, reason: null }),
    bought: { bought_on: bought_on ?? todayInBrasilia(), bought_by: bought_by ?? "Ana" },
  };
}

function launched(order: PurchaseRequest, origin: "title" | "input_purchase" = "title"): PurchaseRequest {
  const expense = { origin, origin_id: "title-1", amount: order.choice?.amount ?? 0, recorded: true, payment: "open" as const };
  return { ...order, pending_expense: false, expense };
}

type Answer = "saves" | "saves and is lost" | "is lost" | (() => Response);

function refuse(status: number, code: string, message: string): Response {
  return HttpResponse.json(errorJson(code, message), { status });
}

function reply(answer: Answer, save: () => object): Response {
  if (typeof answer === "function") return answer();
  const data = answer === "is lost" ? null : save();
  return answer === "saves" ? HttpResponse.json({ data }) : HttpResponse.error();
}

function serveOrder(order: PurchaseRequest, answers: { buy?: Answer; bill?: Answer } = {}) {
  const world = {
    order,
    readable: true,
    hangs: false,
    log: [] as string[],
    buys: [] as unknown[],
    bills: [] as unknown[],
    inputs: [] as unknown[],
    keys: [] as (string | null)[],
  };
  server.use(
    mswHttp.get(`${API_URL}/purchase-requests`, ({ request }) => {
      const perPage = Number(new URL(request.url).searchParams.get("per_page") ?? 20);
      if (perPage === 1) return HttpResponse.json({ data: [], meta: { page: 1, per_page: 1, total: 0 } });
      world.log.push("list");
      const row = { ...world.order, quotes_count: world.order.quotes?.length ?? 0 };
      return HttpResponse.json({ data: [row], meta: { page: 1, per_page: perPage, total: 1 } });
    }),
    mswHttp.get(`${API_URL}/purchase-requests/${order.id}`, async () => {
      if (world.hangs) await delay("infinite");
      return world.readable ? HttpResponse.json({ data: world.order }) : HttpResponse.error();
    }),
    mswHttp.post(`${API_URL}/purchase-requests/${order.id}/buy`, async ({ request }) => {
      const body = (await request.json()) as BuyBody;
      world.log.push("buy");
      world.buys.push(body);
      if (world.order.status === "bought") return refuse(422, "purchase_request_bought", ALREADY_BOUGHT);
      return reply(answers.buy ?? "saves", () => (world.order = bought(world.order, body)));
    }),
    mswHttp.post(`${API_URL}/titles`, async ({ request }) => {
      world.log.push("bill");
      world.bills.push(await request.json());
      world.keys.push(request.headers.get("Idempotency-Key"));
      return reply(answers.bill ?? "saves", () => {
        world.order = launched(world.order);
        return aTitle();
      });
    }),
    mswHttp.post(`${API_URL}/input-purchases`, async ({ request }) => {
      world.log.push("bill");
      world.inputs.push(await request.json());
      world.keys.push(request.headers.get("Idempotency-Key"));
      return reply(answers.bill ?? "saves", () => {
        world.order = launched(world.order, "input_purchase");
        return anInputPurchase();
      });
    }),
  );
  return world;
}

function hurryTheRereads() {
  const wait = globalThis.setTimeout;
  vi.stubGlobal("setTimeout", (run: (...rest: unknown[]) => void, ms?: number, ...rest: unknown[]) =>
    wait(run, ms === 500 ? 0 : ms, ...rest),
  );
}

type Opened = ReturnType<typeof within>;

async function opened(): Promise<Opened> {
  const dialog = within(await screen.findByRole("dialog"));
  await waitFor(() => expect(dialog.getByRole("combobox", { name: "Quem comprou" })).toHaveValue("Ana"));
  return dialog;
}

async function fromList() {
  await userEvent.click(await screen.findByRole("button", { name: "Ações do pedido 012/2026" }));
  await userEvent.click(await screen.findByRole("menuitem", { name: "Marcar compra sem cotação" }));
  const dialog = await opened();
  await userEvent.type(dialog.getByRole("combobox", { name: "Loja" }), STORE);
  await userEvent.type(dialog.getByRole("textbox", { name: "Valor da compra" }), "41000");
  return dialog;
}

async function fromOrder() {
  await userEvent.click(await screen.findByRole("button", { name: `Marcar compra (${STORE})` }));
  return opened();
}

async function fromApproved() {
  await userEvent.click(await screen.findByRole("button", { name: "Marcar compra" }));
  return opened();
}

async function fromTask() {
  await userEvent.click(await screen.findByRole("button", { name: "Transformar em compra" }));
  return opened();
}

type Filling = { supplier?: boolean; category?: boolean; due?: string };

async function fill(dialog: Opened, { supplier = true, category = true, due = "10112026" }: Filling = {}) {
  if (supplier) {
    await userEvent.click(dialog.getByRole("combobox", { name: "Fornecedor" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Loja Exemplo Ltda/ }));
  }
  if (category) {
    await userEvent.click(dialog.getByRole("combobox", { name: "Categoria" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Energia/ }));
  }
  if (due) await userEvent.type(dialog.getByRole("textbox", { name: "Vencimento" }), due);
}

async function fillStock(dialog: Opened, arrival = "Já chegou", quantity = "2000") {
  await dialog.findByRole("group", { name: STOCK_BLOCK });
  await fill(dialog);
  await userEvent.type(dialog.getByRole("textbox", { name: "Quantidade" }), quantity);
  await userEvent.click(dialog.getByRole("radio", { name: arrival }));
}

const mark = (dialog: Opened) => userEvent.click(dialog.getByRole("button", { name: "Marcar compra" }));

const PLACES: [string, ReactElement, PurchaseRequest, () => Promise<Opened>, Partial<BuyBody>][] = [
  ["the list", <PurchaseRequestsRouteView key="list" />, WITHOUT_QUOTES, fromList, { store_name: STORE, amount: 41_000 }],
  ["the order's page", <PurchaseRequestRouteView key="order" id="request-12" />, gloves(), fromOrder, { quote_id: "quote-a" }],
  ["a task", <TaskRouteView key="task" id="task-1" />, OF_A_TASK, fromTask, { quote_id: "quote-a" }],
];

const showOrder = (membership = ANA, company = aCompany()) =>
  renderPage(<PurchaseRequestRouteView id="request-12" />, { membership, company });

type Purchase = Pick<NonNullable<PurchaseRequest["choice"]>, "quote_id" | "store_name" | "amount">;
type OldWindow = "the quote chosen" | "the approved value" | "the value typed";

const OLD_WINDOWS: Record<OldWindow, [ReactElement, PurchaseRequest, () => Promise<Opened>]> = {
  "the quote chosen": [<PurchaseRequestRouteView key="quote" id="request-12" />, gloves(), fromOrder],
  "the approved value": [<PurchaseRequestRouteView key="approved" id="request-12" />, APPROVED, fromApproved],
  "the value typed": [<PurchaseRequestsRouteView key="typed" />, WITHOUT_QUOTES, fromList],
};

const OTHER_PURCHASES: [OldWindow, string, Purchase, string][] = [
  ["the quote chosen", "store", { quote_id: "quote-a", store_name: "Loja Dois", amount: 41_000 }, "Loja Dois, cotação de R$\u00a0410,00"],
  ["the quote chosen", "value", { quote_id: "quote-a", store_name: STORE, amount: 38_000 }, "Loja Exemplo, cotação de R$\u00a0380,00"],
  ["the quote chosen", "quote", { quote_id: "quote-b", store_name: STORE, amount: 41_000 }, "Loja Exemplo, cotação de R$\u00a0410,00"],
  ["the approved value", "store", { quote_id: "quote-a", store_name: "Loja Dois", amount: 44_500 }, "Loja Dois, cotação de R$\u00a0445,00"],
  ["the approved value", "value", { quote_id: "quote-a", store_name: STORE, amount: 38_000 }, "Loja Exemplo, cotação de R$\u00a0380,00"],
  ["the value typed", "store", { quote_id: null, store_name: "Loja Dois", amount: 41_000 }, "Loja Dois, R$\u00a0410,00, sem cotação"],
  ["the value typed", "value", { quote_id: null, store_name: STORE, amount: 38_000 }, "Loja Exemplo, R$\u00a0380,00, sem cotação"],
];

describe("marking a purchase with its bill", () => {
  beforeEach(() => {
    resetNavigation();
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    vi.spyOn(notify, "error").mockImplementation(() => 1);
    serveMe("Ana");
    serveNames();
    serveSettings(false);
    serveAreas([]);
    serveSectors([]);
    serveMemberNames();
    serveTask(aTask({ id: "task-1", title: "Comprar luvas", status: "in_progress" }));
    serveCategories([aCategory()]);
    servePartners([aPartner({ id: PARTNER_ID, name: "Loja Exemplo Ltda", types: ["supplier"] })]);
  });

  it("offers the bill after today's fields, empty, and searches the supplier by the store's name (AC-1)", async () => {
    const partners = servePartners([]);
    serveOrder(gloves());
    showOrder();
    const dialog = await fromOrder();
    const block = dialog.getByRole("group", { name: BLOCK });
    expect(block).toHaveAccessibleDescription(hint("o item entra no estoque"));
    expect(
      dialog.getByRole("combobox", { name: "Quem comprou" }).compareDocumentPosition(block) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
    expect(within(block).getByRole("combobox", { name: "Fornecedor" })).toHaveTextContent("Escolha o parceiro");
    expect(within(block).getByRole("combobox", { name: "Categoria" })).toHaveTextContent("Escolha a categoria");
    expect(within(block).getByRole("textbox", { name: "Vencimento" })).toHaveValue("");
    expect(within(block).queryByRole("button", { name: CLEAR })).not.toBeInTheDocument();
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);

    await userEvent.click(within(block).getByRole("combobox", { name: "Fornecedor" }));
    expect(screen.getByRole("combobox", { name: "Buscar parceiro" })).toHaveValue(STORE);
    await waitFor(() => expect(partners.queries.at(-1)?.get("search")).toBe(STORE));
  });

  it("says, on a farm, that the expense of one talhão is launched apart (AC-1)", async () => {
    serveOrder(gloves());
    showOrder(ANA, aCompany({ kind: "farm" }));
    const dialog = await fromOrder();
    expect(dialog.getByRole("group", { name: BLOCK })).toHaveAccessibleDescription(
      hint("o item entra no estoque, ou a despesa é só de um talhão"),
    );
  });

  it("registers a missing supplier in another tab, with nothing of the order in the address", async () => {
    servePartners([]);
    serveOrder(gloves());
    showOrder(member([...PERMISSIONS, "partner:create"]));
    const dialog = await fromOrder();
    await userEvent.click(dialog.getByRole("combobox", { name: "Fornecedor" }));
    const link = await screen.findByRole("link", { name: /^Cadastrar .* \(abre em outra aba\)$/ });
    expect(link).toHaveAttribute("href", "/parceiros/novo?tipo=supplier");
    expect(link).toHaveAttribute("target", "_blank");
  });

  it("creates the purchase and its bill, and shows the order with its expense (AC-2)", async () => {
    const world = serveOrder(gloves());
    showOrder();
    const dialog = await fromOrder();
    expect(dialog.getByText(AS_TODAY)).toHaveAttribute("role", "status");
    await fill(dialog);
    expect(dialog.getByText(withBill("R$ 410,00"))).toBeInTheDocument();
    await mark(dialog);

    expect(await screen.findByText(/^Despesa lançada: R\$ 410,00/)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver a conta a pagar" })).toBeInTheDocument();
    expect(screen.queryByText("Falta lançar")).not.toBeInTheDocument();
    expect(world.buys).toEqual([{ quote_id: "quote-a", bought_by: "Ana", version: 3 }]);
    expect(world.bills).toEqual([BILL]);
    expect(world.keys[0]).toMatch(/^[0-9a-f-]{36}$/);
    expect(vi.mocked(notify.success).mock.calls).toEqual([["Compra marcada e conta criada."]]);
    expect(notify.error).not.toHaveBeenCalled();
  });

  it("waits on the page for a slow finance, instead of saying that the expense is missing (AC-2)", async () => {
    hurryTheRereads();
    const world = serveOrder(gloves(), { bill: () => HttpResponse.json({ data: aTitle() }) });
    showOrder();
    const dialog = await fromOrder();
    await fill(dialog);
    await mark(dialog);
    expect(await screen.findByText("Estamos atualizando o pedido.")).toBeInTheDocument();
    expect(notify.success).toHaveBeenCalledWith("Compra marcada e conta criada.");
    await waitFor(() => expect(screen.queryByText("Falta lançar")).not.toBeInTheDocument());

    world.order = launched(world.order);
    expect(await screen.findByText("Despesa lançada: R$ 410,00.")).toHaveAttribute("role", "status");
    expect(screen.queryByText("Estamos atualizando o pedido.")).not.toBeInTheDocument();
    expect(world.bills).toHaveLength(1);
  });

  it("uses the approved value (AC-2)", async () => {
    serveSettings(true);
    const world = serveOrder(APPROVED);
    showOrder();
    const dialog = await fromApproved();
    await fill(dialog);
    expect(dialog.getByText(withBill("R$ 445,00"))).toBeInTheDocument();
    await mark(dialog);
    await waitFor(() => expect(world.bills).toEqual([{ ...BILL, installments: [{ due_on: "2026-11-10", amount: 44_500 }] }]));
  });

  it("is today's purchase with the three empty (AC-3)", async () => {
    const world = serveOrder(gloves());
    showOrder();
    await mark(await fromOrder());
    expect(await screen.findByRole("heading", { name: "Falta lançar" })).toBeInTheDocument();
    expect(world.buys).toEqual([{ quote_id: "quote-a", bought_by: "Ana", version: 3 }]);
    expect(world.bills).toEqual([]);
    expect(vi.mocked(notify.success).mock.calls).toEqual([["Compra marcada."]]);
  });

  it.each<[string, Filling, string[]]>([
    ["only the supplier", { category: false, due: "" }, ["Categoria", "Vencimento"]],
    ["the supplier and the category", { due: "" }, ["Vencimento"]],
    ["only the due date", { supplier: false, category: false }, ["Fornecedor", "Categoria"]],
  ])("asks for the rest and saves nothing with %s (AC-4)", async (_name, filling, missing) => {
    const world = serveOrder(gloves());
    showOrder();
    const dialog = await fromOrder();
    await fill(dialog, filling);
    expect(dialog.getByText(AS_TODAY)).toBeInTheDocument();
    await mark(dialog);
    expect(await dialog.findAllByText(FILL_IN)).toHaveLength(missing.length);
    for (const name of missing) expect(dialog.getByLabelText(name)).toHaveAccessibleDescription(FILL_IN);
    await waitFor(() => expect(dialog.getByLabelText(missing[0])).toHaveFocus());
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
    expect([world.buys, world.bills]).toEqual([[], []]);
  });

  it("refuses a due date that doesn't exist, the purchase included (AC-4)", async () => {
    const world = serveOrder(gloves());
    showOrder();
    const dialog = await fromOrder();
    await fill(dialog, { due: "31022027" });
    expect(dialog.getByText(AS_TODAY)).toBeInTheDocument();
    await mark(dialog);
    expect(await dialog.findByText("Data inválida. Use dd/mm/aaaa.")).toBeInTheDocument();
    expect([world.buys, world.bills]).toEqual([[], []]);
  });

  it("empties the three together, a chosen category included, and buys as today", async () => {
    const world = serveOrder(gloves());
    showOrder();
    const dialog = await fromOrder();
    await fill(dialog, { supplier: false, due: "" });
    await mark(dialog);
    expect(await dialog.findAllByText(FILL_IN)).toHaveLength(2);
    await userEvent.click(dialog.getByRole("button", { name: CLEAR }));
    expect(dialog.queryByText(FILL_IN)).not.toBeInTheDocument();
    expect(dialog.getByRole("combobox", { name: "Fornecedor" })).toHaveFocus();
    expect(dialog.getByRole("combobox", { name: "Categoria" })).toHaveTextContent("Escolha a categoria");
    expect(dialog.queryByRole("button", { name: CLEAR })).not.toBeInTheDocument();
    await mark(dialog);
    await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Compra marcada."));
    expect(world.bills).toEqual([]);
  });

  it("stops asking for the others when the only one filled is emptied by hand", async () => {
    serveOrder(gloves());
    showOrder();
    const dialog = await fromOrder();
    await fill(dialog, { supplier: false, category: false });
    await mark(dialog);
    expect(await dialog.findAllByText(FILL_IN)).toHaveLength(2);
    await userEvent.clear(dialog.getByRole("textbox", { name: "Vencimento" }));
    await waitFor(() => expect(dialog.queryByText(FILL_IN)).not.toBeInTheDocument());
  });

  it.each(["title:create", "partner:read", "category:read"])("is today's window without %s (AC-5)", async (permission) => {
    const world = serveOrder(gloves());
    showOrder(member(PERMISSIONS.filter((each) => each !== permission)));
    const dialog = await fromOrder();
    expect(dialog.queryByRole("group", { name: BLOCK })).not.toBeInTheDocument();
    expect(dialog.getByText(AS_TODAY)).not.toHaveAttribute("role");
    await mark(dialog);
    await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Compra marcada."));
    expect(world.bills).toEqual([]);
  });

  it("is today's window, in a task, for who can't read the orders (AC-5)", async () => {
    serveTask(aTask({ id: "task-1", title: "Comprar luvas", status: "in_progress", caller_is_responsible: true }));
    serveOrder(OF_A_TASK);
    const membership = member(PERMISSIONS.filter((each) => each !== "purchase_request:read"));
    renderPage(<TaskRouteView id="task-1" />, { membership });
    const dialog = await fromTask();
    expect(dialog.queryByRole("group", { name: BLOCK })).not.toBeInTheDocument();
  });

  it.each([
    ["a closed month", 422, "period_closed", "O mês 11/2026 está fechado no financeiro. Para fazer esta alteração, o dono precisa reabrir o mês."],
    ["a category of the payroll", 422, "invalid", "Uma conta da folha de pagamento não pode ser a despesa de um pedido de compra."],
    [
      "an equal bill",
      409,
      "possible_duplicate_title",
      "Já existe uma conta igual a esta: mesmo parceiro, mesmo valor e mesmo vencimento. Confira antes de salvar.",
    ],
    ["no permission any more", 403, "forbidden", "Você não tem permissão para esta ação."],
  ])("keeps the purchase when the bill is refused: %s (AC-6)", async (_name, status, code, message) => {
    const world = serveOrder(gloves(), { bill: () => refuse(status, code, message) });
    showOrder();
    const dialog = await fromOrder();
    await fill(dialog);
    await mark(dialog);
    expect(await screen.findByRole("heading", { name: "Falta lançar" })).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(world.order.status).toBe("bought");
    expect(world.bills).toHaveLength(1);
    expect(notify.success).not.toHaveBeenCalled();
    expect(vi.mocked(notify.error).mock.calls).toEqual([[`A compra foi marcada, mas a conta não foi criada: ${message}`, LAUNCH]]);

    vi.mocked(notify.error).mock.calls[0][1]?.action?.onClick();
    expect(router.push).toHaveBeenCalledWith("/financeiro/contas-a-pagar/nova?pedido=request-12");
  });

  it("rereads the order before saying that the bill is missing: it was saved, and only the answer fell (AC-6)", async () => {
    const world = serveOrder(gloves(), { bill: "saves and is lost" });
    showOrder();
    const dialog = await fromOrder();
    await fill(dialog);
    await mark(dialog);
    await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Compra marcada e conta criada."));
    expect(await screen.findByText(/^Despesa lançada: R\$ 410,00/)).toBeInTheDocument();
    expect(world.bills).toHaveLength(1);
    expect(notify.error).not.toHaveBeenCalled();
  });

  it.each([
    ["the bill is missing when the order, reread, has none", true, `A compra foi marcada, mas a conta não foi criada: ${OFFLINE}`],
    ["it doesn't know when the order can't be read", false, UNKNOWN],
  ])("says that %s (AC-6)", async (_name, readable, message) => {
    hurryTheRereads();
    const world = serveOrder(gloves(), { bill: "is lost" });
    showOrder();
    const dialog = await fromOrder();
    await fill(dialog);
    world.readable = readable;
    await mark(dialog);
    await waitFor(() => expect(notify.error).toHaveBeenCalledWith(message, LAUNCH));
    expect(world.bills).toHaveLength(1);
    expect(notify.success).not.toHaveBeenCalled();
  });

  it("gives up a reread that hangs, instead of holding the window (AC-6)", async () => {
    hurryTheRereads();
    const limit = vi.spyOn(AbortSignal, "timeout").mockImplementation(() => AbortSignal.abort());
    const world = serveOrder(gloves(), { bill: "is lost" });
    showOrder();
    const dialog = await fromOrder();
    await fill(dialog);
    world.hangs = true;
    await mark(dialog);
    await waitFor(() => expect(notify.error).toHaveBeenCalledWith(UNKNOWN, LAUNCH));
    expect(limit).toHaveBeenCalledWith(3_000);
  });

  it("makes one purchase and one bill when pressed twice (AC-7)", async () => {
    const world = serveOrder(gloves());
    showOrder();
    const dialog = await fromOrder();
    await fill(dialog);
    await userEvent.dblClick(dialog.getByRole("button", { name: "Marcar compra" }));
    expect(await screen.findByText(/^Despesa lançada: R\$ 410,00/)).toBeInTheDocument();
    expect(world.buys).toHaveLength(1);
    expect(world.bills).toEqual([BILL]);
  });

  it("goes on to the bill when the purchase was saved and only its answer fell (AC-7)", async () => {
    const world = serveOrder(gloves(), { buy: "saves and is lost" });
    showOrder();
    const dialog = await fromOrder();
    await fill(dialog);
    await mark(dialog);
    await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Compra marcada e conta criada."));
    expect(world.buys).toHaveLength(1);
    expect(world.bills).toEqual([BILL]);
  });

  it("makes one purchase and one bill when sent again after the connection came back (AC-7)", async () => {
    const world = serveOrder(gloves(), { buy: "saves and is lost" });
    showOrder();
    const dialog = await fromOrder();
    await fill(dialog);
    world.readable = false;
    await mark(dialog);
    await waitFor(() => expect(notify.error).toHaveBeenCalledWith(OFFLINE));
    expect(world.bills).toEqual([]);

    world.readable = true;
    await mark(dialog);
    await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Compra marcada e conta criada."));
    expect(world.order.version).toBe(4);
    expect(world.bills).toEqual([BILL]);
  });

  it("creates no bill for the purchase of another person, in another store", async () => {
    const world = serveOrder(gloves());
    showOrder();
    const dialog = await fromOrder();
    await fill(dialog);
    world.order = bought(gloves(), { store_name: "Loja Dois", amount: 39_000, bought_by: "José" });
    await mark(dialog);
    expect(await dialog.findByText(ALREADY_BOUGHT)).toBeInTheDocument();
    expect(world.bills).toEqual([]);
    expect(notify.success).not.toHaveBeenCalled();
  });

  it.each(OTHER_PURCHASES)(
    "creates no bill from an old window (%s) when the same person bought meanwhile, with another %s",
    async (kind, _what, purchase, text) => {
      const [ui, order, open] = OLD_WINDOWS[kind];
      serveSettings(order === APPROVED);
      const world = serveOrder(order);
      renderPage(ui, { membership: ANA });
      const dialog = await open();
      await fill(dialog);
      world.order = bought({ ...order, choice: { ...aChoice({ reason: null }), ...purchase } });
      await mark(dialog);
      await waitFor(() => expect(notify.error).toHaveBeenCalledWith(another(text), LAUNCH));
      await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
      expect(world.bills).toEqual([]);
      expect(notify.success).not.toHaveBeenCalled();
    },
  );

  it("offers no launch when the other purchase already has its expense", async () => {
    const world = serveOrder(gloves());
    showOrder();
    const dialog = await fromOrder();
    await fill(dialog);
    world.order = launched(bought(gloves(), { quote_id: "quote-b", store_name: "Loja Dois", amount: 38_000 }));
    await mark(dialog);
    await waitFor(() => expect(notify.error).toHaveBeenCalledWith(another("Loja Dois, cotação de R$\u00a0380,00"), {}));
    expect(world.bills).toEqual([]);
  });

  it("sends no second bill when the order already has its expense, and says so", async () => {
    const info = vi.spyOn(notify, "info").mockImplementation(() => 1);
    const world = serveOrder(gloves());
    showOrder();
    const dialog = await fromOrder();
    await fill(dialog);
    world.order = launched(bought(gloves(), { quote_id: "quote-a" }));
    await mark(dialog);
    await waitFor(() =>
      expect(info).toHaveBeenCalledWith("Compra marcada. O pedido já tem despesa lançada, e nenhuma conta nova foi criada."),
    );
    expect(await screen.findByText(/^Despesa lançada: R\$ 410,00/)).toBeInTheDocument();
    expect(world.bills).toEqual([]);
    expect(notify.error).not.toHaveBeenCalled();
  });

  it("says so too when another person's expense got there between the purchase and its bill", async () => {
    const info = vi.spyOn(notify, "info").mockImplementation(() => 1);
    const world = serveOrder(gloves());
    server.use(
      mswHttp.post(`${API_URL}/titles`, () => {
        world.order = launched(world.order);
        return refuse(422, "purchase_request_has_expense", "O pedido 012/2026 já tem despesa lançada.");
      }),
    );
    showOrder();
    const dialog = await fromOrder();
    await fill(dialog);
    await mark(dialog);
    await waitFor(() =>
      expect(info).toHaveBeenCalledWith("Compra marcada. O pedido já tem despesa lançada, e nenhuma conta nova foi criada."),
    );
    expect(await screen.findByText(/^Despesa lançada: R\$ 410,00/)).toBeInTheDocument();
    expect(notify.error).not.toHaveBeenCalled();
  });

  it("waits on the page too while another person's expense isn't on the order yet", async () => {
    hurryTheRereads();
    const info = vi.spyOn(notify, "info").mockImplementation(() => 1);
    const world = serveOrder(gloves(), {
      bill: () => refuse(422, "purchase_request_has_expense", "O pedido 012/2026 já tem despesa lançada."),
    });
    showOrder();
    const dialog = await fromOrder();
    await fill(dialog);
    await mark(dialog);
    expect(await screen.findByText("Estamos atualizando o pedido.")).toBeInTheDocument();
    expect(info).toHaveBeenCalledWith("Compra marcada. O pedido já tem despesa lançada, e nenhuma conta nova foi criada.");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.queryByRole("link", { name: "Lançar despesa" })).not.toBeInTheDocument();

    world.order = launched(world.order);
    expect(await screen.findByText("Despesa lançada: R$ 410,00.")).toHaveAttribute("role", "status");
  });

  it.each(PLACES)("works the same from %s, rereading the lists after the bill (AC-9)", async (_name, ui, order, open, purchase) => {
    const world = serveOrder(order);
    renderPage(ui, { membership: ANA });
    const dialog = await open();
    await fill(dialog);
    expect(dialog.getByText(withBill("R$ 410,00"))).toBeInTheDocument();
    await mark(dialog);
    await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Compra marcada e conta criada."));
    expect(world.buys).toEqual([{ ...purchase, bought_by: "Ana", version: 3 }]);
    expect(world.bills).toEqual([BILL]);
    expect(world.log.slice(world.log.indexOf("buy"), world.log.indexOf("bill"))).toEqual(["buy"]);
  });

  it.each<[string, ReactElement, PurchaseRequest, string]>([
    ["choosing a store", <PurchaseRequestRouteView key="choose" id="request-12" />, gloves(), `Escolher ${STORE}`],
    ["choosing a store without a quote", <PurchaseRequestRouteView key="free" id="request-12" />, WITHOUT_QUOTES, "Escolher loja sem cotação"],
    ["sending to approval from a task", <TaskRouteView key="task" id="task-1" />, OF_A_TASK, "Enviar para aprovação"],
  ])("doesn't offer the bill when %s (AC-9)", async (_name, ui, order, button) => {
    serveSettings(true);
    serveOrder(order);
    renderPage(ui, { membership: ANA });
    await userEvent.click(await screen.findByRole("button", { name: button }));
    const dialog = within(await screen.findByRole("dialog"));
    expect(dialog.getByText(/^O pedido vai para a aprovação\./)).toBeInTheDocument();
    expect(dialog.queryByRole("group", { name: BLOCK })).not.toBeInTheDocument();
  });

  describe("of a stock product", () => {
    beforeEach(() => {
      serveFinanceSettings(someSettings({ input_receipts_active: true }));
      serveProducts([FERTILIZER]);
    });

    const expectTodaysWindow = async (dialog: Opened, world: ReturnType<typeof serveOrder>) => {
      expect(dialog.queryByRole("group", { name: STOCK_BLOCK })).not.toBeInTheDocument();
      expect(dialog.queryByRole("group", { name: BLOCK })).not.toBeInTheDocument();
      expect(dialog.queryByText("O insumo já chegou?")).not.toBeInTheDocument();
      expect(dialog.getByText(AS_TODAY)).not.toHaveAttribute("role");
      await mark(dialog);
      await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Compra marcada."));
      expect([world.bills, world.inputs]).toEqual([[], []]);
    };

    it("asks the quantity in the product's unit and whether it came, with nothing marked (AC-10)", async () => {
      serveOrder(ofStock(gloves()));
      showOrder(MARIA);
      const dialog = await fromOrder();
      const block = within(await dialog.findByRole("group", { name: STOCK_BLOCK }));
      expect(dialog.getByRole("group", { name: STOCK_BLOCK })).toHaveAccessibleDescription(/como um combustível posto direto em um carro/);
      const quantity = block.getByRole("textbox", { name: "Quantidade" });
      expect(quantity).toHaveValue("");
      expect(quantity).toHaveAccessibleDescription(
        /^O pedido foi de 2\.000\squilos\. Digite a quantidade na unidade do estoque: quilos\.$/,
      );
      expect(block.getByRole("group", { name: "O insumo já chegou?" })).toBeInTheDocument();
      for (const radio of block.getAllByRole("radio")) expect(radio).not.toBeChecked();
      expect(block.queryByRole("button", { name: STOCK_CLEAR })).not.toBeInTheDocument();
      expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
    });

    it.each([
      ["Já chegou", false, "O insumo entra no estoque com a data da compra."],
      ["Ainda não chegou", true, "O estoque só aumenta quando a chegada for registrada em “Receber”."],
    ])("registers the purchase of inputs with “%s” (AC-10)", async (arrival, awaits, effect) => {
      const world = serveOrder(ofStock(gloves()));
      showOrder(MARIA);
      const dialog = await fromOrder();
      await fillStock(dialog, arrival);
      expect(dialog.getByText(`${withBill("R$ 410,00")} ${effect}`)).toHaveAttribute("role", "status");
      await mark(dialog);
      expect(await screen.findByRole("link", { name: "Ver a compra de insumos" })).toBeInTheDocument();
      expect(world.buys).toEqual([{ quote_id: "quote-a", bought_by: "Ana", version: 3 }]);
      expect(world.inputs).toEqual([inputPurchase(awaits)]);
      expect(world.keys[0]).toMatch(/^[0-9a-f-]{36}$/);
      expect(world.bills).toEqual([]);
      expect(vi.mocked(notify.success).mock.calls).toEqual([["Compra marcada e compra de insumos registrada."]]);
    });

    it.each(PLACES)("works the same from %s (AC-10)", async (_name, ui, order, open) => {
      const world = serveOrder(ofStock(order));
      renderPage(ui, { membership: MARIA });
      const dialog = await open();
      await fillStock(dialog, "Ainda não chegou");
      await mark(dialog);
      await waitFor(() => expect(world.inputs).toEqual([inputPurchase(true)]));
    });

    it("is today's purchase with everything empty (AC-10)", async () => {
      const world = serveOrder(ofStock(gloves()));
      showOrder(MARIA);
      const dialog = await fromOrder();
      await dialog.findByRole("group", { name: STOCK_BLOCK });
      await mark(dialog);
      expect(await screen.findByRole("heading", { name: "Falta lançar" })).toBeInTheDocument();
      expect([world.bills, world.inputs]).toEqual([[], []]);
      expect(vi.mocked(notify.success).mock.calls).toEqual([["Compra marcada."]]);
    });

    it("asks for the rest and saves nothing with only the arrival, and empties all together", async () => {
      const world = serveOrder(ofStock(gloves()));
      showOrder(MARIA);
      const dialog = await fromOrder();
      await userEvent.click(await dialog.findByRole("radio", { name: "Já chegou" }));
      await mark(dialog);
      expect(await dialog.findAllByText(STOCK_FILL_IN)).toHaveLength(4);
      expect(world.buys).toEqual([]);
      await userEvent.click(dialog.getByRole("button", { name: STOCK_CLEAR }));
      expect(dialog.queryByText(STOCK_FILL_IN)).not.toBeInTheDocument();
      expect(dialog.getByRole("radio", { name: "Já chegou" })).not.toBeChecked();
      await mark(dialog);
      await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Compra marcada."));
      expect(world.inputs).toEqual([]);
    });

    it("refuses a quantity of zero, the purchase included", async () => {
      const world = serveOrder(ofStock(gloves()));
      showOrder(MARIA);
      const dialog = await fromOrder();
      await fillStock(dialog, "Já chegou", "0");
      await mark(dialog);
      expect(await dialog.findByText("A quantidade deve ser maior que zero.")).toBeInTheDocument();
      expect([world.buys, world.inputs]).toEqual([[], []]);
    });

    it("keeps the purchase when the purchase of inputs is refused, and offers its form (AC-10)", async () => {
      const message = "Ainda não é possível registrar uma compra que não chegou.";
      const world = serveOrder(ofStock(gloves()), { bill: () => refuse(422, "input_receipt_unavailable", message) });
      showOrder(MARIA);
      const dialog = await fromOrder();
      await fillStock(dialog, "Ainda não chegou");
      await mark(dialog);
      await waitFor(() =>
        expect(notify.error).toHaveBeenCalledWith(
          `A compra foi marcada, mas a compra de insumos não foi registrada: ${message}`,
          LAUNCH,
        ),
      );
      expect(world.order.status).toBe("bought");
      vi.mocked(notify.error).mock.calls[0][1]?.action?.onClick();
      expect(router.push).toHaveBeenCalledWith("/financeiro/compras-de-insumos/nova?pedido=request-12");
    });

    it("rereads the order when only the answer of the purchase of inputs fell, and sends no second one (AC-10)", async () => {
      const world = serveOrder(ofStock(gloves()), { bill: "saves and is lost" });
      showOrder(MARIA);
      const dialog = await fromOrder();
      await fillStock(dialog);
      await mark(dialog);
      await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Compra marcada e compra de insumos registrada."));
      expect(world.inputs).toHaveLength(1);
      expect(notify.error).not.toHaveBeenCalled();
    });

    it("registers nothing for the purchase of another store made meanwhile", async () => {
      const world = serveOrder(ofStock(gloves()));
      showOrder(MARIA);
      const dialog = await fromOrder();
      await fillStock(dialog);
      world.order = bought(ofStock(gloves()), { quote_id: "quote-a", store_name: "Loja Dois" });
      await mark(dialog);
      await waitFor(() =>
        expect(notify.error).toHaveBeenCalledWith(
          "A compra de insumos não foi registrada, porque a compra marcada no pedido é outra: Loja Dois, cotação de R$\u00a0410,00.",
          LAUNCH,
        ),
      );
      expect(world.inputs).toEqual([]);
    });

    it.each(["input_purchase:create", "partner:read", "category:read", "product:read"])(
      "is today's window without %s (AC-11)",
      async (permission) => {
        const world = serveOrder(ofStock(gloves()));
        showOrder(member(STOCK_PERMISSIONS.filter((each) => each !== permission)));
        await expectTodaysWindow(await fromOrder(), world);
      },
    );

    it("is today's window when the product can't be read", async () => {
      serveProducts([]);
      const world = serveOrder(ofStock(gloves()));
      showOrder(MARIA);
      const dialog = await fromOrder();
      await waitFor(() => expect(dialog.queryByText("Carregando…")).not.toBeInTheDocument());
      await expectTodaysWindow(dialog, world);
    });

    it("is today's window for grain, which no purchase of inputs accepts", async () => {
      serveProducts([{ ...FERTILIZER, category: "grain", subcategory: "soybean" }]);
      const world = serveOrder(ofStock(gloves()));
      const { queryClient } = showOrder(MARIA);
      const dialog = await fromOrder();
      await waitFor(() => expect(queryClient.getQueryData(productQueryOptions(FERTILIZER.id).queryKey)).toBeDefined());
      await waitFor(() => expect(dialog.queryByText("Carregando…")).not.toBeInTheDocument());
      await expectTodaysWindow(dialog, world);
    });

    it("shows no loading while the receiving is off, even with the product being read elsewhere", async () => {
      serveFinanceSettings(someSettings({ input_receipts_active: false }));
      server.use(
        mswHttp.get(`${API_URL}/products/${FERTILIZER.id}`, async () => {
          await delay("infinite");
        }),
      );
      const world = serveOrder(ofStock(gloves()));
      const { queryClient } = showOrder(MARIA);
      void queryClient.prefetchQuery(productQueryOptions(FERTILIZER.id));
      const dialog = await fromOrder();
      expect(dialog.queryByText("Carregando…")).not.toBeInTheDocument();
      await expectTodaysWindow(dialog, world);
    });

    it.each(PLACES)("is today's window from %s while the receiving is off", async (_name, ui, order, open) => {
      serveFinanceSettings(someSettings({ input_receipts_active: false }));
      const world = serveOrder(ofStock(order));
      renderPage(ui, { membership: MARIA });
      await expectTodaysWindow(await open(), world);
    });

    it("is today's window while the server doesn't tell about the receiving", async () => {
      serveFinanceSettings(someSettings());
      const world = serveOrder(ofStock(gloves()));
      showOrder(MARIA);
      await expectTodaysWindow(await fromOrder(), world);
    });

    it("keeps the bill of an order without a stock product as it was, with the receiving on", async () => {
      const world = serveOrder(gloves());
      showOrder(MARIA);
      const dialog = await fromOrder();
      expect(dialog.getByRole("group", { name: BLOCK })).toBeInTheDocument();
      expect(dialog.queryByText("O insumo já chegou?")).not.toBeInTheDocument();
      await fill(dialog);
      await mark(dialog);
      await waitFor(() => expect(world.bills).toEqual([BILL]));
      expect(world.inputs).toEqual([]);
    });
  });
});
