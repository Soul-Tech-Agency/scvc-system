import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { setActiveCompanyId } from "@/lib/active-company";
import type { components } from "@/lib/api/schema";
import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import {
  CARD_BILL_ID,
  CREDIT_CARD_ID,
  EXPENSE_ID,
  aCard,
  aCardBill,
  aCardBillLine,
  aCategory,
  aCreditCard,
  anAccount,
} from "../test/factories";
import { renderPage, serveAccounts, serveCards, serveCategories } from "../test/helpers";
import { CardBillPage } from "./card-bill-page";
import { CardBillsPage } from "./card-bills-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const offered = vi.hoisted(() => ({ value: true }));
vi.mock("../lib/credit-cards", () => ({
  get CREDIT_CARDS_OFFERED() {
    return offered.value;
  },
}));

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

type Schemas = components["schemas"];
type Sent = { path: string; body: unknown; key: string | null; company: string | null };

const ENTRY_ID = aCardBillLine().entry_id;
const NEXT_BILL = { bill_id: "01960000-0000-7000-8000-0000000000cb", installment: 1, amount: 4_500, due_on: "2026-12-05" };

let bill: Schemas["CardBillData"];
let lines: Schemas["CardBillLineData"][];
let carries: Schemas["CardBillCarryData"][];

const anEntry = (overrides: Partial<Schemas["CardEntryData"]> = {}): Schemas["CardEntryData"] => ({
  id: ENTRY_ID,
  card_id: CREDIT_CARD_ID,
  kind: "charge",
  occurred_on: "2026-10-10",
  amount: 4_500,
  shift: 0,
  bills: [NEXT_BILL],
  ...overrides,
});

function acceptWrites(refusal?: { status: 409 | 422; code: string; message: string }) {
  const sent: Sent[] = [];
  const record = async (request: Request) => {
    const text = await request.text();
    sent.push({
      path: `${request.method} ${new URL(request.url).pathname.replace(/^\/api/, "")}`,
      body: text ? JSON.parse(text) : null,
      key: request.headers.get("Idempotency-Key"),
      company: request.headers.get("X-Company-Id"),
    });
    if (!refusal || sent.length > 1) return null;
    return Response.json(errorBody(refusal.code, refusal.message), { status: refusal.status });
  };
  server.use(
    http.post("/cards/{id}/charges", async ({ request, response }) => {
      const refused = await record(request);
      return refused ? response.untyped(refused) : response(201).json({ data: anEntry() });
    }),
    http.post("/cards/{id}/refunds", async ({ request, response }) => {
      const refused = await record(request);
      return refused ? response.untyped(refused) : response(201).json({ data: anEntry({ kind: "credit" }) });
    }),
    http.post("/card-bills/{id}/carry", async ({ request, response }) => {
      const refused = await record(request);
      return refused ? response.untyped(refused) : response(201).json({ data: anEntry({ kind: "carry" }) });
    }),
    http.post("/card-entries/{id}/move", async ({ request, response }) => {
      const refused = await record(request);
      return refused ? response.untyped(refused) : response(200).json({ data: anEntry({ kind: "purchase" }) });
    }),
    http.delete("/card-entries/{id}", async ({ request, response }) => {
      const refused = await record(request);
      return refused ? response.untyped(refused) : response(204).empty();
    }),
  );
  return sent;
}

beforeEach(() => {
  offered.value = true;
  bill = aCardBill({ state: "closed" });
  lines = [aCardBillLine()];
  carries = [];
  serveAccounts([anAccount(), aCard()]);
  serveCards([aCreditCard()]);
  serveCategories([aCategory()]);
  server.use(
    http.get("/card-bills/{id}", ({ response }) =>
      response(200).json({ data: { bill, lines, lines_restricted: false, payments: [], carries } }),
    ),
    http.get("/cards/{id}/purchase-bills", ({ response }) =>
      response(200).json({
        data: {
          bills: [
            {
              installment: 1,
              month: "2026-10",
              closes_on: "2026-10-25",
              due_on: "2026-11-05",
              amount: 4_500,
              paid: true,
              open_amount: 4_500,
              closed: false,
            },
          ],
          refused: false,
          reopened: [],
        },
      }),
    ),
  );
});

