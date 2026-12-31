import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { AccountDetail as Account } from "../api/accounts";
import { ACCOUNT_ID, ACCOUNT_TOTALS, anAccount } from "../test/factories";
import { renderPage } from "../test/helpers";
import { AccountEditPage } from "./account-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 90_000 });
configure({ asyncUtilTimeout: 5_000 });

const sicredi: Account = {
  ...anAccount({
    name: "Sicredi PJ",
    opening_balance: 81_200_000,
    opening_on: "2026-01-01",
    balance: 95_123_000,
    has_transactions: true,
  }),
  first_transaction_on: "2026-10-10",
};

const member = restrictedTo("account:read", "account:update");

function listed(account: Account) {
  return Object.fromEntries(
    Object.entries(account).filter(([key]) => key !== "first_transaction_on"),
  ) as Omit<Account, "first_transaction_on">;
}

function serve(account: () => Account, patch?: (body: unknown) => Response | null) {
  const bodies: unknown[] = [];
  const detailReads = { count: 0 };
  server.use(
    http.get("/accounts/{id}", ({ response }) => {
      detailReads.count += 1;
      return response(200).json({ data: account() });
    }),
    http.get("/accounts", ({ response }) =>
      response(200).json({
        data: [listed(account())],
        meta: { page: 1, per_page: 100, total: 1, totals: ACCOUNT_TOTALS },
      }),
    ),
    http.patch("/accounts/{id}", async ({ request, response }) => {
      const body = await request.json();
      bodies.push(body);
      const answer = patch?.(body);
      if (answer) return answer as never;
      return response(200).json({ data: { ...account(), ...(body as object) } });
    }),
  );
  return Object.assign(bodies, { detailReads });
}

async function retype(field: HTMLElement, text: string) {
  await userEvent.clear(field);
  await userEvent.type(field, text);
}

async function openPage(membership?: ReturnType<typeof restrictedTo>) {
  renderPage(<AccountEditPage id={ACCOUNT_ID} />, membership ? { membership } : {});
  await screen.findByRole("heading", { level: 1, name: "Sicredi PJ" });
}

