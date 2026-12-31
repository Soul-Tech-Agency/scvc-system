import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { components } from "@/lib/api/schema";
import { todayInBrasilia } from "@/lib/period";
import { aPartner, errorBody } from "@/test/factories";
import { aDocument, documentsOf, serveDocuments } from "@/test/finance-documents/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { canOfferNotCharged } from "../api/not-charged";
import { paidByOtherSchema } from "../schemas/paid-by-other-schema";
import { SETTLEMENT_ID, TITLE_ID, aSettlement, aTitle, anAccount, anInstallment } from "../test/factories";
import { anEmployeePayment, serveEmployeePayment } from "../test/employee-payments";
import { giveReason, renderPage, serveAccounts, serveCards, serveCategories, servePartners, serveTitle, servePayables } from "../test/helpers";
import { AccountsPage } from "./accounts-page";
import { TitlePage } from "./title-page";
import { TitlesPage } from "./titles-page";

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
type Sent = { path: string; body: unknown; key: string | null };

const LABEL_ID = "01960000-0000-7000-8000-0000000000e1";
const PERSON_ID = "01960000-0000-7000-8000-0000000000e2";
const ACTION = "Pago por outra pessoa";
const reimbursement = { partner_id: PERSON_ID, partner_name: "Pessoa Exemplo", paid_on: "2026-01-10" };

const aLabel = (overrides: Partial<Schemas["CardLabelData"]> = {}): Schemas["CardLabelData"] => ({
  id: LABEL_ID,
  name: "Cartão Exemplo",
  version: 1,
  created_at: "2026-01-01T12:00:00Z",
  ...overrides,
});

let title: ReturnType<typeof aTitle>;
let labels: Schemas["CardLabelData"][];

function acceptWrites(refusal?: { path: string; status: 409 | 422; code: string; message: string }) {
  const sent: Sent[] = [];
  const record = async (request: Request) => {
    const text = await request.text();
    const path = `${request.method} ${new URL(request.url).pathname.replace(/^\/api/, "")}`;
    sent.push({ path, body: text ? JSON.parse(text) : null, key: request.headers.get("Idempotency-Key") });
    if (refusal?.path !== path) return null;
    const { status, code, message } = refusal;
    refusal = undefined;
    return Response.json(errorBody(code, message), { status });
  };
  server.use(
    http.post("/card-labels", async ({ request, response }) => {
      const refused = await record(request);
      if (refused) return response.untyped(refused);
      labels = [aLabel({ name: "Cartão Novo" })];
      return response(201).json({ data: labels[0] });
    }),
    http.patch("/card-labels/{id}", async ({ request, response }) => {
      const refused = await record(request);
      return refused ? response.untyped(refused) : response(200).json({ data: aLabel() });
    }),
    http.delete("/card-labels/{id}", async ({ request, response }) => {
      const refused = await record(request);
      return refused ? response.untyped(refused) : response(204).empty();
    }),
    http.post("/titles/{id}/paid-by-other", async ({ request, response }) => {
      const refused = await record(request);
      if (refused) return response.untyped(refused);
      return response(201).json({
        data: {
          id: SETTLEMENT_ID,
          title_id: TITLE_ID,
          installment_number: 1,
          paid_on: "2026-01-10",
          reimburse: false,
          label_id: LABEL_ID,
          partner_id: null,
          amount: 9_000,
        },
      });
    }),
    http.delete("/titles/{id}/paid-by-other/{number}", async ({ request, response }) => {
      const refused = await record(request);
      return refused ? response.untyped(refused) : response(204).empty();
    }),
  );
  return sent;
}

beforeEach(() => {
  offered.value = true;
  title = aTitle({ partner_name: "Loja Exemplo" });
  labels = [aLabel()];
  serveTitle(() => ({ ...title, partner_payment_account: null }));
  servePartners([aPartner({ id: PERSON_ID, name: "Pessoa Exemplo" })]);
  serveAccounts([anAccount()]);
  serveCards([]);
  serveCategories([]);
  server.use(
    http.get("/card-labels", ({ response }) =>
      response(200).json({ data: labels, meta: { page: 1, per_page: 100, total: labels.length } }),
    ),
  );
});