async function chooseLineAction(line: string, action: string) {
  await userEvent.click((await screen.findAllByRole("button", { name: `Ações de ${line}` }))[0]);
  await userEvent.click(await screen.findByRole("menuitem", { name: action }));
}

async function menuOf(line: string) {
  await userEvent.click((await screen.findAllByRole("button", { name: `Ações de ${line}` }))[0]);
  const items = (await screen.findAllByRole("menuitem")).map((item) => item.textContent);
  await userEvent.keyboard("{Escape}");
  return items;
}

async function chooseCategory(dialog: HTMLElement) {
  await userEvent.click(within(dialog).getByRole("combobox", { name: "Categoria da despesa" }));
  await userEvent.click(await screen.findByRole("option", { name: aCategory().name }));
}

const press = (dialog: HTMLElement, name: string) =>
  userEvent.click(within(dialog).getByRole("button", { name }));

async function setDate(dialog: HTMLElement, name: string, date: string) {
  const field = within(dialog).getByRole("textbox", { name });
  await userEvent.clear(field);
  await userEvent.type(field, date);
}

describe("a long description in a line", () => {
  it("shows whole without a conta, and cut in the link to the conta", async () => {
    const charge = "a".repeat(300);
    lines = [
      aCardBillLine({ kind: "charge", description: charge }),
      aCardBillLine({ entry_id: EXPENSE_ID, description: "b".repeat(300), title_id: EXPENSE_ID }),
    ];
    renderPage(<CardBillPage id={CARD_BILL_ID} />);
    expect(await screen.findByText(charge)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: `${"b".repeat(200)}…` })).toBeInTheDocument();
  });
});

