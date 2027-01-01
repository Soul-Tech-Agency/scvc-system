import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { server } from "@/test/msw/server";
import { createTestQueryClient, renderInCompany, restrictedTo } from "@/test/render";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";

import { periodCloseKeys } from "../api/keys";
import { setViewportWidth } from "@/test/match-media";

import { renderPage } from "@/features/finance/test/helpers";

import {
  ACCOUNT_ID,
  MONTH,
  aMatch,
  aMatchedReconciliation,
  aMonthDetail,
  aReconciliation,
  aSampleLine,
  aSyntheticLine,
  aSystemRow,
  sampleOfxFile,
} from "../test/factories";
import { apiError, failWith, closeHttp, serveMonth, serveMovements, serveReconciliation, serveUpload } from "../test/serve";
import { ReconciliationPage } from "./reconciliation-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const FEE_TX = aSystemRow().transaction_id;

function nb(value: string): string {
  return value.replace(/R\$ /g, "R$\u00a0");
}

function text(element: Element | null | undefined): string {
  return (element?.textContent ?? "").replace(/ /g, " ");
}

afterEach(() => {
  vi.restoreAllMocks();
});

function serveDefaults(read: () => ReturnType<typeof aReconciliation>) {
  serveMonth(() => aMonthDetail());
  serveMovements();
  return serveReconciliation(read);
}