async function openMenu() {
  await userEvent.click(await screen.findByRole("button", { name: /Mais ações/ }));
  return screen.findByRole("menu");
}

async function openDialog() {
  await userEvent.click(within(await openMenu()).getByRole("menuitem", { name: ACTION }));
  return screen.findByRole("dialog", { name: ACTION });
}

const save = (dialog: HTMLElement) => userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));

describe("a bill someone else paid", () => {
  it("asks if the company will pay the money back, with no answer chosen", async () => {
    const sent = acceptWrites();
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const dialog = await openDialog();
    const question = within(dialog).getByRole("group", { name: /A companhia vai devolver este dinheiro\?/ });
    for (const option of within(question).getAllByRole("radio")) expect(option).not.toBeChecked();
    expect(within(dialog).getByText("A conta fica paga e a companhia não deve a ninguém.")).toBeInTheDocument();
    expect(within(dialog).getByText("A conta continua em aberto, agora para essa pessoa.")).toBeInTheDocument();
    await save(dialog);
    expect(await within(dialog).findByText("Responda se a companhia vai devolver este dinheiro.")).toBeInTheDocument();
    expect(sent).toEqual([]);
  });

  it("pays the installment under a label that says it is only for money not paid back", async () => {
    const sent = acceptWrites();
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const dialog = await openDialog();
    await userEvent.click(within(dialog).getByRole("radio", { name: "Não" }));
    expect(
      within(dialog).getByText(
        "Só um rótulo, para gastos que a companhia não vai devolver: não gera fatura nem dívida.",
      ),
    ).toBeInTheDocument();
    await save(dialog);
    expect(await within(dialog).findByText("Escolha o cartão de outra pessoa.")).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Cartão de outra pessoa" }));
    await userEvent.click(await screen.findByRole("option", { name: "Cartão Exemplo" }));
    await save(dialog);
    await waitFor(() => expect(dialog).not.toBeInTheDocument());
    expect(sent).toHaveLength(1);
    expect(sent[0].key).toBeTruthy();
    expect(sent[0].body).toEqual({
      version: 3,
      installment_number: 1,
      paid_on: todayInBrasilia(),
      reimburse: false,
      label_id: LABEL_ID,
    });
  });

  it("keeps the bill open for the person when the money will be paid back", async () => {
    const sent = acceptWrites();
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const dialog = await openDialog();
    await userEvent.click(within(dialog).getByRole("radio", { name: "Sim, reembolsar" }));
    expect(within(dialog).queryByRole("combobox", { name: "Cartão de outra pessoa" })).not.toBeInTheDocument();
    await save(dialog);
    expect(await within(dialog).findByText("Informe quem pagou.")).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Quem pagou" }));
    await userEvent.click(await screen.findByRole("option", { name: /Pessoa Exemplo/ }));
    await save(dialog);
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0].body).toEqual({
      version: 3,
      installment_number: 1,
      paid_on: todayInBrasilia(),
      reimburse: true,
      partner_id: PERSON_ID,
    });
  });

  it("sends the same body when it is sent again", async () => {
    const sent = acceptWrites();
    let saved = "";
    server.use(
      http.post("/titles/{id}/paid-by-other", async ({ request, response }) => {
        const text = await request.text();
        sent.push({ path: "paid", body: JSON.parse(text), key: request.headers.get("Idempotency-Key") });
        if (saved === "") {
          saved = text;
          title = { ...title, version: 4 };
          return HttpResponse.error();
        }
        return response.untyped(
          text === saved
            ? Response.json({ data: { id: SETTLEMENT_ID } }, { status: 200 })
            : Response.json(errorBody("idempotency_key_reused", "O registro anterior já foi salvo."), { status: 422 }),
        );
      }),
    );
    const { queryClient } = renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const dialog = await openDialog();
    await userEvent.click(within(dialog).getByRole("radio", { name: "Não" }));
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Cartão de outra pessoa" }));
    await userEvent.click(await screen.findByRole("option", { name: "Cartão Exemplo" }));
    await save(dialog);
    await within(dialog).findByText(/Não recebemos a resposta do servidor/);
    await act(() => queryClient.invalidateQueries());
    await save(dialog);
    await waitFor(() => expect(dialog).not.toBeInTheDocument());
    expect(sent).toHaveLength(2);
    expect(sent[1]).toEqual(sent[0]);
  });

  it("keeps the version the form was opened with, until Atualizar", async () => {
    const path = `POST /titles/${TITLE_ID}/paid-by-other`;
    const sent = acceptWrites({ path, status: 409, code: "conflict", message: "A conta mudou." });
    const { queryClient } = renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const dialog = await openDialog();
    await userEvent.click(within(dialog).getByRole("radio", { name: "Não" }));
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Cartão de outra pessoa" }));
    await userEvent.click(await screen.findByRole("option", { name: "Cartão Exemplo" }));
    title = { ...title, version: 4 };
    await act(() => queryClient.invalidateQueries());
    await save(dialog);
    await userEvent.click(await within(dialog).findByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(within(dialog).queryByRole("button", { name: "Atualizar" })).not.toBeInTheDocument());
    await save(dialog);
    await waitFor(() => expect(dialog).not.toBeInTheDocument());
    expect(sent.map((each) => each.body)).toEqual([
      expect.objectContaining({ version: 3 }),
      expect.objectContaining({ version: 4 }),
    ]);
  });

  it("closes on Atualizar when no installment can be marked any more", async () => {
    const path = `POST /titles/${TITLE_ID}/paid-by-other`;
    acceptWrites({ path, status: 409, code: "conflict", message: "A conta mudou." });
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const dialog = await openDialog();
    await userEvent.click(within(dialog).getByRole("radio", { name: "Não" }));
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Cartão de outra pessoa" }));
    await userEvent.click(await screen.findByRole("option", { name: "Cartão Exemplo" }));
    await save(dialog);
    title = { ...title, version: 4, installments: [anInstallment({ open: 0, status: "settled" })] };
    await userEvent.click(await within(dialog).findByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(dialog).not.toBeInTheDocument());
  });

  it("limits the name of a new label only under the answer no", () => {
    const schema = paidByOtherSchema("2026-01-10");
    const values = { installment: "1", paidOn: "2026-01-10", label: null, newLabel: "a".repeat(201), person: PERSON_ID };
    expect(schema.safeParse({ ...values, answer: "yes" }).success).toBe(true);
    const refused = schema.safeParse({ ...values, answer: "no" });
    expect(refused.error?.issues.map((issue) => [issue.path[0], issue.message])).toEqual([
      ["newLabel", "Use até 200 caracteres."],
    ]);
  });

  it("registers a new label once, also when the payment is refused after it", async () => {
    const path = `POST /titles/${TITLE_ID}/paid-by-other`;
    const sent = acceptWrites({ path, status: 422, code: "period_closed", message: "O mês está fechado." });
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const dialog = await openDialog();
    await userEvent.click(within(dialog).getByRole("radio", { name: "Não" }));
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Cartão de outra pessoa" }));
    await userEvent.click(await screen.findByRole("option", { name: "Novo cartão de outra pessoa" }));
    await userEvent.type(await within(dialog).findByRole("textbox", { name: "Nome do novo cartão" }), "Cartão Novo");
    await save(dialog);
    expect(await within(dialog).findByText("O mês está fechado.")).toBeInTheDocument();
    expect(await within(dialog).findByRole("combobox", { name: "Cartão de outra pessoa" })).toHaveTextContent("Cartão Novo");
    await save(dialog);
    await waitFor(() => expect(dialog).not.toBeInTheDocument());
    expect(sent.map((each) => each.path)).toEqual(["POST /card-labels", path, path]);
    expect(sent[0].body).toEqual({ name: "Cartão Novo" });
  });

  it("shows a refused label name on its field", async () => {
    const message = "Já existe um cartão de outra pessoa com este nome nesta companhia.";
    const sent = acceptWrites({ path: "POST /card-labels", status: 409, code: "card_label_name_in_use", message });
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const dialog = await openDialog();
    await userEvent.click(within(dialog).getByRole("radio", { name: "Não" }));
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Cartão de outra pessoa" }));
    await userEvent.click(await screen.findByRole("option", { name: "Novo cartão de outra pessoa" }));
    const name = await within(dialog).findByRole("textbox", { name: "Nome do novo cartão" });
    await userEvent.type(name, "Cartão Exemplo");
    await save(dialog);
    await waitFor(() => expect(name).toHaveAccessibleDescription(message));
    expect(sent).toHaveLength(1);
  });

  it("takes only the answer no for a payroll bill", async () => {
    title = aTitle({ origin: "employee_payment", origin_id: PERSON_ID, payroll: true });
    serveEmployeePayment(() => anEmployeePayment());
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const dialog = await openDialog();
    expect(within(dialog).getByRole("radio", { name: "Sim, reembolsar" })).toBeDisabled();
    expect(within(dialog).getByRole("radio", { name: "Não" })).toBeEnabled();
  });

  it("asks which installment, among the ones still owed to the store", async () => {
    title = aTitle({
      installments: [
        anInstallment({ number: 1, reimbursement }),
        anInstallment({ number: 2 }),
        anInstallment({ number: 3 }),
      ],
    });
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const dialog = await openDialog();
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Parcela" }));
    const options = await screen.findAllByRole("option");
    expect(options.map((option) => option.textContent?.slice(0, 1))).toEqual(["2", "3"]);
  });

  it.each([
    ["the bill is between companies", () => { title = aTitle({ origin: "intercompany_payable" }); }],
    ["the bill is already owed to the person", () => { title = aTitle({ installments: [anInstallment({ reimbursement })] }); }],
  ])("doesn't offer the action when %s", async (_when, arrange) => {
    arrange();
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    expect(within(await openMenu()).queryByRole("menuitem", { name: ACTION })).not.toBeInTheDocument();
  });
});

