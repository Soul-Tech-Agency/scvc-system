import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { setActiveCompanyId } from "@/lib/active-company";
import { errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { ACCOUNT_ID, CREDIT_CARD_ID, aCreditCard, aDebitCard, anAccount } from "../test/factories";
import { renderPage, serveAccounts, serveCards } from "../test/helpers";
import { AccountCreatePage } from "./account-form";
import { AccountsPage } from "./accounts-page";
import { CardCreatePage, CardEditPage } from "./card-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const offered = vi.hoisted(() => ({ value: true }));
vi.mock("../lib/credit-cards", () => ({
  get CREDIT_CARDS_OFFERED() {
    return offered.value;
  },
}));

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

beforeEach(() => {
  offered.value = true;
  serveAccounts([anAccount()]);
});

const field = (name: string | RegExp) => screen.getByRole("textbox", { name });

function captureCards() {
  const sent: { body: unknown; company: string | null }[] = [];
  const keep = async (request: Request) =>
    sent.push({ body: await request.json(), company: request.headers.get("X-Company-Id") });
  server.use(
    http.post("/cards", async ({ request, response }) => {
      await keep(request);
      return response(201).json({ data: aCreditCard() });
    }),
    http.patch("/cards/{id}", async ({ request, response }) => {
      await keep(request);
      return response(200).json({ data: aCreditCard({ version: 1 }) });
    }),
  );
  return sent;
}

async function fillCredit() {
  await userEvent.click(screen.getByRole("radio", { name: "Cartão de crédito" }));
  await userEvent.type(field("Nome"), "Cartão Exemplo");
  await userEvent.type(field("Bandeira"), "Bandeira Exemplo");
  await userEvent.type(field("4 últimos dígitos"), "0000");
  await userEvent.click(screen.getByRole("combobox", { name: "Conta que paga a fatura" }));
  await userEvent.click(await screen.findByRole("option", { name: /Sicredi Principal/ }));
  await userEvent.type(field("Dia de fechamento"), "25");
  await userEvent.type(field("Dia de vencimento"), "5");
  await userEvent.clear(field("Controlar a partir de"));
  await userEvent.type(field("Controlar a partir de"), "01012026");
}

async function addOpening(month: string, amount: string) {
  const count = screen.queryAllByRole("group", { name: /^Fatura \d/ }).length;
  await userEvent.click(screen.getByRole("button", { name: "Adicionar fatura" }));
  const row = within(await screen.findByRole("group", { name: `Fatura ${count + 1}` }));
  await userEvent.type(row.getByRole("textbox", { name: "Mês em que a fatura fecha" }), month);
  await userEvent.type(row.getByRole("textbox", { name: "Já devido nesta fatura" }), amount);
  return row;
}

const submit = () => userEvent.click(screen.getByRole("button", { name: "Cadastrar cartão" }));

describe("while credit cards are not offered", () => {
  it("shows debit as text and keeps Cartão among the accounts' kinds", async () => {
    offered.value = false;
    const { unmount } = renderPage(<CardCreatePage />);
    expect(screen.getByText("Cartão de débito")).toBeInTheDocument();
    expect(screen.queryByRole("radio")).not.toBeInTheDocument();
    expect(screen.queryByText("Cartão de crédito")).not.toBeInTheDocument();
    unmount();
    renderPage(<AccountCreatePage />);
    expect(await screen.findByRole("radio", { name: "Cartão" })).toBeInTheDocument();
  });
});

describe("while credit cards are offered", () => {
  it("leaves Cartão out of the accounts' kinds", async () => {
    renderPage(<AccountCreatePage />);
    expect(await screen.findByRole("radio", { name: "Conta bancária" })).toBeInTheDocument();
    expect(screen.queryByRole("radio", { name: "Cartão" })).not.toBeInTheDocument();
  });

  it("registers, in the page's company, after showing the starting debt that can't be corrected", async () => {
    setActiveCompanyId("company-1");
    const sent = captureCards();
    renderPage(<CardCreatePage />);
    await fillCredit();
    await userEvent.type(field(/^Limite/), "500000");
    const row = await addOpening("122025", "10000");
    expect(row.getByRole("textbox", { name: "Já devido nesta fatura" })).toHaveAccessibleDescription(
      "Confira antes de salvar: depois, este valor não pode ser corrigido.",
    );
    await addOpening("012026", "5000");
    await submit();

    const dialog = within(await screen.findByRole("alertdialog", { name: "Cadastrar Cartão Exemplo?" }));
    expect(dialog.getByText("Controlado a partir de 01/01/2026.")).toBeInTheDocument();
    expect(dialog.getByText(/^Fatura que fecha em 12\/2025: R\$\s100,00$/)).toBeInTheDocument();
    expect(dialog.getByText(/^Total já devido: R\$\s150,00$/)).toBeInTheDocument();
    expect(
      dialog.getByText("Depois de salvar, a data e o valor já devido não podem ser corrigidos."),
    ).toBeInTheDocument();
    expect(sent).toEqual([]);
    act(() => setActiveCompanyId("company-2"));
    await userEvent.click(dialog.getByRole("button", { name: "Cadastrar cartão" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/financeiro/contas"));
    expect(sent).toEqual([
      {
        company: "company-1",
        body: {
          kind: "credit",
          name: "Cartão Exemplo",
          brand: "Bandeira Exemplo",
          last_digits: "0000",
          bank_account_id: ACCOUNT_ID,
          credit: {
            closing_day: 25,
            due_day: 5,
            limit: 500_000,
            controlled_from: "2026-01-01",
            opening: [
              { month: "2025-12", amount: 10_000 },
              { month: "2026-01", amount: 5_000 },
            ],
          },
        },
      },
    ]);
  });

  it("refuses days out of the month, a repeated bill and a bill with no value", async () => {
    const sent = captureCards();
    renderPage(<CardCreatePage />);
    await fillCredit();
    await userEvent.clear(field("Dia de fechamento"));
    await userEvent.type(field("Dia de fechamento"), "32");
    await addOpening("012026", "5000");
    const second = await addOpening("012026", "0");
    await submit();
    expect(await screen.findByText("Informe um dia de 1 a 31.")).toBeInTheDocument();
    expect(second.getByText("Informe um valor maior que zero.")).toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();

    await userEvent.type(second.getByRole("textbox", { name: "Já devido nesta fatura" }), "100");
    await submit();
    expect(await second.findByText("Esta fatura já foi informada.")).toBeInTheDocument();
    await userEvent.click(second.getByRole("button", { name: "Remover a fatura 2" }));
    expect(screen.queryByRole("group", { name: "Fatura 2" })).not.toBeInTheDocument();
    expect(sent).toEqual([]);
  });

  it("asks again after the confirmation is cancelled", async () => {
    const sent = captureCards();
    renderPage(<CardCreatePage />);
    await fillCredit();
    await submit();
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await submit();
    expect(await screen.findByRole("alertdialog")).toBeInTheDocument();
    expect(sent).toEqual([]);
  });

  it("sends the same card with the same key when the answer is lost", async () => {
    const keys: (string | null)[] = [];
    server.use(
      http.post("/cards", ({ request, response }) => {
        keys.push(request.headers.get("Idempotency-Key"));
        if (keys.length === 1) return response.untyped(new Response(null, { status: 502 }));
        return response.untyped(Response.json({ data: aCreditCard() }, { status: 200 }));
      }),
    );
    renderPage(<CardCreatePage />);
    await fillCredit();
    const register = async () => {
      await submit();
      const dialog = within(await screen.findByRole("alertdialog"));
      await userEvent.click(dialog.getByRole("button", { name: "Cadastrar cartão" }));
    };
    await register();
    expect(await screen.findByText(/Não recebemos a resposta do servidor/)).toBeInTheDocument();
    await register();
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/financeiro/contas"));
    expect(keys[0]).toBeTruthy();
    expect(keys).toEqual([keys[0], keys[0]]);
  });

  it("closes the confirmation and puts a taken name on its field", async () => {
    const taken = "Já existe uma conta ou um cartão com este nome nesta companhia.";
    server.use(http.post("/cards", ({ response }) => response(409).json(errorBody("account_name_in_use", taken))));
    renderPage(<CardCreatePage />);
    await fillCredit();
    await submit();
    const dialog = within(await screen.findByRole("alertdialog"));
    expect(dialog.getByText("Sem valor já devido.")).toBeInTheDocument();
    await userEvent.click(dialog.getByRole("button", { name: "Cadastrar cartão" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(field("Nome")).toHaveAccessibleDescription(taken);
  });
});

describe("a registered credit card", () => {
  it("changes the days and clears the limit, with no field for the start", async () => {
    serveCards([aCreditCard()]);
    const sent = captureCards();
    renderPage(<CardEditPage id={CREDIT_CARD_ID} />);
    expect(await screen.findByText("Cartão de crédito")).toBeInTheDocument();
    expect(screen.getByText("Os dias novos valem a partir da fatura seguinte à atual.")).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Controlar a partir de" })).not.toBeInTheDocument();
    await userEvent.clear(field("Dia de vencimento"));
    await userEvent.type(field("Dia de vencimento"), "10");
    await userEvent.clear(field(/^Limite/));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(sent.map(({ body }) => body)).toEqual([{ due_day: 10, limit: null, version: 0 }]));
  });

  it("shows the days and the limit as text to a reader", async () => {
    serveCards([aCreditCard()]);
    renderPage(<CardEditPage id={CREDIT_CARD_ID} />, { membership: restrictedTo("account:read") });
    expect(await screen.findByText("Conta que paga a fatura")).toBeInTheDocument();
    expect(screen.getByText("25")).toBeInTheDocument();
    expect(screen.getByText("R$ 5.000,00")).toBeInTheDocument();
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
  });

  it("lists its bill, what it owes, the limit left and the credit, apart from the debit cards", async () => {
    serveCards([aCreditCard({}, { owed: 600_000, available: -100_000, credit: 0 }), aDebitCard()]);
    renderPage(<AccountsPage />);
    const table = await screen.findByRole("table", { name: "Lista de cartões de crédito" });
    const row = within(within(table).getAllByRole("row")[1]);
    expect(row.getByText("R$ 1.000,00")).toBeInTheDocument();
    expect(row.getByText("Vence em 05/11/2026")).toBeInTheDocument();
    expect(row.getByText("R$ 6.000,00")).toBeInTheDocument();
    expect(row.getByText("−R$ 1.000,00")).toBeInTheDocument();
    const debit = screen.getByRole("table", { name: "Lista de cartões" });
    expect(within(debit).queryByText("Cartão Exemplo")).not.toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Cartões de débito" })).toBeInTheDocument();
  });

  it("leaves the empty figures out of the phone row and shows why it is not removed", async () => {
    setViewportWidth(360);
    const message = "O cartão ainda tem valor em fatura. Quite as faturas antes de remover.";
    serveCards([aCreditCard({}, { limit: null, available: null, current_bill: null })]);
    server.use(http.delete("/cards/{id}", ({ response }) => response(422).json(errorBody("card_has_balance", message))));
    renderPage(<AccountsPage />);
    expect(await screen.findByText("Total devido")).toBeInTheDocument();
    expect(screen.queryByText("Limite disponível")).not.toBeInTheDocument();
    expect(screen.queryByText("Crédito no cartão")).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Ações do cartão Cartão Exemplo" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    expect(await within(dialog).findByText(message)).toBeInTheDocument();
  });
});