describe("ReconciliationPage", () => {
  it("shows the figures, both lists, and the reason the close is disabled (AC-7, AC-11)", async () => {
    serveDefaults(() => aReconciliation());
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);

    expect(await screen.findByRole("heading", { level: 1, name: "Sicredi Principal · julho de 2026" })).toBeInTheDocument();
    expect(screen.getByText("Extrato enviado em 03/08/2026 por Ana · 1 lançamento")).toBeInTheDocument();
    expect(screen.getByText("Saldo do extrato em 31/07/2026")).toBeInTheDocument();
    expect(screen.getByText("Do arquivo")).toBeInTheDocument();
    expect(screen.getByText("Saldos iguais")).toBeInTheDocument();
    expect(screen.getByRole("table", { name: "Lançamentos do extrato que faltam no sistema" })).toBeInTheDocument();
    expect(screen.getByText("CESTA DE RELACIONAMENTO")).toBeInTheDocument();
    expect(screen.getByText("Manual · Tarifas")).toBeInTheDocument();
    const close = screen.getByRole("button", { name: "Fechar Sicredi Principal em 07/2026" });
    expect(close).toBeDisabled();
    expect(close).toHaveAccessibleDescription("Ainda há 2 diferenças.");
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("sums the selection, explains unequal totals, and matches equal ones (AC-8)", async () => {
    let data = aReconciliation({
      missing_in_system: [aSampleLine(), aSyntheticLine()],
      missing_in_statement: [aSystemRow(), aSystemRow({ transaction_id: "t2", amount_cents: 100000, description: "Venda" })],
    });
    serveDefaults(() => data);
    let body: unknown = null;
    server.use(
      closeHttp.post("/accounts/{id}/reconciliations/{month}/matches", async ({ request, response }) => {
        body = await request.json();
        data = aReconciliation({
          missing_in_system: [aSyntheticLine()],
          missing_in_statement: [aSystemRow({ transaction_id: "t2", amount_cents: 100000, description: "Venda" })],
          matched: [aMatch({ kind: "manual", created_by_name: "Ana", created_at: "2026-08-04T12:00:00Z" })],
        });
        return response(201).json({ data });
      }),
    );
    const success = vi.spyOn(notify, "success");
    const user = userEvent.setup();
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);

    await user.click(await screen.findByRole("checkbox", { name: nb("Selecionar 12/07/2026, R$ 1.200,00") }));
    await user.click(screen.getByRole("checkbox", { name: nb("Selecionar 27/07/2026, R$ 1.000,00") }));
    const bar = screen.getByRole("region", { name: "Conciliação da seleção" });
    expect(text(bar)).toContain("Os valores não batem: extrato R$ 1.200,00, sistema R$ 1.000,00.");
    const button = within(bar).getByRole("button", { name: "Conciliar" });
    expect(button).toHaveAttribute("aria-disabled", "true");
    expect(button).toHaveAccessibleDescription(nb("Os valores não batem: extrato R$ 1.200,00, sistema R$ 1.000,00."));
    await user.click(button);

    await user.click(screen.getByRole("checkbox", { name: nb("Selecionar 12/07/2026, R$ 1.200,00") }));
    await user.click(screen.getByRole("checkbox", { name: nb("Selecionar 27/07/2026, R$ 1.000,00") }));
    for (const box of screen.getAllByRole("checkbox", { name: nb("Selecionar 27/07/2026, −R$ 47,00") })) {
      await user.click(box);
    }
    await user.click(within(screen.getByRole("region", { name: "Conciliação da seleção" })).getByRole("button", { name: "Conciliar" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Conciliado."));
    expect(body).toEqual({ line_ids: [aSampleLine().id], transaction_ids: [aSystemRow().transaction_id] });
    expect(screen.queryByRole("region", { name: "Conciliação da seleção" })).not.toBeInTheDocument();
    expect(
      screen.getByText("Conciliado: 1 linha do extrato com 1 lançamento. Diferença R$ 0,00.", { normalizer: (value) => value.replace(/ /g, " ") }),
    ).toBeInTheDocument();
    await waitFor(() =>
      expect(document.activeElement).toBe(screen.getByRole("checkbox", { name: nb("Selecionar 12/07/2026, R$ 1.200,00") })),
    );
  });

  it("shows the suggestions and selects the line with its candidates", async () => {
    serveDefaults(() =>
      aReconciliation({
        missing_in_system: [aSyntheticLine({ suggestions: ["t2", "t3"] })],
        missing_in_statement: [
          aSystemRow({ transaction_id: "t2", amount_cents: 120000, occurred_on: "2026-07-11" }),
          aSystemRow({ transaction_id: "t3", amount_cents: 120000, occurred_on: "2026-07-13" }),
        ],
      }),
    );
    const user = userEvent.setup();
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    expect(await screen.findByText("Sugestão: 2 lançamentos")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Ver" }));
    expect(screen.getByRole("checkbox", { name: nb("Selecionar 11/07/2026, R$ 1.200,00") })).toBeChecked();
    expect(screen.getByRole("checkbox", { name: nb("Selecionar 13/07/2026, R$ 1.200,00") })).toBeChecked();
  });

  it("shows everything matched and lets the owner close (AC-11, AC-13)", async () => {
    let data = aMatchedReconciliation();
    serveDefaults(() => data);
    server.use(
      closeHttp.post("/accounts/{id}/period-closes", ({ response }) => {
        data = aMatchedReconciliation({
          state: "closed",
          close: {
            id: "c1",
            account_id: ACCOUNT_ID,
            month: MONTH,
            closed_at: "2026-08-04T12:00:00Z",
            closed_by_name: "Magno",
            system_balance_cents: 43700,
            compared_balance_cents: 43700,
            compared_source: "ledger",
            month_closed: true,
          },
        });
        if (!data.close) throw new Error("no close");
        return response(201).json({ data: data.close });
      }),
    );
    const success = vi.spyOn(notify, "success");
    const user = userEvent.setup();
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);

    expect(await screen.findByText("Tudo conciliado. Saldos iguais.")).toBeInTheDocument();
    expect(screen.getByText("Automática")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Fechar Sicredi Principal em 07/2026" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Fechar Sicredi Principal em 07/2026?" });
    expect(text(dialog)).toContain("Saldo do sistema e do extrato: R$ 437,00.");
    expect(text(dialog)).toContain("Esta é a última conta aberta: o mês 07/2026 também fecha e trava notas fiscais, compras, vendas, contas sem pagamento, valores não cobrados, contas pagas por outra pessoa, pagamentos entre companhias, folha e pagamentos a funcionários. Lance antes as contas e os salários que faltam.");
    expect(text(dialog)).toContain("O mês fechado ainda não trava o estoque.");
    await user.click(within(dialog).getByRole("button", { name: "Fechar conta" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Conta fechada. O mês 07/2026 também foi fechado."));
    expect(await screen.findByText("Fechada em 04/08/2026 por Magno.")).toBeInTheDocument();
    expect(
      screen.getByText("A conta Sicredi Principal está fechada em 07/2026. Para lançar ou corrigir nesse mês, o dono precisa reabrir a conta."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Desfazer conciliação" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Reabrir" })).toBeInTheDocument();
  });

  it("says where to look when nothing is missing and the balances still differ", async () => {
    serveDefaults(() =>
      aMatchedReconciliation({
        balances: { as_of: "2026-07-31", statement_cents: 43_700, system_cents: 42_500, difference_cents: 1_200 },
        can_close: { ok: false, reason: "period_not_reconciled", differences: 0, difference_cents: 1_200, month: null },
      }),
    );
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    expect(
      await screen.findByText("Confira o saldo do extrato, o saldo inicial da conta e os lançamentos de meses anteriores."),
    ).toBeInTheDocument();
    expect(screen.getByText("Nada falta no sistema.")).toBeInTheDocument();
  });

  it("tells a clerk that the owner closes", async () => {
    serveDefaults(() => aMatchedReconciliation());
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />, {
      membership: restrictedTo("bank_statement:reconcile", "transaction:read", "account:read"),
    });
    expect(await screen.findByText("Falta o dono fechar.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Fechar Sicredi/ })).not.toBeInTheDocument();
  });

  it("asks for the read permissions a reconciler lacks, once (F1, m3)", () => {
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />, {
      membership: restrictedTo("bank_statement:reconcile"),
    });
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
    expect(
      screen.getAllByText("Para conciliar, você também precisa ver lançamentos e contas. Peça a um dono da companhia."),
    ).toHaveLength(1);
    expect(screen.queryByText("Peça a um dono da companhia para liberar o acesso.")).not.toBeInTheDocument();
  });

  it("does not open for a member who only uploads", () => {
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />, {
      membership: restrictedTo("bank_statement:create"),
    });
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("asks for the statement when there is none (AC-1)", async () => {
    serveDefaults(() => aReconciliation({ statement: null, missing_in_system: [], missing_in_statement: [] }));
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    expect(await screen.findByRole("heading", { name: "Envie o extrato de julho de 2026" })).toBeInTheDocument();
    expect(
      screen.getByText("Use o arquivo OFX do banco. O sistema compara com os lançamentos da conta e mostra o que falta."),
    ).toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: "Enviar extrato" })).toHaveLength(2);
  });

  it("uploads the masked sample and shows the counts once (AC-1, AC-5)", async () => {
    serveDefaults(() => aReconciliation({ statement: null, missing_in_system: [], missing_in_statement: [] }));
    serveUpload(() => ({
      status: 201,
      body: { data: aReconciliation(), replaced: false, lines_read: 1, auto_matched: 0, dropped_matches: [], duplicates: 1 },
    }));
    const success = vi.spyOn(notify, "success");
    const user = userEvent.setup();
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    await screen.findByRole("heading", { name: "Envie o extrato de julho de 2026" });
    await user.click(screen.getAllByRole("button", { name: "Enviar extrato" })[0] as HTMLElement);
    const dialog = await screen.findByRole("dialog", { name: "Enviar extrato" });
    expect(within(dialog).getByText("Sicredi Principal · julho de 2026")).toBeInTheDocument();
    expect(
      within(dialog).getByText("Arquivo OFX do banco, até 2 MB e 5.000 lançamentos, de uma só conta."),
    ).toBeInTheDocument();
    expect(within(dialog).getByLabelText("Arquivo do extrato")).toHaveAttribute("accept", ".ofx");
    expect(within(dialog).queryByRole("checkbox")).not.toBeInTheDocument();
    await user.upload(within(dialog).getByLabelText("Arquivo do extrato"), sampleOfxFile());
    await user.click(within(dialog).getByRole("button", { name: "Enviar extrato" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Extrato enviado."));
    expect(
      await screen.findByText("1 lançamento lido · 0 conciliados sozinhos 1 lançamento repetido no arquivo foi ignorado."),
    ).toBeInTheDocument();
  });

  it("shows the refusals inside the upload dialog and keeps the file (AC-2)", async () => {
    serveDefaults(() => aReconciliation());
    serveUpload(() => ({
      status: 422,
      body: apiError("statement_wrong_account", "O extrato é de outra conta (banco 748, agência 0101, conta 12345-6)."),
    }));
    const user = userEvent.setup();
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Substituir extrato" }));
    const dialog = await screen.findByRole("dialog", { name: "Enviar extrato" });
    expect(
      within(dialog).getByText(
        "Este extrato troca o que já foi enviado. As conciliações feitas à mão continuam quando a linha for a mesma no novo arquivo.",
      ),
    ).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Substituir extrato" }));
    expect(await within(dialog).findByText("Escolha o arquivo do extrato.")).toBeInTheDocument();
    await user.upload(within(dialog).getByLabelText("Arquivo do extrato"), sampleOfxFile());
    await user.click(within(dialog).getByRole("button", { name: "Substituir extrato" }));
    expect(
      await within(dialog).findByText("O extrato é de outra conta (banco 748, agência 0101, conta 12345-6)."),
    ).toBeInTheDocument();
    expect(within(dialog).getAllByText(/sicredi-2026-07-single-fee\.ofx/).length).toBeGreaterThan(0);
  });

  it("refuses a file that is not OFX before sending", async () => {
    serveDefaults(() => aReconciliation());
    const user = userEvent.setup({ applyAccept: false });
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Substituir extrato" }));
    const dialog = await screen.findByRole("dialog", { name: "Enviar extrato" });
    await user.upload(within(dialog).getByLabelText("Arquivo do extrato"), new File(["a;b"], "extrato.csv"));
    expect(await within(dialog).findByText("Use o arquivo OFX, com final .ofx.")).toBeInTheDocument();
  });

  it("asks for the typed balance and saves it (AC-10)", async () => {
    let data = aReconciliation({
      statement: { ...aReconciliation().statement!, balance_source: null },
      balances: { as_of: "2026-07-31", statement_cents: null, system_cents: 43700, difference_cents: null },
    });
    serveDefaults(() => data);
    let body: unknown = null;
    server.use(
      closeHttp.put("/accounts/{id}/statements/{month}/balance", async ({ request, response }) => {
        body = await request.json();
        data = aReconciliation({
          statement: { ...aReconciliation().statement!, balance_source: "typed", balance_typed_by_name: "Ana" },
        });
        return response(200).json({ data });
      }),
    );
    const user = userEvent.setup();
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    expect(
      await screen.findByText("O extrato não traz o saldo de 31/07/2026. Digite o saldo impresso no extrato."),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Salvar saldo" }));
    expect(await screen.findByText("Informe o saldo do extrato.", { selector: "[data-slot='field-error'], p, span" })).toBeInTheDocument();
    await user.type(screen.getByLabelText("Saldo do extrato em 31/07/2026"), "43700");
    await user.click(screen.getByRole("button", { name: "Salvar saldo" }));
    expect(await screen.findByText("Digitado por Ana")).toBeInTheDocument();
    expect(body).toEqual({ balance_cents: 43700 });
  });

  it("undoes a match without confirmation", async () => {
    let data = aMatchedReconciliation({ matched: [aMatch({ kind: "manual", created_by_name: "Ana", created_at: "2026-08-04T12:00:00Z" })] });
    serveDefaults(() => data);
    server.use(
      closeHttp.delete("/accounts/{id}/reconciliations/{month}/matches/{match_id}", ({ response }) => {
        data = aReconciliation();
        return response(200).json({ data });
      }),
    );
    const success = vi.spyOn(notify, "success");
    const user = userEvent.setup();
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    expect(await screen.findByText("por Ana em 04/08")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Desfazer conciliação" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Conciliação desfeita."));
    expect((await screen.findAllByRole("checkbox", { name: nb("Selecionar 27/07/2026, −R$ 47,00") })).length).toBe(2);
    expect(screen.queryByText("Uma conciliação foi desfeita porque o lançamento mudou.")).not.toBeInTheDocument();
  });

  it("shows the lock when a match meets a closed account (AC-16)", async () => {
    serveDefaults(() =>
      aReconciliation({ missing_in_statement: [aSystemRow()], missing_in_system: [aSampleLine()] }),
    );
    failWith("post", "/accounts/{id}/reconciliations/{month}/matches", 422, apiError(
            "period_closed",
            "A conta Sicredi Principal está fechada em 07/2026. Para lançar ou corrigir nesse mês, o dono precisa reabrir a conta.",
          ));
    const user = userEvent.setup();
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    const boxes = await screen.findAllByRole("checkbox", { name: nb("Selecionar 27/07/2026, −R$ 47,00") });
    for (const box of boxes) await user.click(box);
    await user.click(screen.getByRole("button", { name: "Conciliar" }));
    expect(
      await screen.findByRole("alert"),
    ).toHaveTextContent("A conta Sicredi Principal está fechada em 07/2026.");
  });

  it("says once when a refetch finds a match dropped elsewhere (AC-9)", async () => {
    let data = aMatchedReconciliation();
    const served = serveDefaults(() => data);
    const { queryClient } = renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    await screen.findByText("Tudo conciliado. Saldos iguais.");
    data = aReconciliation();
    await queryClient.refetchQueries();
    await waitFor(() => expect(served.requests).toBeGreaterThan(1));
    expect(await screen.findByText("Uma conciliação foi desfeita porque o lançamento mudou.")).toBeInTheDocument();
    data = aReconciliation({ missing_in_system: [] });
    await queryClient.refetchQueries();
    await waitFor(() =>
      expect(screen.queryByText("Uma conciliação foi desfeita porque o lançamento mudou.")).not.toBeInTheDocument(),
    );
  });

  it("closes the dropped-match notice when the person dismisses it (m12)", async () => {
    let data = aMatchedReconciliation();
    serveDefaults(() => data);
    const user = userEvent.setup();
    const { queryClient } = renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    await screen.findByText("Tudo conciliado. Saldos iguais.");
    data = aReconciliation();
    await queryClient.refetchQueries();
    const notice = (await screen.findByText("Uma conciliação foi desfeita porque o lançamento mudou.")).closest("[role='status']");
    await user.click(within(notice as HTMLElement).getByRole("button", { name: "Fechar" }));
    expect(screen.queryByText("Uma conciliação foi desfeita porque o lançamento mudou.")).not.toBeInTheDocument();
  });

  it("closes a cash account by the counted balance (AC-12, AC-35)", async () => {
    serveDefaults(() =>
      aReconciliation({
        account: { id: ACCOUNT_ID, name: "Caixa da balança", kind: "cash" },
        statement_mode: "without_statement",
        statement: null,
        missing_in_system: [],
        missing_in_statement: [],
        balances: { as_of: "2026-07-31", statement_cents: null, system_cents: 1320000, difference_cents: null },
        can_close: { ok: true, reason: null, differences: null, difference_cents: null, month: null },
      }),
    );
    let body: unknown = null;
    server.use(
      closeHttp.post("/accounts/{id}/period-closes", async ({ request, response }) => {
        body = await request.json();
        return response(201).json({
          data: {
            id: "c2",
            account_id: ACCOUNT_ID,
            month: MONTH,
            closed_at: "2026-08-04T12:00:00Z",
            closed_by_name: "Magno",
            system_balance_cents: 1320000,
            compared_balance_cents: 1320000,
            compared_source: "counted",
            month_closed: false,
          },
        });
      }),
    );
    const user = userEvent.setup();
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    expect(await screen.findByText("Sem extrato")).toBeInTheDocument();
    const close = screen.getByRole("button", { name: "Fechar Caixa da balança em 07/2026" });
    expect(close).toHaveAccessibleDescription("Informe o saldo contado.");
    await user.type(screen.getByLabelText("Saldo contado em 31/07/2026"), "1300000");
    expect(close).toHaveAccessibleDescription(
      nb("O saldo contado (R$ 13.000,00) difere do saldo do sistema (R$ 13.200,00). Acerte os lançamentos antes de fechar."),
    );
    await user.clear(screen.getByLabelText("Saldo contado em 31/07/2026"));
    await user.type(screen.getByLabelText("Saldo contado em 31/07/2026"), "1320000");
    expect(close).toBeEnabled();
    await user.click(close);
    const dialog = await screen.findByRole("alertdialog");
    expect(text(dialog)).toContain("Saldo contado e do sistema: R$ 13.200,00.");
    await user.click(within(dialog).getByRole("button", { name: "Fechar conta" }));
    await waitFor(() => expect(body).toEqual({ month: MONTH, counted_balance_cents: 1320000 }));
  });

  it("switches lists with the toggle on a phone", async () => {
    setViewportWidth(360);
    serveDefaults(() => aReconciliation());
    const user = userEvent.setup();
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    expect(await screen.findByRole("button", { name: "No extrato (1)", pressed: true })).toBeInTheDocument();
    expect(screen.queryByRole("table", { name: "Lançamentos do sistema que faltam no extrato" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "No sistema (1)" }));
    expect(screen.getByRole("table", { name: "Lançamentos do sistema que faltam no extrato" })).toBeInTheDocument();
  });

  it("shows not found for a future month", () => {
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month="2999-01" />);
    expect(screen.getByRole("heading", { name: "Registro não encontrado" })).toBeInTheDocument();
  });

  it("explains a one-sided and an n:m selection in the bar and keeps the button focusable (M4)", async () => {
    serveDefaults(() =>
      aReconciliation({
        missing_in_system: [aSampleLine(), aSyntheticLine()],
        missing_in_statement: [aSystemRow(), aSystemRow({ transaction_id: "t2", amount_cents: 120000 })],
      }),
    );
    const user = userEvent.setup();
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    await user.click(await screen.findByRole("checkbox", { name: nb("Selecionar 12/07/2026, R$ 1.200,00") }));
    const bar = screen.getByRole("region", { name: "Conciliação da seleção" });
    expect(text(bar)).toContain("Escolha também um lançamento do sistema.");
    for (const box of screen.getAllByRole("checkbox", { name: nb("Selecionar 27/07/2026, −R$ 47,00") })) await user.click(box);
    await user.click(screen.getByRole("checkbox", { name: nb("Selecionar 27/07/2026, R$ 1.200,00") }));
    expect(text(bar)).toContain("Não dá para conciliar várias com várias.");
    const button = within(bar).getByRole("button", { name: "Conciliar" });
    expect(button).toBeEnabled();
    expect(button).toHaveAttribute("aria-disabled", "true");
    expect(within(bar).getByRole("status")).toBeInTheDocument();
  });

  it("shows the API's refusal of a match in the bar and keeps the selection", async () => {
    serveDefaults(() => aReconciliation());
    failWith("post", "/accounts/{id}/reconciliations/{month}/matches", 422, apiError("match_totals_differ", "Os valores não batem."));
    const user = userEvent.setup();
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    for (const box of await screen.findAllByRole("checkbox", { name: nb("Selecionar 27/07/2026, −R$ 47,00") })) await user.click(box);
    await user.click(screen.getByRole("button", { name: "Conciliar" }));
    const bar = screen.getByRole("region", { name: "Conciliação da seleção" });
    expect(await within(bar).findByText("Os valores não batem.")).toBeInTheDocument();
    expect(screen.getAllByRole("checkbox", { checked: true })).toHaveLength(2);
  });

  it("clears the API's refusal when the reconciliation is read again (m13)", async () => {
    serveDefaults(() => aReconciliation());
    failWith("post", "/accounts/{id}/reconciliations/{month}/matches", 422, apiError("match_totals_differ", "Os valores não batem."));
    const user = userEvent.setup();
    const { queryClient } = renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    for (const box of await screen.findAllByRole("checkbox", { name: nb("Selecionar 27/07/2026, −R$ 47,00") })) await user.click(box);
    await user.click(screen.getByRole("button", { name: "Conciliar" }));
    expect(await screen.findByText("Os valores não batem.")).toBeInTheDocument();
    await queryClient.refetchQueries({ queryKey: periodCloseKeys.reconciliation(ACCOUNT_ID, MONTH) });
    await waitFor(() => expect(screen.queryByText("Os valores não batem.")).not.toBeInTheDocument());
  });

  it("keeps a sem-extrato close disabled while the server refuses it, even with equal balances (m1)", async () => {
    serveDefaults(() =>
      aReconciliation({
        account: { id: ACCOUNT_ID, name: "Caixa da balança", kind: "cash" },
        statement_mode: "without_statement",
        statement: null,
        missing_in_system: [],
        missing_in_statement: [],
        balances: { as_of: "2026-07-31", statement_cents: null, system_cents: 1320000, difference_cents: null },
        can_close: { ok: false, reason: "period_close_order", differences: null, difference_cents: null, month: "2026-06" },
      }),
    );
    const user = userEvent.setup();
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    const close = await screen.findByRole("button", { name: "Fechar Caixa da balança em 07/2026" });
    await user.type(screen.getByLabelText("Saldo contado em 31/07/2026"), "1320000");
    expect(close).toBeDisabled();
    expect(close).toHaveAccessibleDescription("Feche 06/2026 desta conta antes.");
  });

  it("keeps a sem-extrato close disabled when the server refuses without an approved text (m1)", async () => {
    serveDefaults(() =>
      aReconciliation({
        account: { id: ACCOUNT_ID, name: "Caixa da balança", kind: "cash" },
        statement_mode: "without_statement",
        statement: null,
        missing_in_system: [],
        missing_in_statement: [],
        balances: { as_of: "2026-07-31", statement_cents: null, system_cents: 1320000, difference_cents: null },
        can_close: { ok: false, reason: "period_not_ended", differences: null, difference_cents: null, month: null },
      }),
    );
    const user = userEvent.setup();
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    const close = await screen.findByRole("button", { name: "Fechar Caixa da balança em 07/2026" });
    await user.type(screen.getByLabelText("Saldo contado em 31/07/2026"), "1320000");
    expect(close).toBeDisabled();
  });

  it("keeps the header and the breadcrumb when the reconciliation fails to load (m8)", async () => {
    serveMonth(() => aMonthDetail());
    serveMovements();
    failWith("get", "/accounts/{id}/reconciliations/{month}", 500, apiError("internal", "Não foi possível carregar."));
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    expect(await screen.findByText("Não foi possível carregar.")).toBeInTheDocument();
    expect(await screen.findByRole("heading", { level: 1, name: "Sicredi Principal · julho de 2026" })).toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: "Fechamento" }).length).toBeGreaterThan(0);
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });

  it("names the phone toggle and drops the wrong Diferença region (m9, m10)", async () => {
    setViewportWidth(360);
    serveDefaults(() => aReconciliation());
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    expect(await screen.findByRole("group", { name: "Listas" })).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "Diferença" })).not.toBeInTheDocument();
  });

  it("counts matched statement lines in the phone toggle (R7.4)", async () => {
    setViewportWidth(360);
    serveDefaults(() =>
      aMatchedReconciliation({
        matched: [aMatch({ lines: [aSampleLine({ id: "l1" }), aSampleLine({ id: "l2" }), aSampleLine({ id: "l3" })] })],
        matched_total: { count: 3, total_cents: -14100 },
      }),
    );
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    expect(await screen.findByRole("button", { name: "Conciliados (3)" })).toBeInTheDocument();
  });

  it("shows a single suggestion in the singular (R7.4)", async () => {
    serveDefaults(() =>
      aReconciliation({ missing_in_system: [aSampleLine({ suggestions: [FEE_TX] })], missing_in_statement: [aSystemRow({ transaction_id: FEE_TX })] }),
    );
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    expect(await screen.findByText("Sugestão: 1 lançamento")).toBeInTheDocument();
  });

  it("explains a month before the first close month and opens the settings for the owner (R7.4)", async () => {
    serveDefaults(() =>
      aReconciliation({
        can_close: { ok: false, reason: "period_close_order", differences: null, difference_cents: null, month: null },
      }),
    );
    const user = userEvent.setup();
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    const close = await screen.findByRole("button", { name: "Fechar Sicredi Principal em 07/2026" });
    expect(close).toBeDisabled();
    expect(close).toHaveAccessibleDescription(/^Esta conta só fecha a partir do primeiro mês escolhido nas configurações\./);
    await user.click(await screen.findByRole("button", { name: "Configurar fechamento" }));
    expect(await screen.findByRole("dialog", { name: "Configurar o fechamento de Sicredi Principal" })).toBeInTheDocument();
  });

  it("shows only the toast when the typed balance answers without data (R7.2)", async () => {
    const data = aReconciliation({
      statement: { ...aReconciliation().statement!, balance_source: null },
      balances: { as_of: "2026-07-31", statement_cents: null, system_cents: 43700, difference_cents: null },
    });
    const served = serveDefaults(() => data);
    server.use(
      closeHttp.put("/accounts/{id}/statements/{month}/balance", ({ response }) => response(200).json({ data: null })),
    );
    const success = vi.spyOn(notify, "success");
    const user = userEvent.setup();
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    await user.type(await screen.findByLabelText("Saldo do extrato em 31/07/2026"), "43700");
    const reads = served.requests;
    await user.click(screen.getByRole("button", { name: "Salvar saldo" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Saldo informado."));
    expect(served.requests).toBe(reads);
    expect(screen.getByRole("heading", { level: 1, name: "Sicredi Principal · julho de 2026" })).toBeInTheDocument();
  });

  it("links a transfer to the other account's statement of the month (R7.1)", async () => {
    serveDefaults(() =>
      aReconciliation({
        missing_in_statement: [
          aSystemRow({ transaction_id: "t-transfer", origin: "transfer", counterpart_account_id: "acc-2", counterpart_account_name: "Caixa", occurred_on: "2026-07-20" }),
        ],
      }),
    );
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    expect(await screen.findByRole("link", { name: nb("Abrir lançamento de 20/07/2026, −R$ 47,00") })).toHaveAttribute(
      "href",
      "/financeiro/lancamentos?conta=acc-2&periodo=personalizado&de=2026-07-01&ate=2026-07-31",
    );
  });

  it("links a manual row to its edit page and gives a transfer no link (M1)", async () => {
    serveDefaults(() =>
      aReconciliation({
        missing_in_statement: [
          aSystemRow(),
          aSystemRow({ transaction_id: "t-transfer", origin: "transfer", counterpart_account_name: "Caixa", occurred_on: "2026-07-20" }),
        ],
      }),
    );
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    expect(await screen.findByRole("link", { name: nb("Abrir lançamento de 27/07/2026, −R$ 47,00") })).toHaveAttribute(
      "href",
      expect.stringContaining("/editar"),
    );
    expect(screen.queryByRole("link", { name: nb("Abrir lançamento de 20/07/2026, −R$ 47,00") })).not.toBeInTheDocument();
  });

  it("shows a payroll row the member may not see by date and amount, and still lets it be matched (#158)", async () => {
    const hidden = { description: "Pagamento de pessoal", category_name: null, payroll_hidden: true };
    serveDefaults(() =>
      aReconciliation({
        missing_in_statement: [aSystemRow(hidden)],
        matched: [aMatch({ transactions: [aSystemRow({ ...hidden, transaction_id: "t-matched" })] })],
      }),
    );
    const user = userEvent.setup();
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);

    const rows = await screen.findByRole("table", { name: "Lançamentos do sistema que faltam no extrato" });
    expect(within(rows).getByText("Pagamento de pessoal")).toBeInTheDocument();
    expect(within(rows).queryByText(/^Manual/)).not.toBeInTheDocument();
    expect(within(rows).queryByRole("link")).not.toBeInTheDocument();
    await user.click(within(rows).getByRole("checkbox", { name: nb("Selecionar 27/07/2026, −R$ 47,00") }));
    expect(within(rows).getByRole("checkbox")).toBeChecked();

    await user.click(screen.getByRole("button", { name: /^Conciliados/ }));
    const matched = await screen.findByRole("table", { name: "Conciliados" });
    expect(within(matched).getByText("Pagamento de pessoal")).toBeInTheDocument();
    expect(within(matched).queryByRole("link")).not.toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("shows the empty movements of a cash account (m9)", async () => {
    serveDefaults(() =>
      aReconciliation({
        account: { id: ACCOUNT_ID, name: "Caixa da balança", kind: "cash" },
        statement_mode: "without_statement",
        statement: null,
        missing_in_system: [],
        missing_in_statement: [],
      }),
    );
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    expect(await screen.findByRole("heading", { name: "Sem movimentos em julho de 2026" })).toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: "Ver no extrato completo" })).toHaveLength(1);
  });

  it("tells a clerk that the owner informs the counted balance (T-96)", async () => {
    serveDefaults(() =>
      aReconciliation({
        account: { id: ACCOUNT_ID, name: "Caixa da balança", kind: "cash" },
        statement_mode: "without_statement",
        statement: null,
        missing_in_system: [],
        missing_in_statement: [],
      }),
    );
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />, {
      membership: restrictedTo("bank_statement:reconcile", "transaction:read", "account:read"),
    });
    expect(await screen.findByText("Falta o dono informar o saldo contado.")).toBeInTheDocument();
  });

  it("does not show the dropped notice after the user's own undo (m3)", async () => {
    let data = aMatchedReconciliation();
    serveDefaults(() => data);
    server.use(
      closeHttp.delete("/accounts/{id}/reconciliations/{month}/matches/{match_id}", ({ response }) => {
        data = aReconciliation();
        return response(200).json({ data });
      }),
    );
    const user = userEvent.setup();
    const { queryClient } = renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Desfazer conciliação" }));
    await screen.findAllByRole("checkbox");
    await queryClient.refetchQueries();
    expect(screen.queryByText("Uma conciliação foi desfeita porque o lançamento mudou.")).not.toBeInTheDocument();
  });

  it("lists the dropped matches of a replace with their date and amount, once", async () => {
    serveDefaults(() => aReconciliation());
    serveUpload(() => ({
      status: 200,
      body: {
        data: aReconciliation(),
        replaced: true,
        lines_read: 1,
        auto_matched: 0,
        duplicates: 0,
        dropped_matches: [{ match_id: "m1", posted_on: "2026-07-12", total_cents: 120000, line_count: 1 }],
      },
    }));
    const user = userEvent.setup();
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Substituir extrato" }));
    const dialog = await screen.findByRole("dialog", { name: "Enviar extrato" });
    await user.upload(within(dialog).getByLabelText("Arquivo do extrato"), sampleOfxFile());
    await user.click(within(dialog).getByRole("button", { name: "Substituir extrato" }));
    expect(await screen.findByText("1 conciliação feita à mão foi desfeita porque a linha mudou no novo extrato:")).toBeInTheDocument();
    expect(screen.getByText("12/07/2026 · R$ 1.200,00")).toBeInTheDocument();
  });

  it("shows the counts carried from the month page once, and drops them from the cache (m1)", async () => {
    serveDefaults(() => aReconciliation());
    const queryClient = createTestQueryClient();
    const key = periodCloseKeys.uploadOutcome(ACCOUNT_ID, MONTH);
    queryClient.setQueryData(key, {
      data: aReconciliation(),
      replaced: false,
      lines_read: 1,
      auto_matched: 0,
      duplicates: 0,
      dropped_matches: [],
    });
    const page = () => (
      <NuqsTestingAdapter>
        <ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />
      </NuqsTestingAdapter>
    );
    const first = renderInCompany(page(), { queryClient });
    expect(await screen.findByText("1 lançamento lido · 0 conciliados sozinhos")).toBeInTheDocument();
    await waitFor(() => expect(queryClient.getQueryData(key)).toBeUndefined());
    first.unmount();
    renderInCompany(page(), { queryClient });
    await screen.findByRole("heading", { level: 1 });
    expect(screen.queryByText("1 lançamento lido · 0 conciliados sozinhos")).not.toBeInTheDocument();
  });
});