describe("adding a charge", () => {
  async function openCharge() {
    renderPage(<CardBillPage id={CARD_BILL_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Adicionar encargo" }));
    return screen.findByRole("dialog", { name: "Adicionar encargo" });
  }

  it("sends the kind as the description, with a key, in the page's company, and says the bill", async () => {
    act(() => setActiveCompanyId("company-1"));
    const success = vi.spyOn(notify, "success");
    const sent = acceptWrites();
    const dialog = await openCharge();
    await userEvent.click(within(dialog).getByRole("radio", { name: "Juros" }));
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Valor" }), "4500");
    await setDate(dialog, "Data do encargo", "10/10/2026");
    await chooseCategory(dialog);
    expect(await within(dialog).findByText("Entra na fatura que vence em 05/11/2026.")).toBeInTheDocument();
    expect(within(dialog).getByText(/^Esta fatura já foi paga\. O encargo vai deixar R\$\s45,00/)).toBeInTheDocument();
    await press(dialog, "Adicionar encargo");

    await waitFor(() => expect(success).toHaveBeenCalledWith("Encargo adicionado na fatura que vence em 05/12/2026."));
    expect(sent).toEqual([
      {
        path: expect.stringMatching(new RegExp(`^POST .*/cards/${CREDIT_CARD_ID}/charges$`)),
        body: { amount: 4_500, occurred_on: "2026-10-10", description: "Juros", category_id: EXPENSE_ID },
        key: expect.any(String),
        company: "company-1",
      },
    ]);
    await waitFor(() => expect(screen.getByRole("heading", { name: "O que está na fatura" })).toHaveFocus());
  });

  it("asks for the description of another charge", async () => {
    const sent = acceptWrites();
    const dialog = await openCharge();
    await userEvent.click(within(dialog).getByRole("radio", { name: "Outro" }));
    await press(dialog, "Adicionar encargo");
    await waitFor(() =>
      expect(within(dialog).getByRole("textbox", { name: "Descrição" })).toHaveAccessibleDescription(
        "Informe a descrição.",
      ),
    );
    expect(sent).toEqual([]);
  });
});

describe("recording a refund", () => {
  it("refunds the purchase of the line and shows the refusal on the amount", async () => {
    const message = "O reembolso passa do valor da compra.";
    const sent = acceptWrites({ status: 422, code: "card_refund_over_purchase", message });
    renderPage(<CardBillPage id={CARD_BILL_ID} />);
    await chooseLineAction("Energia", "Lançar reembolso");
    const dialog = await screen.findByRole("dialog", { name: "Lançar reembolso" });
    expect(within(dialog).getByText("Reembolso de Energia")).toBeInTheDocument();
    expect(within(dialog).queryByRole("combobox", { name: "Categoria da despesa" })).not.toBeInTheDocument();
    const amount = within(dialog).getByRole("textbox", { name: "Valor do reembolso" });
    await userEvent.type(amount, "10000");
    await setDate(dialog, "Data do reembolso", "28/10/2026");
    await press(dialog, "Lançar reembolso");
    await waitFor(() => expect(amount).toHaveAccessibleDescription(expect.stringContaining(message)));
    await press(dialog, "Lançar reembolso");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(sent[1].body).toEqual({ amount: 10_000, refunded_on: "2026-10-28", entry_id: ENTRY_ID });
    expect(sent[1].key).toBeTruthy();
  });

  it("asks for the category of a refund with no purchase, from the card's bills", async () => {
    server.use(
      http.get("/cards/{id}/bills", ({ response }) =>
        response(200).json({ data: [], meta: { page: 1, per_page: 20, total: 0 } }),
      ),
    );
    const sent = acceptWrites();
    renderPage(<CardBillsPage cardId={CREDIT_CARD_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Lançar reembolso" }));
    const dialog = await screen.findByRole("dialog", { name: "Lançar reembolso" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Valor do reembolso" }), "10000");
    await setDate(dialog, "Data do reembolso", "28/10/2026");
    await press(dialog, "Lançar reembolso");
    expect(await within(dialog).findByText("Escolha a categoria da despesa.")).toBeInTheDocument();
    await chooseCategory(dialog);
    await press(dialog, "Lançar reembolso");
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0].body).toEqual({ amount: 10_000, refunded_on: "2026-10-28", category_id: EXPENSE_ID });
  });
});

describe("moving an entry", () => {
  it("moves all the installments to the next bill, from where the entry is", async () => {
    lines = [aCardBillLine({ installments: 3, shift: -1 })];
    const success = vi.spyOn(notify, "success");
    const sent = acceptWrites();
    renderPage(<CardBillPage id={CARD_BILL_ID} />);
    expect((await screen.findAllByText("Movido uma fatura para trás"))[0]).toBeInTheDocument();
    expect(await menuOf("Energia")).toEqual(["Lançar reembolso", "Mover para a próxima fatura"]);
    await chooseLineAction("Energia", "Mover para a próxima fatura");
    const dialog = await screen.findByRole("alertdialog", { name: "Mover para a próxima fatura?" });
    expect(within(dialog).getByText(/As 3 parcelas mudam juntas, uma fatura cada\./)).toBeInTheDocument();
    await press(dialog, "Mover");
    await waitFor(() => expect(success).toHaveBeenCalledWith("Movido para a fatura que vence em 05/12/2026."));
    expect(sent[0].body).toEqual({ shift: 0 });
  });

  it("shows why a bill with a payment can't lose the entry", async () => {
    const message = "A fatura que vence em 05/11/2026 já tem pagamento. Estorne o pagamento da fatura antes.";
    acceptWrites({ status: 422, code: "card_bill_has_payment", message });
    renderPage(<CardBillPage id={CARD_BILL_ID} />);
    await chooseLineAction("Energia", "Mover para a fatura anterior");
    const dialog = await screen.findByRole("alertdialog");
    await press(dialog, "Mover");
    expect(await within(dialog).findByText(message)).toBeInTheDocument();
  });
});

describe("reversing an entry", () => {
  it("offers each kind only what it can do", async () => {
    lines = [
      aCardBillLine(),
      aCardBillLine({ entry_id: "manual", description: "Peça", settlement_id: null }),
      aCardBillLine({
        entry_id: "received",
        kind: "credit",
        description: "Venda",
        amount: -5_000,
        settlement_id: "01960000-0000-7000-8000-0000000000f1",
        title_id: "01960000-0000-7000-8000-0000000000f2",
      }),
      aCardBillLine({ entry_id: "charge", kind: "charge", description: "Juros" }),
      aCardBillLine({ entry_id: "credit", kind: "credit", description: "Reembolso: Energia", amount: -4_500 }),
      aCardBillLine({ entry_id: "carry", kind: "carry", description: "Saldo da fatura", occurred_on: null }),
      aCardBillLine({ entry_id: "opening", kind: "opening", description: "Já devido", occurred_on: null }),
      aCardBillLine({ entry_id: "gone", kind: "charge", description: "IOF", reversed: true }),
    ];
    renderPage(<CardBillPage id={CARD_BILL_ID} />);
    const moves = ["Mover para a próxima fatura", "Mover para a fatura anterior"];
    expect(await menuOf("Energia")).toEqual(["Lançar reembolso", ...moves]);
    expect(await menuOf("Peça")).toEqual(["Lançar reembolso", ...moves, "Estornar"]);
    expect(await menuOf("Venda")).toEqual(moves);
    expect(screen.getAllByRole("link", { name: "Venda" })[0]).toHaveAttribute(
      "href",
      "/financeiro/contas-a-receber/01960000-0000-7000-8000-0000000000f2",
    );
    expect(await menuOf("Juros")).toEqual(["Lançar reembolso", ...moves, "Estornar"]);
    expect(await menuOf("Reembolso: Energia")).toEqual([...moves, "Estornar"]);
    expect(await menuOf("Saldo da fatura")).toEqual(["Estornar"]);
    expect(screen.queryByRole("button", { name: "Ações de Já devido" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Ações de IOF" })).not.toBeInTheDocument();
  });

  it("reverses a charge", async () => {
    lines = [aCardBillLine({ kind: "charge", description: "Juros" })];
    const success = vi.spyOn(notify, "success");
    const sent = acceptWrites();
    renderPage(<CardBillPage id={CARD_BILL_ID} />);
    await chooseLineAction("Juros", "Estornar");
    const dialog = await screen.findByRole("alertdialog", { name: "Estornar Juros?" });
    expect(within(dialog).getByText(/O valor sai da fatura e a despesa é desfeita\./)).toBeInTheDocument();
    await press(dialog, "Estornar");
    await waitFor(() => expect(success).toHaveBeenCalledWith("Lançamento estornado."));
    expect(sent[0].path).toMatch(new RegExp(`^DELETE .*/card-entries/${ENTRY_ID}$`));
  });
});

describe("carrying the rest of a bill", () => {
  it("takes what is open in equal parts and starts again after a conflict", async () => {
    const message = "O valor em aberto desta fatura mudou. Confira e tente de novo.";
    const sent = acceptWrites({ status: 409, code: "conflict", message });
    renderPage(<CardBillPage id={CARD_BILL_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Levar para a próxima fatura" }));
    const dialog = await screen.findByRole("dialog", { name: "Levar para a próxima fatura" });
    const parts = within(dialog).getByRole("textbox", { name: "Em quantas partes" });
    expect(parts).toHaveValue("1");
    await userEvent.clear(parts);
    await userEvent.type(parts, "3");
    await press(dialog, "Levar");
    expect(await within(dialog).findByText(message)).toBeInTheDocument();
    bill = aCardBill({ state: "closed", open_amount: 60_000 });
    await press(dialog, "Atualizar");
    expect(await within(dialog).findByText(/^Falta pagar R\$\s600,00\./)).toBeInTheDocument();
    await press(dialog, "Levar");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(sent.map((each) => each.body)).toEqual([
      { parts: 3, expected_open_amount: 100_000 },
      { parts: 3, expected_open_amount: 60_000 },
    ]);
  });

  it("says where the rest went and undoes it", async () => {
    bill = aCardBill({ state: "closed", open_amount: 0, taken: 60_000 });
    carries = [{ entry_id: ENTRY_ID, amount: 60_000, parts: 1, first_due_on: "2026-12-05", reversed: false }];
    const sent = acceptWrites();
    renderPage(<CardBillPage id={CARD_BILL_ID} />);
    expect(await screen.findByText(/^R\$\s600,00 levados para a fatura de 05\/12\/2026$/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Levar para a próxima fatura" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: /^Estornar R\$\s600,00 levados/ }));
    const dialog = await screen.findByRole("alertdialog");
    await press(dialog, "Estornar");
    await waitFor(() => expect(sent).toHaveLength(1));
  });

  it("is not offered on an open bill", async () => {
    bill = aCardBill();
    renderPage(<CardBillPage id={CARD_BILL_ID} />);
    expect(await screen.findByRole("button", { name: "Pagar fatura" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Levar para a próxima fatura" })).not.toBeInTheDocument();
  });
});

describe("a payroll line", () => {
  const permissions = ["title:read", "account:read", "transaction:create", "transaction:delete", "settlement:update"];
  const moves = ["Mover para a próxima fatura", "Mover para a fatura anterior"];

  const hidden = { description: "Pagamento de pessoal", payroll: true, title_id: null, settlement_id: null };

  it("offers everything with payroll:read", async () => {
    lines = [aCardBillLine(hidden)];
    renderPage(<CardBillPage id={CARD_BILL_ID} />, { membership: restrictedTo(...permissions, "payroll:read") });
    expect(await menuOf("Pagamento de pessoal")).toEqual(["Lançar reembolso", ...moves, "Estornar"]);
  });

  it("has no link and no menu without payroll:read, whatever the API leaves out", async () => {
    lines = [aCardBillLine(hidden), aCardBillLine({ entry_id: EXPENSE_ID, description: "Peças", settlement_id: null })];
    renderPage(<CardBillPage id={CARD_BILL_ID} />, { membership: restrictedTo(...permissions) });
    expect((await screen.findAllByRole("button", { name: "Ações de Peças" })).length).toBeGreaterThan(0);
    expect(screen.getAllByText("Pagamento de pessoal").length).toBeGreaterThan(0);
    expect(screen.queryByRole("link", { name: "Pagamento de pessoal" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Ações de Pagamento de pessoal" })).not.toBeInTheDocument();
  });
});

describe("a card removed that the member can't read", () => {
  it.each([
    ["Adicionar encargo", "Valor"],
    ["Lançar reembolso", "Valor do reembolso"],
  ])("shows the API's refusal in %s", async (action, amount) => {
    const message = "O cartão desta fatura foi removido. Nada mais muda nela.";
    acceptWrites({ status: 422, code: "card_removed", message });
    renderPage(<CardBillPage id={CARD_BILL_ID} />, {
      membership: restrictedTo("title:read", "transaction:create", "category:read"),
    });
    await userEvent.click(await screen.findByRole("button", { name: action }));
    const dialog = await screen.findByRole("dialog", { name: action });
    if (action === "Adicionar encargo") await userEvent.click(within(dialog).getByRole("radio", { name: "IOF" }));
    await userEvent.type(within(dialog).getByRole("textbox", { name: amount }), "4500");
    await chooseCategory(dialog);
    await press(dialog, action);
    expect(await within(dialog).findByText(message)).toBeInTheDocument();
  });
});

describe("who can change a bill", () => {
  const expectNothing = async () => {
    expect((await screen.findAllByText("Energia"))[0]).toBeInTheDocument();
    for (const name of [/Adicionar encargo/, /Lançar reembolso/, /Levar para/, /^Ações de/]) {
      expect(screen.queryByRole("button", { name })).not.toBeInTheDocument();
    }
  };

  it("offers nothing to who only reads", async () => {
    renderPage(<CardBillPage id={CARD_BILL_ID} />, { membership: restrictedTo("title:read") });
    await expectNothing();
  });

  it("offers nothing while credit cards are not offered", async () => {
    offered.value = false;
    renderPage(<CardBillPage id={CARD_BILL_ID} />);
    await expectNothing();
  });

  it("offers nothing on a removed card", async () => {
    serveCards([]);
    renderPage(<CardBillPage id={CARD_BILL_ID} />);
    expect((await screen.findAllByText("Energia"))[0]).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("button", { name: "Adicionar encargo" })).not.toBeInTheDocument());
    await expectNothing();
  });
});
