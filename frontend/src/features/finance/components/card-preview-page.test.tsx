import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { delay } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ActiveCompanyProvider } from "@/lib/account/active-company-context";
import { clearActiveCompanyId, setActiveCompanyId, useActiveCompanyId } from "@/lib/active-company";
import { todayInBrasilia } from "@/lib/period";
import { aCompany, errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";
import { failTheReread } from "@/test/reread";

import type { CardAccountAnswer, CardAccountPreview } from "../api/card-accounts";
import {
  ACCOUNT_ID,
  CARD_ID,
  aCardAccountConversion,
  aCardAccountPreview,
  aCashBox,
  anAccount,
  cardAccountsPreviewOf,
} from "../test/factories";
import { renderPage, serveAccounts } from "../test/helpers";
import { CardPreviewPage } from "./card-preview-page";
import { UndecidedMovements } from "./undecided-movements";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const OLD_ID = "01960000-0000-7000-8000-0000000000d2";
const farm = aCardAccountPreview();
const old = aCardAccountPreview({ account_id: OLD_ID, name: "Cartão antigo", starting_debt: 0, last_closed_month: null });

type Refusal = { status: 403 | 404 | 422 | 500; body: ReturnType<typeof errorBody> };

function servePreview(
  accounts: () => CardAccountPreview[],
  answer: (card: CardAccountAnswer) => Partial<CardAccountPreview> | Refusal = () => ({
    conversion: aCardAccountConversion(),
  }),
) {
  const sent: { cards?: CardAccountAnswer[] }[] = [];
  const companies: (string | null)[] = [];
  server.use(
    http.post("/card-accounts/preview", async ({ request, response }) => {
      const body = await request.json();
      sent.push(body);
      companies.push(request.headers.get("X-Company-Id"));
      const card = body.cards?.[0];
      if (!card) return response(200).json(cardAccountsPreviewOf(accounts()));
      const reply = answer(card);
      if ("status" in reply && "body" in reply) return response(reply.status).json(reply.body);
      return response(200).json(
        cardAccountsPreviewOf(
          accounts().map((row) => (row.account_id === card.account_id ? { ...row, answer: card.kind, ...reply } : row)),
        ),
      );
    }),
  );
  return { sent, companies };
}

async function block(name = farm.name) {
  return within(await screen.findByRole("region", { name }));
}

async function answerCredit(name = farm.name) {
  const account = await block(name);
  await userEvent.click(account.getByRole("radio", { name: "Cartão de crédito da companhia" }));
  await waitFor(() =>
    expect(account.getByRole("combobox", { name: "Conta que paga a fatura" })).toHaveTextContent("Sicredi Principal"),
  );
  await userEvent.type(account.getByLabelText("Bandeira"), "Visa");
  await userEvent.type(account.getByLabelText("4 últimos dígitos"), "1234");
  await userEvent.type(account.getByLabelText("Dia do fechamento"), "20");
  await userEvent.type(account.getByLabelText("Dia do vencimento"), "30");
  if (account.queryByLabelText("Fatura que fecha em")) {
    await userEvent.type(account.getByLabelText("Fatura que fecha em"), "102026");
    await userEvent.type(account.getByLabelText("Valor"), "30000");
  }
  return account;
}

async function calculate(name = farm.name) {
  const account = await answerCredit(name);
  await userEvent.click(account.getByRole("button", { name: "Calcular" }));
  return account;
}

beforeEach(() => {
  serveAccounts([anAccount(), aCashBox()]);
});

afterEach(() => clearActiveCompanyId());

describe("CardPreviewPage", () => {
  it("shows the figures of each account and says that it only reads", async () => {
    const { sent } = servePreview(() => [{ ...farm, dashboard_cards: 1 }, old]);
    renderPage(<CardPreviewPage />);

    const account = await block();
    expect(sent).toEqual([{}]);
    expect(screen.getByText("Isto é só uma simulação. Nada é convertido nem salvo.")).toBeInTheDocument();
    expect(screen.getByText(/^Hoje: Saldo das contas R\$\s9\.600,00 · A pagar em aberto R\$\s5\.000,00$/)).toBeInTheDocument();
    expect(screen.getByText(/^Duas contas do mesmo cartão físico viram dois cartões/)).toBeInTheDocument();
    expect(account.getAllByText(/^Deve R\$\s400,00$/)).toHaveLength(2);
    expect(account.getByText("09/2026")).toBeInTheDocument();
    expect(account.getByText("01/10/2026")).toBeInTheDocument();
    expect(account.getByText(/^3 compras · R\$\s500,00$/)).toBeInTheDocument();
    expect(account.getByText(/^2 pagamentos de fatura · R\$\s400,00$/)).toBeInTheDocument();
    expect(account.getByText("1 cartão de painel usa o saldo deste cartão e vai pedir ajuste.")).toBeInTheDocument();
    expect(account.queryByText(/a decidir/)).not.toBeInTheDocument();
    expect((await block(old.name)).getByText("Nenhum")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /convert/i })).not.toBeInTheDocument();
  });

  it("asks nothing more for a card that stays or belongs to someone else", async () => {
    const { sent } = servePreview(() => [farm]);
    renderPage(<CardPreviewPage />);
    const account = await block();

    await userEvent.click(account.getByRole("radio", { name: "Deixar como está" }));
    expect(account.getByText("Nada muda nesta conta.")).toBeInTheDocument();
    expect(account.getByText(/^3 compras/)).toBeInTheDocument();
    await userEvent.click(account.getByRole("radio", { name: "Cartão de outra pessoa" }));

    expect(account.getByText(/^Nada é convertido para este cartão\./)).toBeInTheDocument();
    expect(account.getByText("5 lançamentos desde 01/10/2026")).toBeInTheDocument();
    expect(account.queryByText(/compras/)).not.toBeInTheDocument();
    expect(account.queryByRole("button", { name: "Calcular" })).not.toBeInTheDocument();
    expect(sent).toHaveLength(1);
  });

  it("calculates one account, compares it with today and moves the focus to the outcome", async () => {
    setActiveCompanyId(aCompany().id);
    const { sent, companies } = servePreview(() => [farm, old]);
    renderPage(<CardPreviewPage />);
    const account = await calculate();

    await waitFor(() =>
      expect(account.getByRole("heading", { name: "Este cartão pode ser convertido. Nada foi mudado." })).toHaveFocus(),
    );
    expect(sent[1]).toEqual({
      cards: [
        {
          account_id: CARD_ID,
          kind: "credit",
          credit: {
            bank_account_id: ACCOUNT_ID,
            brand: "Visa",
            last_digits: "1234",
            closing_day: 20,
            due_day: 30,
            opening: [{ month: "2026-10", amount: 30_000 }],
          },
        },
      ],
    });
    expect(companies).toEqual([aCompany().id, aCompany().id]);
    const compare = within(account.getByRole("table", { name: "Hoje e com faturas" }));
    expect(compare.getByRole("row", { name: /^Saldo das contas R\$\s9\.600,00 R\$\s10\.000,00$/ })).toBeInTheDocument();
    expect(compare.getByRole("row", { name: /^A pagar em aberto R\$\s5\.000,00 R\$\s5\.400,00$/ })).toBeInTheDocument();
    expect(account.getByText("2 faturas · 4 lançamentos")).toBeInTheDocument();
    expect(account.getByRole("table", { name: "Faturas que seriam criadas" })).toBeInTheDocument();
    expect(account.getByText("Pagaria a fatura de 11/2026")).toBeInTheDocument();
  });

  it("dims the result when the answer changes, and clears the notice when it goes back", async () => {
    servePreview(() => [farm]);
    renderPage(<CardPreviewPage />);
    const account = await calculate();
    await account.findByRole("table", { name: "Hoje e com faturas" });

    await userEvent.type(account.getByLabelText("Bandeira"), "x");
    expect(account.getByText("Os dados mudaram. Calcule de novo.")).toBeInTheDocument();
    await userEvent.type(account.getByLabelText("Bandeira"), "{Backspace}");
    expect(account.queryByText("Os dados mudaram. Calcule de novo.")).not.toBeInTheDocument();
  });

  it.each([
    ["the account", { movements: 6, balance: -41_000 }, {}],
    ["the company's totals", {}, { accounts_balance: 950_000 }],
  ])("dims the result when %s changes after it", async (_what, change, totals) => {
    servePreview(() => [farm, old]);
    const { queryClient } = renderPage(<CardPreviewPage />);
    const account = await calculate();
    await account.findByRole("table", { name: "Hoje e com faturas" });
    await act(() => queryClient.refetchQueries());
    expect(account.queryByText("Os dados mudaram. Calcule de novo.")).not.toBeInTheDocument();

    server.use(
      http.post("/card-accounts/preview", ({ response }) => {
        const { data } = cardAccountsPreviewOf([{ ...farm, ...change }, old]);
        return response(200).json({ data: { ...data, ...totals } });
      }),
    );
    await act(() => queryClient.refetchQueries());

    expect(await account.findByText("Os dados mudaram. Calcule de novo.")).toBeInTheDocument();
  });

  it("says what is missing of the starting debt without blocking", async () => {
    servePreview(() => [farm]);
    renderPage(<CardPreviewPage />);
    const account = await block();
    await userEvent.click(account.getByRole("radio", { name: "Cartão de crédito da companhia" }));

    expect(account.getByText(/^O que já era devido antes de 01\/10\/2026: R\$\s300,00$/)).toBeInTheDocument();
    expect(account.getByRole("button", { name: "Calcular" })).toBeEnabled();
    const amount = account.getByLabelText("Valor");
    await userEvent.type(amount, "10000");
    expect(account.getAllByText(/^Falta informar R\$\s200,00$/)).toHaveLength(1);
    await userEvent.tab();
    expect(account.getAllByText(/^Falta informar R\$\s200,00$/)).toHaveLength(2);
    await userEvent.type(amount, "100000");
    expect(account.getByText(/^Passou R\$\s700,00$/)).toBeInTheDocument();
  });

  it("says that an account started with money in it, with no rows to fill in", async () => {
    servePreview(() => [{ ...farm, starting_debt: -2_500 }]);
    renderPage(<CardPreviewPage />);
    const account = await block();
    await userEvent.click(account.getByRole("radio", { name: "Cartão de crédito da companhia" }));

    expect(account.getByText(/^Esta conta começou com R\$\s25,00 a favor\.$/)).toBeInTheDocument();
    expect(account.queryByRole("button", { name: "Adicionar fatura" })).not.toBeInTheDocument();
  });

  it("asks for every field before it sends", async () => {
    serveAccounts([anAccount(), anAccount({ id: OLD_ID, name: "Banco do Brasil" })]);
    const { sent } = servePreview(() => [farm]);
    renderPage(<CardPreviewPage />);
    const account = await block();
    await userEvent.click(account.getByRole("radio", { name: "Cartão de crédito da companhia" }));
    await userEvent.click(account.getByRole("button", { name: "Calcular" }));

    expect(await account.findByText("Escolha a conta que paga a fatura.")).toBeInTheDocument();
    expect(account.getByText("Informe a bandeira do cartão.")).toBeInTheDocument();
    expect(account.getByText("Informe os 4 últimos dígitos do cartão.")).toBeInTheDocument();
    expect(account.getAllByText("Informe um dia de 1 a 31.")).toHaveLength(2);
    expect(account.getByText("Informe o mês.")).toBeInTheDocument();
    expect(account.getByText("Informe o valor.")).toBeInTheDocument();
    expect(sent).toHaveLength(1);
  });

  it("lists every blocker, without the comparison, and leads to what to check", async () => {
    const undecided = {
      payments: { amount: 40_000, count: 202 },
      undecided: { amount: 1_000, count: 201 },
      undecided_movements: [
        {
          amount: 1_000,
          description: "Estorno da loja",
          direction: "in",
          occurred_on: "2026-10-05",
          reason: "income",
          transaction_id: OLD_ID,
        },
      ],
    };
    servePreview(
      () => [{ ...farm, ...undecided }],
      () => ({
        conversion: aCardAccountConversion({
          convertible: false,
          blockers: ["undecided", "starting_credit", "credit_left", "difference", "new_one"],
          credit_left: 700,
          difference: 1_200,
        }),
      }),
    );
    renderPage(<CardPreviewPage />);
    const account = await calculate();

    await account.findByRole("heading", { name: "Este cartão ainda não pode ser convertido. Nada foi mudado." });
    expect(account.queryByRole("table", { name: "Hoje e com faturas" })).not.toBeInTheDocument();
    expect(account.getByText("Prévia incompleta")).toBeInTheDocument();
    expect(account.getByText("A conta começou com dinheiro a favor.")).toBeInTheDocument();
    expect(account.getByText(/crédito de R\$\s7,00\./)).toBeInTheDocument();
    expect(account.getByText(/diferença de R\$\s12,00\./)).toBeInTheDocument();
    expect(account.getByText(/impedimento que esta tela não reconhece/)).toBeInTheDocument();

    await userEvent.click(account.getByRole("button", { name: "Conferir" }));
    expect(account.getByLabelText("Fatura que fecha em")).toHaveFocus();
    await userEvent.click(account.getByRole("button", { name: "Ver movimentos" }));
    expect(account.getByRole("button", { name: "Ver movimentos a decidir" })).toHaveFocus();
    const list = within(account.getByRole("table", { name: "Movimentos a decidir" }));
    expect(list.getByText("Receita lançada à mão")).toBeInTheDocument();
    expect(account.getByText("Mostrando os 1 primeiros de 201.")).toBeInTheDocument();
    expect(account.getByText("Mostrando os 2 primeiros de 202.")).toBeInTheDocument();
    expect(account.getByRole("link", { name: "Ver no extrato" })).toHaveAttribute(
      "href",
      `/financeiro/lancamentos?conta=${CARD_ID}&periodo=personalizado&de=2026-10-01&ate=${todayInBrasilia()}`,
    );
  });

  it("ends the statement at the newest movement when it is dated in the future", () => {
    const movement = { amount: 100, direction: "in", reason: "income" };
    const account = {
      ...old,
      undecided: { amount: 200, count: 2 },
      undecided_movements: [
        { ...movement, description: "Antigo", occurred_on: "2026-10-05", transaction_id: OLD_ID },
        { ...movement, description: "Futuro", occurred_on: "2099-01-15", transaction_id: CARD_ID },
      ],
    };
    renderPage(<UndecidedMovements account={account} open onOpenChange={() => undefined} triggerRef={null} />);
    const href = screen.getByRole("link", { name: "Ver no extrato" }).getAttribute("href");
    expect(href).toMatch(/&ate=2099-01-15$/);
  });

  it("says only what differs when the account has no starting debt", async () => {
    servePreview(
      () => [old],
      () => ({ conversion: aCardAccountConversion({ convertible: false, blockers: ["difference"], difference: 1_200 }) }),
    );
    renderPage(<CardPreviewPage />);
    const account = await calculate(old.name);

    expect(
      await account.findByText(/^As faturas não fecham com o saldo: diferença de R\$\s12,00\.$/),
    ).toBeInTheDocument();
    expect(account.queryByText(/já era devido/)).not.toBeInTheDocument();
    expect(account.queryByRole("button", { name: "Conferir" })).not.toBeInTheDocument();
  });

  it("puts a refused field under the field, named after its account", async () => {
    servePreview(
      () => [farm],
      () => ({ status: 422, body: errorBody("invalid", "Confira a bandeira.", `cards.${CARD_ID}.brand`) }),
    );
    renderPage(<CardPreviewPage />);
    const account = await calculate();

    expect(await account.findByText("Confira a bandeira.")).toBeInTheDocument();
    await waitFor(() => expect(account.getByLabelText("Bandeira")).toHaveFocus());
  });

  it("asks to rename an account whose name holds a card number", async () => {
    servePreview(
      () => [farm],
      () => ({ status: 422, body: errorBody("invalid", "Nome recusado.", `cards.${CARD_ID}.name`) }),
    );
    renderPage(<CardPreviewPage />);
    const account = await calculate();

    expect(await account.findByRole("alert")).toHaveTextContent("O nome desta conta parece ter o número do cartão.");
    expect(account.getByRole("link", { name: "Editar conta" })).toHaveAttribute("href", `/financeiro/contas/${CARD_ID}`);
  });

  it("keeps what was typed when the calculation fails, and tries again", async () => {
    let fails = true;
    servePreview(
      () => [farm],
      () => (fails ? { status: 500, body: errorBody("internal", "Erro.") } : { conversion: aCardAccountConversion() }),
    );
    renderPage(<CardPreviewPage />);
    const account = await calculate();

    expect(await account.findByRole("alert")).toHaveTextContent("Não foi possível calcular. Nada foi mudado.");
    expect(account.getByLabelText("Bandeira")).toHaveValue("Visa");
    fails = false;
    await userEvent.click(account.getByRole("button", { name: "Tentar de novo" }));
    expect(await account.findByRole("table", { name: "Hoje e com faturas" })).toBeInTheDocument();
  });

  it("keeps what was typed when the calculation or a new reading answers 403", async () => {
    servePreview(
      () => [farm],
      () => ({ status: 403, body: errorBody("forbidden", "Sem permissão.") }),
    );
    const { queryClient } = renderPage(<CardPreviewPage />);
    const account = await calculate();

    expect(await account.findByRole("alert")).toHaveTextContent("Sem permissão.");
    await failTheReread(queryClient, "/card-accounts/preview", 403, "post");
    expect(account.getByLabelText("Bandeira")).toHaveValue("Visa");
  });

  it("reads the list again when an account is gone, keeping the answers of the others", async () => {
    let gone = false;
    servePreview(
      () => (gone ? [farm] : [farm, old]),
      () => ({ status: 404, body: errorBody("not_found", "Registro não encontrado.") }),
    );
    renderPage(<CardPreviewPage />);
    const kept = await block();
    await userEvent.click(kept.getByRole("radio", { name: "Deixar como está" }));
    const account = await calculate(old.name);

    expect(await account.findByRole("alert")).toHaveTextContent("Esta conta mudou ou foi removida. Atualize a lista.");
    gone = true;
    await userEvent.click(account.getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.queryByRole("region", { name: old.name })).not.toBeInTheDocument());
    expect(kept.getByRole("radio", { name: "Deixar como está" })).toBeChecked();
    await waitFor(() => expect(screen.getByRole("heading", { level: 1 })).toHaveFocus());
  });

  it("points at the bank account when that is the one removed", async () => {
    servePreview(
      () => [farm],
      () => ({ status: 404, body: errorBody("not_found", "Registro não encontrado.") }),
    );
    renderPage(<CardPreviewPage />);
    const account = await answerCredit();
    serveAccounts([]);
    await userEvent.click(account.getByRole("button", { name: "Calcular" }));

    expect(await account.findByText("Escolha a conta que paga a fatura.")).toBeInTheDocument();
    expect(account.queryByText("Esta conta mudou ou foi removida. Atualize a lista.")).not.toBeInTheDocument();
  });

  it("shows an empty state, a failed load, and refuses who is not an owner", async () => {
    servePreview(() => []);
    const empty = renderPage(<CardPreviewPage />);
    expect(await screen.findByRole("heading", { name: "Nenhum cartão para conferir" })).toBeInTheDocument();
    empty.unmount();

    server.use(
      http.post("/card-accounts/preview", ({ response }) => response(500).json(errorBody("internal", "Erro."))),
    );
    const failed = renderPage(<CardPreviewPage />);
    expect(await screen.findByText("Não foi possível carregar os cartões.")).toBeInTheDocument();
    failed.unmount();

    server.use(
      http.post("/card-accounts/preview", ({ response }) => response(403).json(errorBody("forbidden", "Sem permissão."))),
    );
    const refused = renderPage(<CardPreviewPage />);
    expect(await screen.findByText("Só o dono da companhia pode ver esta tela.")).toBeInTheDocument();
    refused.unmount();

    const { sent } = servePreview(() => [farm]);
    renderPage(<CardPreviewPage />, { membership: restrictedTo("account:read") });
    expect(screen.getByText("Só o dono da companhia pode ver esta tela.")).toBeInTheDocument();
    expect(sent).toHaveLength(0);
  });

  it("says that it is still reading after five seconds", async () => {
    vi.useFakeTimers();
    try {
      server.use(
        http.post("/card-accounts/preview", async ({ response }) => {
          await delay("infinite");
          return response(200).json(cardAccountsPreviewOf([]));
        }),
      );
      renderPage(<CardPreviewPage />);
      expect(screen.getByText("Carregando…")).toBeInTheDocument();
      act(() => vi.advanceTimersByTime(5_000));
      expect(screen.getByText("Ainda lendo. Cartões com muitos anos demoram um pouco.")).toBeInTheDocument();
    } finally {
      vi.useRealTimers();
    }
  });

  it("starts again in another company", async () => {
    const other = aCompany({ id: "01960000-0000-7000-8000-00000000000b", name: "Cerealista B" });
    function InTheActiveCompany() {
      const company = useActiveCompanyId() === other.id ? other : aCompany();
      return (
        <ActiveCompanyProvider value={{ company, membership: { member_id: "m1", role: "owner", permissions: [] } }}>
          <CardPreviewPage />
        </ActiveCompanyProvider>
      );
    }
    setActiveCompanyId(aCompany().id);
    const { companies } = servePreview(() => [farm]);
    renderPage(<InTheActiveCompany />);
    await userEvent.click((await block()).getByRole("radio", { name: "Deixar como está" }));
    act(() => setActiveCompanyId(other.id));

    await waitFor(() => expect(companies).toEqual([aCompany().id, other.id]));
    expect((await block()).getByRole("radio", { name: "Deixar como está" })).not.toBeChecked();
  });

  it("shows the bills as rows on a phone, with the credit of each one", async () => {
    setViewportWidth(360);
    const conversion = aCardAccountConversion();
    conversion.bills[0] = { ...conversion.bills[0], credit_in: 500, credit_out: 200 };
    servePreview(
      () => [farm],
      () => ({ conversion }),
    );
    renderPage(<CardPreviewPage />);
    const account = await calculate();

    const bills = within(await account.findByRole("list", { name: "Faturas que seriam criadas" }));
    expect(bills.getByText(/^Crédito recebido R\$\s5,00$/)).toBeInTheDocument();
    expect(bills.getByText(/^Sobra para a próxima R\$\s2,00$/)).toBeInTheDocument();
  });
});