describe("Corrigir a abertura (finance-entry-correction S3)", () => {
  beforeEach(() => resetNavigation());

  it("AC-25: the owner corrects the opening balance after seeing its effect, and nothing else is sent", async () => {
    const bodies = serve(() => sicredi);
    const success = vi.spyOn(notify, "success");
    await openPage();

    expect(screen.getByText("O tipo não muda depois do primeiro lançamento.")).toBeInTheDocument();
    const balance = screen.getByRole("textbox", { name: "Saldo inicial" });
    expect(balance).toHaveAccessibleDescription(
      /Corrigir o saldo inicial muda o saldo atual e o saldo depois de cada lançamento pela mesma diferença\. Nenhum lançamento ou baixa muda\./,
    );
    await retype(balance, "43700");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    const confirm = await screen.findByRole("alertdialog", { name: "Corrigir a abertura de Sicredi PJ?" });
    expect(confirm).toHaveTextContent("Saldo inicial R$ 812.000,00 → passa para R$ 437,00");
    expect(confirm).toHaveTextContent("Saldo atual R$ 951.230,00 → passa para R$ 139.667,00");
    expect(confirm).toHaveTextContent("O saldo depois de cada lançamento cai R$ 811.563,00.");
    expect(confirm).toHaveTextContent("Nenhum lançamento ou baixa muda.");
    expect(within(confirm).getByRole("button", { name: "Cancelar" })).toHaveFocus();
    expect([...bodies]).toEqual([]);

    await userEvent.click(within(confirm).getByRole("button", { name: "Corrigir abertura" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/financeiro/contas"));
    expect([...bodies]).toEqual([{ opening_balance: 43_700 }]);
    await waitFor(() => expect(bodies.detailReads.count).toBeGreaterThan(1));
    expect(success).toHaveBeenCalledWith("Abertura da conta corrigida.");
  });

  it("sends nothing when the confirmation is cancelled, and asks again on the next Salvar", async () => {
    const bodies = serve(() => sicredi);
    await openPage();
    await retype(screen.getByRole("textbox", { name: "Saldo inicial" }), "43700");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    const confirm = await screen.findByRole("alertdialog");
    await userEvent.click(within(confirm).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect([...bodies]).toEqual([]);
    expect(screen.getByRole("textbox", { name: "Saldo inicial" })).toHaveValue("437,00");

    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Corrigir abertura" }));
    await waitFor(() => expect([...bodies]).toEqual([{ opening_balance: 43_700 }]));
  });

  it("AC-26: limits the opening date to the first lançamento on the screen", async () => {
    const bodies = serve(() => sicredi);
    await openPage();
    const date = screen.getByRole("textbox", { name: "Data do saldo inicial" });
    expect(date).toHaveAccessibleDescription(/Pode ir até 10\/10\/2026, a data do primeiro lançamento\./);

    await retype(date, "11/10/2026");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() =>
      expect(date).toHaveAccessibleDescription(
        /^A data de abertura não pode ficar depois do primeiro lançamento \(10\/10\/2026\)\./,
      ),
    );
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect([...bodies]).toEqual([]);
  });

  it("AC-26: a date-only correction says the balances do not change", async () => {
    const bodies = serve(() => sicredi);
    await openPage();
    await retype(screen.getByRole("textbox", { name: "Data do saldo inicial" }), "15/12/2025");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    const confirm = await screen.findByRole("alertdialog");
    expect(confirm).toHaveTextContent("Data de abertura 01/01/2026 → passa para 15/12/2025");
    expect(confirm).toHaveTextContent("Os saldos não mudam: só a data de abertura.");
    expect(confirm).not.toHaveTextContent("Saldo atual");
    await userEvent.click(within(confirm).getByRole("button", { name: "Corrigir abertura" }));
    await waitFor(() => expect([...bodies]).toEqual([{ opening_on: "2025-12-15" }]));
  });

  it("AC-26: the API's account_has_transactions on opening_on closes the confirmation and goes under the date", async () => {
    const message = "A data de abertura não pode ficar depois do primeiro lançamento (05/10/2026).";
    serve(
      () => sicredi,
      () => new Response(JSON.stringify(errorBody("account_has_transactions", message, "opening_on")), {
        status: 422,
        headers: { "Content-Type": "application/json" },
      }),
    );
    await openPage();
    const date = screen.getByRole("textbox", { name: "Data do saldo inicial" });
    await retype(date, "08/10/2026");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Corrigir abertura" }));

    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await waitFor(() => expect(date).toHaveAccessibleDescription(new RegExp(`^${message.replace(/[().]/g, "\\$&")}`)));
    expect(date).toHaveValue("08/10/2026");
    expect(router.push).not.toHaveBeenCalled();
  });

  it("AC-27: a member who is not the owner sees the opening locked with the reason and never sends it", async () => {
    const bodies = serve(() => sicredi);
    await openPage(member);
    expect(screen.queryByRole("textbox", { name: "Saldo inicial" })).not.toBeInTheDocument();
    expect(
      screen.getByText("Depois do primeiro lançamento, só o dono da companhia pode corrigir o saldo inicial e a data."),
    ).toBeInTheDocument();
    await retype(screen.getByRole("textbox", { name: "Nome" }), "Sicredi PJ 2");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect([...bodies]).toEqual([{ name: "Sicredi PJ 2" }]));
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  it("AC-27: a 403 on the opening (the account got a lançamento meanwhile) shows the reason and Atualizar locks it", async () => {
    let account: Account = { ...sicredi, has_transactions: false, first_transaction_on: null };
    const message = "Só o dono pode corrigir o saldo inicial ou a data de abertura de uma conta com lançamentos.";
    serve(
      () => account,
      () => {
        account = sicredi;
        return new Response(JSON.stringify(errorBody("forbidden", message)), {
          status: 403,
          headers: { "Content-Type": "application/json" },
        });
      },
    );
    await openPage(member);
    await retype(screen.getByRole("textbox", { name: "Saldo inicial" }), "43700");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(message);
    expect(alert).toHaveTextContent(
      "Depois do primeiro lançamento, só o dono da companhia pode corrigir o saldo inicial e a data.",
    );
    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.queryByRole("textbox", { name: "Saldo inicial" })).not.toBeInTheDocument());
  });

  it("a 403 that is not about the opening shows only the API's message", async () => {
    const message = "Você não tem permissão para esta ação.";
    serve(
      () => sicredi,
      () =>
        new Response(JSON.stringify(errorBody("forbidden", message)), {
          status: 403,
          headers: { "Content-Type": "application/json" },
        }),
    );
    await openPage(member);
    await retype(screen.getByRole("textbox", { name: "Nome" }), "Sicredi PJ 2");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(message);
    expect(alert).not.toHaveTextContent("só o dono da companhia");
  });

  it("reads the account again after the API refuses the date, so the limit on the screen follows", async () => {
    let account = sicredi;
    const message = "A data de abertura não pode ficar depois do primeiro lançamento (05/10/2026).";
    serve(
      () => account,
      () => {
        account = { ...sicredi, first_transaction_on: "2026-10-05" };
        return new Response(JSON.stringify(errorBody("account_has_transactions", message, "opening_on")), {
          status: 422,
          headers: { "Content-Type": "application/json" },
        });
      },
    );
    await openPage();
    const date = screen.getByRole("textbox", { name: "Data do saldo inicial" });
    await retype(date, "08/10/2026");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Corrigir abertura" }));
    await waitFor(() => expect(screen.getByText("Pode ir até 05/10/2026, a data do primeiro lançamento.")).toBeInTheDocument());
  });

  it("before the first lançamento, account:update edits the opening as before, with no confirmation", async () => {
    const bodies = serve(() => ({ ...sicredi, has_transactions: false, first_transaction_on: null }));
    await openPage(member);
    await retype(screen.getByRole("textbox", { name: "Saldo inicial" }), "43700");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect([...bodies]).toEqual([{ opening_balance: 43_700 }]));
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });
});

describe("The opening of an account with closed months (period-close AC-15)", () => {
  beforeEach(() => resetNavigation());

  const CLOSED_MONTHS = "Esta conta tem meses fechados. Um dono precisa reabrir a conta para mudar o saldo de abertura.";
  const closedAccount: Account = { ...sicredi, last_closed_month: "2026-09" };

  function periodClosed(message: string, details: Record<string, unknown>) {
    return Response.json({ error: { code: "period_closed", message, ...details } }, { status: 422 });
  }

  it.each([
    ["the owner", undefined, closedAccount],
    ["a member, before the first lançamento", member, { ...closedAccount, has_transactions: false, first_transaction_on: null }],
  ])("shows %s the values and the reason instead of the fields, and still saves the name", async (_who, membership, account) => {
    const bodies = serve(() => account);
    await openPage(membership);

    expect(screen.getByText(CLOSED_MONTHS)).toBeInTheDocument();
    expect(screen.getByText("R$ 812.000,00")).toBeInTheDocument();
    expect(screen.getByText("01/01/2026")).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Saldo inicial" })).not.toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Data do saldo inicial" })).not.toBeInTheDocument();
    await retype(screen.getByRole("textbox", { name: "Nome" }), "Sicredi PJ 2");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect([...bodies]).toEqual([{ name: "Sicredi PJ 2" }]));
  });

  it.each([
    ["after the confirmation", sicredi],
    ["saved without a confirmation", { ...sicredi, has_transactions: false, first_transaction_on: null }],
  ])("takes the fields away when a month was closed while the page was open, with the focus on the reason, and keeps the typed name: %s", async (_how, opened) => {
    let account: Account = opened;
    const bodies = serve(
      () => account,
      () => {
        if (account === closedAccount) return null;
        account = closedAccount;
        return periodClosed("O mês 09/2026 desta conta está fechado.", {
          scope: "account",
          month: "2026-09",
          account_id: ACCOUNT_ID,
        });
      },
    );
    await openPage();
    expect(screen.queryByText(CLOSED_MONTHS)).not.toBeInTheDocument();
    await retype(screen.getByRole("textbox", { name: "Nome" }), "Sicredi PJ 2");
    await retype(screen.getByRole("textbox", { name: "Saldo inicial" }), "43700");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    if (opened.has_transactions) {
      await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Corrigir abertura" }));
    }

    await waitFor(() => expect(screen.getByText(CLOSED_MONTHS)).toHaveFocus());
    await waitFor(() => expect(screen.getByRole("button", { name: "Salvar" })).toBeEnabled());
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Saldo inicial" })).not.toBeInTheDocument();
    expect(screen.getByText(CLOSED_MONTHS)).toHaveFocus();
    expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue("Sicredi PJ 2");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/financeiro/contas"));
    expect([...bodies]).toEqual([{ name: "Sicredi PJ 2", opening_balance: 43_700 }, { name: "Sicredi PJ 2" }]);
  });

  it("puts a closed month of the company under the date, and keeps the fields and what was typed", async () => {
    const message = "O mês 09/2026 está fechado no financeiro. Escolha uma data de um mês aberto.";
    serve(
      () => ({ ...sicredi, has_transactions: false, first_transaction_on: null }),
      () => periodClosed(message, { scope: "month", month: "2026-09" }),
    );
    await openPage();
    await retype(screen.getByRole("textbox", { name: "Saldo inicial" }), "43700");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    const date = screen.getByRole("textbox", { name: "Data do saldo inicial" });
    await waitFor(() => expect(date).toHaveAccessibleDescription(new RegExp(`^${message}`)));
    await waitFor(() => expect(date).toHaveFocus());
    expect(screen.getByRole("textbox", { name: "Saldo inicial" })).toHaveValue("437,00");
    expect(router.push).not.toHaveBeenCalled();
  });
});
