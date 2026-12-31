import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { delay } from "msw";
import { describe, expect, it, vi } from "vitest";

import { errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import type { EncontroCandidate } from "../api/encontros";
import { TITLE_ID, aSettlement, aTitle, anInstallment } from "../test/factories";
import { renderPage, serveTitle } from "../test/helpers";
import { TitlePage } from "./title-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const OTHER_ID = "01960000-0000-7000-8000-0000000001a2";

const anEncontro = {
  offset_id: "01960000-0000-7000-8000-0000000001f1",
  installment_number: 1,
  amount: 1_000,
  settled_on: "2026-12-10",
  reason: "Acordo com o parceiro",
  counterpart: { title_id: OTHER_ID, kind: "receivable", description: "Venda de milho", installment_number: 1 },
  reversed: null,
  partner_purged: false,
};

const aCandidate: EncontroCandidate = {
  title_id: OTHER_ID,
  kind: "receivable",
  description: "Venda de milho",
  installment_number: 1,
  due_on: "2027-01-10",
  open_amount: 1_000,
  version: 1,
  earliest_on: "2026-12-01",
  owner_reason: null,
};

function open(fields: Parameters<typeof aTitle>[0], membership?: ReturnType<typeof restrictedTo>) {
  serveTitle(() => aTitle(fields));
  return renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership });
}