describe("a bill someone else paid, while credit cards are not offered", () => {
  it("records only a bill to pay back", async () => {
    offered.value = false;
    const sent = acceptWrites();
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const dialog = await openDialog();
    expect(within(dialog).queryByRole("radio")).not.toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Quem pagou" }));
    await userEvent.click(await screen.findByRole("option", { name: /Pessoa Exemplo/ }));
    await save(dialog);
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0].body).toMatchObject({ reimburse: true, partner_id: PERSON_ID });
  });
});

describe("a bill to pay back", () => {
  beforeEach(() => {
    title = aTitle({ partner_name: "Loja Exemplo", installments: [anInstallment({ reimbursement })] });
  });

  it("says who is owed and hides the store's account", async () => {
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    expect(await screen.findByText("A reembolsar: Pessoa Exemplo")).toBeInTheDocument();
    expect(screen.getByText("Pago à Loja Exemplo em 10/01/2026")).toBeInTheDocument();
    expect(screen.getByText("A reembolsar").nextElementSibling).toHaveTextContent("Pessoa Exemplo");
    expect(screen.queryByRole("heading", { name: "Como pagar" })).not.toBeInTheDocument();
  });

  it("shows why it can't be removed", async () => {
    const message = "Esta conta está marcada para reembolso a Pessoa Exemplo. Desfaça a marca antes de apagar.";
    server.use(
      http.delete("/titles/{id}", ({ response }) =>
        response(422).json(errorBody("title_marked_for_reimbursement", message)),
      ),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    await userEvent.click(within(await openMenu()).getByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    expect(await within(dialog).findByText(message)).toBeInTheDocument();
  });

  it("shows why what was paid before the mark can't be reversed", async () => {
    const message = "Esta parcela está marcada para reembolso a Pessoa Exemplo. Desfaça a marca antes de estornar.";
    title = aTitle({
      has_settlements: true,
      status: "partial",
      installments: [anInstallment({ reimbursement, status: "partial" })],
      settlements: [aSettlement({ amount: 1_000, net: 1_000 })],
    });
    server.use(
      http.delete("/settlements/{id}", ({ response }) =>
        response(422).json(errorBody("installment_marked_for_reimbursement", message)),
      ),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    await userEvent.click(await screen.findByRole("button", { name: /^Estornar a baixa/ }));
    const dialog = await screen.findByRole("alertdialog");
    await giveReason();
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar baixa" }));
    expect(await within(dialog).findByText(message)).toBeInTheDocument();
  });

  it("names the person in the payment dialog", async () => {
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    await userEvent.click(await screen.findByRole("button", { name: "Dar baixa na parcela 1" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("A reembolsar: Pessoa Exemplo")).toBeInTheDocument();
  });

  it("undoes the mark, and shows why when the company already paid", async () => {
    const path = `DELETE /titles/${TITLE_ID}/paid-by-other/1`;
    const message = "Esta parcela já teve pagamento ou encontro de contas depois do reembolso marcado. Estorne antes.";
    const sent = acceptWrites({ path, status: 422, code: "reimbursement_has_payment", message });
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    await userEvent.click(await screen.findByRole("button", { name: "Desfazer reembolso a pagar da parcela 1" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Desfazer reembolso a pagar?" });
    const confirm = () => userEvent.click(within(dialog).getByRole("button", { name: "Desfazer reembolso a pagar" }));
    await confirm();
    expect(await within(dialog).findByText(message)).toBeInTheDocument();
    await confirm();
    await waitFor(() => expect(dialog).not.toBeInTheDocument());
    expect(sent.map((each) => each.path)).toEqual([path, path]);
  });

  it("does not offer the receipt on an account that already holds 10 documents", async () => {
    serveDocuments(() =>
      documentsOf({ own: Array.from({ length: 10 }, (_, index) => aDocument({ id: `document-${index}` })), settlements: [] }),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: restrictedTo("title:read", "title:update") });
    expect(await screen.findByText("Esta conta já tem 10 documentos.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Anexar comprovante (opcional) da parcela 1" })).not.toBeInTheDocument();
  });

  it("offers the optional receipt, already named, and lets it be closed without a question", async () => {
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: restrictedTo("title:read", "title:update") });
    await userEvent.click(
      await screen.findByRole("button", { name: "Anexar comprovante (opcional) da parcela 1" }),
    );
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("Mostra que a outra pessoa pagou esta conta.")).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(dialog).not.toBeInTheDocument());
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(screen.getByText("A reembolsar: Pessoa Exemplo")).toBeInTheDocument();
  });

  it("offers no receipt to who can't attach, nor when the bill's documents are restricted", async () => {
    const view = renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: restrictedTo("title:read") });
    await screen.findByText("A reembolsar: Pessoa Exemplo");
    expect(screen.queryByRole("button", { name: /Anexar comprovante/ })).not.toBeInTheDocument();
    view.unmount();
    title = { ...title, documents_restricted: true };
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    await screen.findByText("A reembolsar: Pessoa Exemplo");
    expect(screen.queryByRole("button", { name: /Anexar comprovante/ })).not.toBeInTheDocument();
  });

  it("keeps the mark in sight, without the undo, for who can't undo", async () => {
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: restrictedTo("title:read") });
    expect(await screen.findByText("A reembolsar: Pessoa Exemplo")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Desfazer reembolso/ })).not.toBeInTheDocument();
  });

  it("names the person in the list", async () => {
    servePayables([{ type: "title", title, bill: null }]);
    renderPage(<TitlesPage kind="payable" />);
    expect((await screen.findAllByText(/Loja Exemplo · Energia · A reembolsar: Pessoa Exemplo/)).length).toBeGreaterThan(0);
  });

  it("doesn't offer not charging it", () => {
    expect(canOfferNotCharged({ ...title, can_not_charge: true }, true)).toBe(false);
    expect(canOfferNotCharged({ ...aTitle(), can_not_charge: true }, true)).toBe(true);
  });
});