describe("encontro de contas on a title", () => {
  it("offers the button only when the server says the caller may", async () => {
    open({ can_encontro: false });

    await screen.findByRole("heading", { level: 1 });

    expect(screen.queryByRole("button", { name: "Encontro de contas" })).not.toBeInTheDocument();
  });

  it("shows both accounts before confirming and repeats a lost answer with the same key", async () => {
    const keys: (string | null)[] = [];
    server.use(
      http.get("/titles/{id}/encontro-candidates", ({ response }) => response(200).json(pageOf([aCandidate]))),
      http.post("/offsets", ({ request, response }) => {
        keys.push(request.headers.get("Idempotency-Key"));
        return response(500).json(errorBody("internal", "Erro inesperado."));
      }),
    );
    const user = userEvent.setup();
    open({ can_encontro: true });

    await user.click(await screen.findByRole("button", { name: "Encontro de contas" }));
    const dialog = await screen.findByRole("dialog");
    await user.type(await within(dialog).findByLabelText("Data do acordo"), "10/12/2026");
    await user.type(within(dialog).getByLabelText(/^Motivo/), "Acordo com o parceiro");
    await user.click(within(dialog).getByRole("button", { name: "Conferir" }));
    expect(await within(dialog).findByText("Conta a receber")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Registrar encontro" }));
    await within(dialog).findByRole("alert");
    await user.click(within(dialog).getByRole("button", { name: "Registrar encontro" }));

    await vi.waitFor(() => expect(keys).toHaveLength(2));
    expect(keys[0]).toBeTruthy();
    expect(keys[1]).toBe(keys[0]);
  });

  it("lets only the owner reverse", async () => {
    open({ encontros: [anEncontro] }, restrictedTo("title:read", "settlement:delete"));

    await screen.findByRole("heading", { name: "Encontros de contas" });

    expect(screen.queryByRole("button", { name: /Estornar o encontro/ })).not.toBeInTheDocument();
  });

  it.each([
    ["the owner", undefined, "Estorne o encontro de contas antes."],
    [
      "who isn't one",
      restrictedTo("title:read", "title:delete", "settlement:delete"),
      "Peça a um dono para estornar o encontro de contas antes.",
    ],
  ])("disables Remover while an encontro is live, telling %s what to do", async (_, membership, hint) => {
    open({ has_settlements: true, encontros: [anEncontro] }, membership);

    await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));

    expect(await screen.findByRole("menuitem", { name: /Remover/ })).toHaveAccessibleDescription(hint);
  });

  it("asks the owner for a reason to reverse", async () => {
    const user = userEvent.setup();
    open({ encontros: [anEncontro] });

    await user.click(await screen.findByRole("button", { name: /Estornar o encontro/ }));
    const dialog = await screen.findByRole("dialog");
    await user.click(within(dialog).getByRole("button", { name: "Estornar" }));

    expect(await within(dialog).findByLabelText(/Motivo do estorno/)).toHaveAttribute("aria-invalid", "true");
  });

  async function review(dialog: HTMLElement, user: ReturnType<typeof userEvent.setup>) {
    await user.type(await within(dialog).findByLabelText("Data do acordo"), "10/12/2026");
    await user.type(within(dialog).getByLabelText(/^Motivo/), "Acordo com o parceiro");
    await user.click(within(dialog).getByRole("button", { name: "Conferir" }));
    await within(dialog).findByText("Conta a receber");
  }

  async function openDialog(candidates: EncontroCandidate[] = [aCandidate]) {
    server.use(
      http.get("/titles/{id}/encontro-candidates", ({ response }) => response(200).json(pageOf(candidates))),
    );
    const user = userEvent.setup();
    open({ can_encontro: true });
    await user.click(await screen.findByRole("button", { name: "Encontro de contas" }));
    return { user, dialog: await screen.findByRole("dialog") };
  }

  it("resends the first body and key after the account reloads, and takes the replay as saved", async () => {
    const sent: { key: string | null; body: unknown }[] = [];
    let saved = false;
    server.use(
      http.post("/offsets", async ({ request, response }) => {
        sent.push({ key: request.headers.get("Idempotency-Key"), body: await request.clone().json() });
        if (saved) return response(200).json({ data: {} as never });
        saved = true;
        return response(500).json(errorBody("internal", "Erro inesperado."));
      }),
    );
    const { user, dialog } = await openDialog();
    serveTitle(() => aTitle({ version: 9, can_encontro: false }));

    await review(dialog, user);
    await user.click(within(dialog).getByRole("button", { name: "Registrar encontro" }));
    await within(dialog).findByRole("alert");
    expect(within(dialog).queryByRole("button", { name: "Voltar" })).not.toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Registrar encontro" }));

    await vi.waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(sent).toHaveLength(2);
    expect(sent[1]).toEqual(sent[0]);
  });

  it("uses a new key only after the person asks to register another", async () => {
    const keys: (string | null)[] = [];
    server.use(
      http.post("/offsets", ({ request, response }) => {
        keys.push(request.headers.get("Idempotency-Key"));
        return response(500).json(errorBody("internal", "Erro inesperado."));
      }),
    );
    const { user, dialog } = await openDialog();

    await review(dialog, user);
    await user.click(within(dialog).getByRole("button", { name: "Registrar encontro" }));
    await user.click(await within(dialog).findByRole("button", { name: "Registrar outro" }));
    await user.click(await within(dialog).findByRole("radio", { name: /Venda de milho/ }));
    await user.click(within(dialog).getByRole("button", { name: "Conferir" }));
    await user.click(await within(dialog).findByRole("button", { name: "Registrar encontro" }));

    await vi.waitFor(() => expect(keys).toHaveLength(2));
    expect(keys[1]).not.toBe(keys[0]);
  });

  it("refuses an amount above what is open", async () => {
    const { user, dialog } = await openDialog();
    const amount = await within(dialog).findByLabelText("Valor");

    await user.clear(amount);
    await user.type(amount, "1000000");
    await user.click(within(dialog).getByRole("button", { name: "Conferir" }));

    expect(await within(dialog).findByText("O valor passa do que está em aberto em uma das contas.")).toBeInTheDocument();
  });

  it("shows what stays open in both accounts", async () => {
    const { user, dialog } = await openDialog();

    await review(dialog, user);

    expect(within(dialog).getAllByText("Fica em aberto")).toHaveLength(2);
    expect(within(dialog).getByText(/R\$\s0,00/)).toBeInTheDocument();
  });

  it.each([
    [403, "forbidden", "Você não tem permissão para fazer isso.", "Fechar"],
    [409, "conflict", "Mudou.", "Atualizar"],
    [422, "period_closed", "O mês está fechado.", "Conferir"],
  ] as const)("answers a %i %s without registering", async (status, code, message, next) => {
    server.use(http.post("/offsets", ({ response }) => response(status).json(errorBody(code, message))));
    const { user, dialog } = await openDialog();

    await review(dialog, user);
    await user.click(within(dialog).getByRole("button", { name: "Registrar encontro" }));

    const buttons = await within(dialog).findAllByRole("button", { name: next });
    expect(buttons).toHaveLength(next === "Fechar" ? 2 : 1);
    expect(buttons.filter((button) => button.closest('[data-slot="dialog-footer"]'))).toHaveLength(
      next === "Atualizar" ? 0 : 1,
    );
  });

  it("sends once on a double click", async () => {
    let calls = 0;
    server.use(
      http.post("/offsets", async ({ response }) => {
        calls += 1;
        await delay(50);
        return response(200).json({ data: {} as never });
      }),
    );
    const { user, dialog } = await openDialog();

    await review(dialog, user);
    await user.dblClick(within(dialog).getByRole("button", { name: "Registrar encontro" }));

    await vi.waitFor(() => expect(calls).toBeGreaterThan(0));
    expect(calls).toBe(1);
  });

  it("disables a line that only the owner may offset", async () => {
    server.use(
      http.get("/titles/{id}/encontro-candidates", ({ response }) =>
        response(200).json(pageOf([{ ...aCandidate, owner_reason: "own" }])),
      ),
    );
    const user = userEvent.setup();
    open({ can_encontro: true }, restrictedTo("title:read", "settlement:create"));

    await user.click(await screen.findByRole("button", { name: "Encontro de contas" }));

    expect(await screen.findByRole("radio", { name: /Venda de milho/ })).toBeDisabled();
  });

  const PERSON_ID = "01960000-0000-7000-8000-0000000001e2";
  const paidByOther = { partner_id: PERSON_ID, partner_name: "Pessoa Exemplo", paid_on: "2026-12-05" };

  it("names who paid the bill, and why only an owner may offset it", async () => {
    server.use(
      http.get("/titles/{id}/encontro-candidates", ({ response }) =>
        response(200).json(pageOf([{ ...aCandidate, owner_reason: "paid_by_other" }])),
      ),
    );
    const user = userEvent.setup();
    open(
      { can_encontro: true, partner_name: "Loja Exemplo", installments: [anInstallment({ reimbursement: paidByOther })] },
      restrictedTo("title:read", "settlement:create"),
    );

    await user.click(await screen.findByRole("button", { name: "Encontro de contas" }));

    expect(await screen.findByRole("dialog", { name: "Encontro de contas com Pessoa Exemplo" })).toBeInTheDocument();
    expect(await screen.findByText(/^Outra pessoa pagou esta conta/)).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: /Venda de milho/ })).toBeDisabled();
  });

  it("asks again for the accounts when the installment is owed to someone else", async () => {
    const asked: (string | null)[] = [];
    server.use(
      http.get("/titles/{id}/encontro-candidates", ({ request, response }) => {
        const number = new URL(request.url).searchParams.get("installment_number");
        asked.push(number);
        return response(200).json(pageOf(number === "2" ? [aCandidate] : []));
      }),
    );
    const user = userEvent.setup();
    open({
      can_encontro: true,
      partner_name: "Loja Exemplo",
      installments: [anInstallment({ number: 1 }), anInstallment({ number: 2, reimbursement: paidByOther })],
    });
    await user.click(await screen.findByRole("button", { name: "Encontro de contas" }));
    const dialog = await screen.findByRole("dialog", { name: "Encontro de contas com Loja Exemplo" });
    expect(await within(dialog).findByText(/^Loja Exemplo precisa ter uma conta a receber/)).toBeInTheDocument();
    await user.type(within(dialog).getByLabelText(/^Motivo/), "Acordo");

    await user.click(within(dialog).getByRole("combobox", { name: "Parcela desta conta" }));
    await user.click(await screen.findByRole("option", { name: /^2 · / }));

    expect(await within(dialog).findByRole("radio", { name: /Venda de milho/ })).not.toBeChecked();
    expect(screen.getByRole("dialog", { name: "Encontro de contas com Pessoa Exemplo" })).toBeInTheDocument();
    expect(within(dialog).getByLabelText(/^Motivo/)).toHaveValue("Acordo");
    expect(asked).toEqual(["1", "2"]);
  });

  it("keeps what was typed when the accounts of another installment do not load", async () => {
    let fails = true;
    server.use(
      http.get("/titles/{id}/encontro-candidates", ({ request, response }) => {
        const number = new URL(request.url).searchParams.get("installment_number");
        if (number === "2" && fails) return response(500).json(errorBody("internal", "Erro inesperado."));
        return response(200).json(pageOf([aCandidate]));
      }),
    );
    const user = userEvent.setup();
    open({
      can_encontro: true,
      partner_name: "Loja Exemplo",
      installments: [anInstallment({ number: 1 }), anInstallment({ number: 2, reimbursement: paidByOther })],
    });
    await user.click(await screen.findByRole("button", { name: "Encontro de contas" }));
    const dialog = await screen.findByRole("dialog", { name: "Encontro de contas com Loja Exemplo" });
    await user.type(await within(dialog).findByLabelText(/^Motivo/), "Acordo");

    await user.click(within(dialog).getByRole("combobox", { name: "Parcela desta conta" }));
    await user.click(await screen.findByRole("option", { name: /^2 · / }));

    const retry = await within(dialog).findByRole("button", { name: "Tentar de novo" });
    expect(within(dialog).getByLabelText(/^Motivo/)).toHaveValue("Acordo");
    expect(within(dialog).queryByText(/precisa ter uma conta a receber/)).not.toBeInTheDocument();
    fails = false;
    await user.click(retry);
    expect(await within(dialog).findByRole("radio", { name: /Venda de milho/ })).toBeInTheDocument();
    expect(within(dialog).getByLabelText(/^Motivo/)).toHaveValue("Acordo");
  });

  it("shows a reversed encontro as Estornado with the account open again", async () => {
    open({
      encontros: [{ ...anEncontro, reversed: { by_name: "Ana", at: "2026-12-11T12:00:00Z", reason: "Acordo desfeito" } }],
      status: "open",
    });

    await screen.findByRole("heading", { name: "Encontros de contas" });

    expect(screen.getByText("Estornado")).toBeInTheDocument();
    expect(screen.getAllByText("Em aberto").length).toBeGreaterThan(0);
    expect(screen.queryByRole("button", { name: /Estornar o encontro/ })).not.toBeInTheDocument();
  });

  it("offers no Estornar on an encontro row and never reads it as paid", async () => {
    open({
      status: "settled",
      amount: 1_000,
      open_amount: 0,
      settled_amount: 1_000,
      encontro_amount: 1_000,
      has_settlements: true,
      installments: [anInstallment({ amount: 1_000, settled: 1_000, settled_money: 1_000, encontro: 1_000, open: 0, status: "settled" })],
      settlements: [aSettlement({ account_id: null, account_name: null, kind: "offset", offset_purpose: "encontro", amount: 1_000, net: 1_000 })],
    });

    await screen.findByRole("heading", { level: 1 });

    expect(screen.getAllByText("Compensada").length).toBeGreaterThan(0);
    expect(screen.queryByText("Paga")).not.toBeInTheDocument();
    expect(screen.getByText("Pago por encontro de contas")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Estornar/ })).not.toBeInTheDocument();
  });
});