describe("a payment under a label", () => {
  it("shows the label, no account moved, and is undone by the bill", async () => {
    const sent = acceptWrites();
    title = aTitle({
      has_settlements: true,
      open_amount: 0,
      status: "settled",
      installments: [anInstallment({ open: 0, status: "settled", settled: 9_000, settled_money: 9_000 })],
      settlements: [
        aSettlement({
          kind: "offset",
          account_id: null,
          account_name: null,
          amount: 9_000,
          net: 9_000,
          settled_on: "2026-01-10",
          offset_purpose: "paid_by_other",
          card_label: { id: LABEL_ID, name: "Cartão Exemplo" },
        }),
      ],
    });
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    expect(await screen.findByText("Pago com cartão de outra pessoa: Cartão Exemplo")).toBeInTheDocument();
    expect(screen.getByText("não movimenta conta")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Corrigir a baixa|Estornar/ })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Desfazer pagamento de 10/01/2026" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Desfazer pagamento feito por Cartão Exemplo?" });
    expect(dialog).toHaveTextContent(/R\$\s90,00 da parcela 1 voltam a ficar em aberto\. Nenhuma conta muda de saldo\./);
    await userEvent.click(within(dialog).getByRole("button", { name: "Desfazer pagamento" }));
    await waitFor(() => expect(sent.map((each) => each.path)).toEqual([`DELETE /titles/${TITLE_ID}/paid-by-other/1`]));
  });
});

describe("two payments under a label on the same day", () => {
  it("names each undo by its installment", async () => {
    const paid = (id: string, installment_number: number) =>
      aSettlement({
        id,
        installment_number,
        kind: "offset",
        account_id: null,
        account_name: null,
        settled_on: "2026-01-10",
        offset_purpose: "paid_by_other",
        card_label: { id: LABEL_ID, name: "Cartão Exemplo" },
      });
    title = aTitle({
      has_settlements: true,
      open_amount: 0,
      status: "settled",
      installments: [1, 2].map((number) => anInstallment({ number, open: 0, status: "settled" })),
      settlements: [paid("s1", 1), paid("s2", 2)],
    });
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    expect(await screen.findByRole("button", { name: "Desfazer pagamento de 10/01/2026, parcela 1" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Desfazer pagamento de 10/01/2026, parcela 2" })).toBeInTheDocument();
  });
});

describe("the labels in Contas e caixa", () => {
  it("renames and removes a label", async () => {
    const sent = acceptWrites();
    renderPage(<AccountsPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Ações de Cartão Exemplo" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Mudar o nome" }));
    const dialog = await screen.findByRole("dialog", { name: "Mudar o nome" });
    const name = within(dialog).getByRole("textbox", { name: "Nome" });
    await userEvent.clear(name);
    await userEvent.type(name, "Cartão Dois");
    await save(dialog);
    await waitFor(() => expect(dialog).not.toBeInTheDocument());
    expect(sent[0]).toMatchObject({ path: `PATCH /card-labels/${LABEL_ID}`, body: { name: "Cartão Dois", version: 1 } });
    await userEvent.click(await screen.findByRole("button", { name: "Ações de Cartão Exemplo" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const confirm = await screen.findByRole("alertdialog", { name: "Remover Cartão Exemplo?" });
    await userEvent.click(within(confirm).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(sent[1]?.path).toBe(`DELETE /card-labels/${LABEL_ID}`));
  });

  it("shows no labels while credit cards are not offered", async () => {
    offered.value = false;
    renderPage(<AccountsPage />);
    expect((await screen.findAllByText("Sicredi Principal")).length).toBeGreaterThan(0);
    expect(screen.queryByRole("heading", { name: "Cartões de outras pessoas" })).not.toBeInTheDocument();
  });
});
