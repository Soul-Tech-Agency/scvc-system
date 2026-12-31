import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";

import { setActiveCompanyId } from "@/lib/active-company";
import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { server } from "@/test/msw/server";
import { otherTabChooses } from "@/test/other-tab";
import { restrictedTo } from "@/test/render";

import { farmCompany, renderPage } from "@/features/finance/test/helpers";

import {
  ACCOUNT_ID,
  CASH_ID,
  MONTH,
  aCashAccount,
  aCloseSettingsAccount,
  aClosedAccount,
  aMonthAccount,
  aMonthDetail,
  aMatchedReconciliation,
} from "../test/factories";
import { apiError, failWith, closeHttp, serveMonth, serveReconciliation, serveUpload } from "../test/serve";
import { router } from "@/test/navigation";

import { aReconciliation, sampleOfxFile } from "../test/factories";
import { MonthPage } from "./month-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

function text(element: Element | null | undefined): string {
  return (element?.textContent ?? "").replace(/ /g, " ");
}

afterEach(() => {
  vi.restoreAllMocks();
});

describe("MonthPage", () => {
  it("shows the accounts, what the month locks, and the history (AC-20, AC-29)", async () => {
    serveMonth(() =>
      aMonthDetail({
        history: [
          {
            kind: "account_reopened",
            at: "2026-08-10T13:32:00Z",
            by_name: "Magno",
            account_name: "Caixa da balança",
            reason: "Nota de julho chegou depois.",
            invoice_number: null,
          },
        ],
      }),
    );
    renderPage(<MonthPage month={MONTH} />);

    expect(await screen.findByRole("heading", { level: 1, name: "Julho de 2026" })).toBeInTheDocument();
    expect(screen.getByText("1 de 2 contas fechadas. O mês fecha sozinho quando a última conta fechar.")).toBeInTheDocument();
    const table = screen.getByRole("table", { name: "Contas exigidas em julho de 2026" });
    expect(within(table).getByRole("link", { name: "Conciliar Sicredi Principal em 07/2026" })).toHaveAttribute(
      "href",
      `/financeiro/fechamento/${MONTH}/${ACCOUNT_ID}`,
    );
    expect(within(table).getByText("Enviado em 03/08")).toBeInTheDocument();
    expect(within(table).getByText("Sem extrato")).toBeInTheDocument();
    expect(within(table).getByRole("link", { name: "Ver Caixa da balança em 07/2026" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "O que este mês trava" })).toBeInTheDocument();
    expect(screen.getByText("Funrural")).toBeInTheDocument();
    expect(screen.getByText("O mês fechado ainda não trava o estoque.")).toBeInTheDocument();
    expect(screen.getByText("Conta Caixa da balança reaberta")).toBeInTheDocument();
    expect(screen.getByText("Motivo: “Nota de julho chegou depois.”")).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("closes a reconciled account from its row (AC-13, AC-14)", async () => {
    let detail = aMonthDetail({ accounts: [aMonthAccount({ state: "reconciled" }), aCashAccount({ state: "closed", last_closed_month: MONTH })] });
    serveMonth(() => detail);
    serveReconciliation(() => aMatchedReconciliation());
    server.use(
      closeHttp.post("/accounts/{id}/period-closes", ({ response }) => {
        detail = aMonthDetail({
          state: "closed",
          closed_at: "2026-08-04T12:00:00Z",
          accounts: [aMonthAccount({ state: "closed", last_closed_month: MONTH }), aCashAccount({ state: "closed", last_closed_month: MONTH })],
        });
        return response(201).json({
          data: {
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
      }),
    );
    const success = vi.spyOn(notify, "success");
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Fechar Sicredi Principal em 07/2026" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Fechar Sicredi Principal em 07/2026?" });
    expect(await within(dialog).findByText("Saldo do sistema e do extrato: R$ 437,00.", { normalizer: (v) => v.replace(/ /g, " ") })).toBeInTheDocument();
    expect(document.activeElement).toBe(within(dialog).getByRole("button", { name: "Cancelar" }));
    await user.click(within(dialog).getByRole("button", { name: "Fechar conta" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Conta fechada. O mês 07/2026 também foi fechado."));
    expect(await screen.findByText("Conta Sicredi Principal fechada.")).toBeInTheDocument();
    expect(await screen.findByRole("button", { name: "Reabrir mês" })).toBeInTheDocument();
  });

  it("disables the close with the order reason, and a clerk sees who closes", async () => {
    serveMonth(() =>
      aMonthDetail({
        accounts: [
          aMonthAccount({
            state: "reconciled",
            last_closed_month: "2026-05",
            can_close: { ok: false, reason: "period_close_order", differences: null, difference_cents: null, month: "2026-06" },
          }),
        ],
      }),
    );
    const owner = renderPage(<MonthPage month={MONTH} />);
    const close = await screen.findByRole("button", { name: "Fechar Sicredi Principal em 07/2026" });
    expect(close).toBeDisabled();
    expect(close).toHaveAccessibleDescription("Feche 06/2026 desta conta antes.");
    owner.unmount();

    renderPage(<MonthPage month={MONTH} />, { membership: restrictedTo("account:read", "bank_statement:reconcile") });
    expect(await screen.findByText("Falta o dono fechar.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Fechar/ })).not.toBeInTheDocument();
  });

  it("offers Fechar on a reopened account that is ready, and Conciliar when it is not (R7.4)", async () => {
    serveMonth(() =>
      aMonthDetail({
        accounts: [
          aMonthAccount({ state: "reopened", can_close: { ok: true, reason: null, differences: null, difference_cents: null, month: null } }),
        ],
      }),
    );
    const owner = renderPage(<MonthPage month={MONTH} />);
    expect(await screen.findByRole("button", { name: "Fechar Sicredi Principal em 07/2026" })).toBeEnabled();
    owner.unmount();

    const member = renderPage(<MonthPage month={MONTH} />, { membership: restrictedTo("account:read", "bank_statement:reconcile") });
    expect(await screen.findByText("Falta o dono fechar.")).toBeInTheDocument();
    member.unmount();

    serveMonth(() =>
      aMonthDetail({
        accounts: [
          aMonthAccount({
            state: "reopened",
            can_close: { ok: false, reason: "period_not_reconciled", differences: 2, difference_cents: 0, month: null },
          }),
        ],
      }),
    );
    renderPage(<MonthPage month={MONTH} />);
    expect(await screen.findByRole("link", { name: "Conciliar Sicredi Principal em 07/2026" })).toBeInTheDocument();
  });

  it("explains a month before the first close month and offers the settings (R7.4)", async () => {
    serveMonth(() =>
      aMonthDetail({
        accounts: [
          aMonthAccount({
            state: "reconciled",
            can_close: { ok: false, reason: "period_close_order", differences: null, difference_cents: null, month: null },
          }),
        ],
      }),
    );
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />);
    const close = await screen.findByRole("button", { name: "Fechar Sicredi Principal em 07/2026" });
    expect(close).toBeDisabled();
    expect(close).toHaveAccessibleDescription(/^Esta conta só fecha a partir do primeiro mês escolhido nas configurações\./);
    await user.click(screen.getByRole("button", { name: "Configurar fechamento" }));
    expect(await screen.findByRole("dialog", { name: "Configurar o fechamento de Sicredi Principal" })).toBeInTheDocument();
  });

  it("offers to choose the first month when there is none", async () => {
    serveMonth(() =>
      aMonthDetail({
        accounts: [
          aMonthAccount({
            state: "reconciled",
            first_close_month: null,
            last_closed_month: null,
            close_settings_version: 0,
            can_close: { ok: false, reason: "first_close_month_missing", differences: null, difference_cents: null, month: null },
          }),
        ],
      }),
    );
    const user = userEvent.setup();
    let body: unknown = null;
    server.use(
      closeHttp.patch("/accounts/{id}/close-settings", async ({ request, response }) => {
        body = await request.json();
        return response(200).json({
          data: aCloseSettingsAccount({ statement_mode: "with_statement", first_close_month: "2026-07", close_settings_version: 1 }),
        });
      }),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<MonthPage month={MONTH} />);
    expect(await screen.findByText("Escolha o primeiro mês a fechar desta conta.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Configurar fechamento" }));
    const dialog = await screen.findByRole("dialog", { name: "Configurar o fechamento de Sicredi Principal" });
    expect(within(dialog).getByRole("radio", { name: "Com extrato do banco" })).toBeChecked();
    await user.type(within(dialog).getByLabelText("Primeiro mês a fechar"), "072026");
    await user.click(within(dialog).getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Configuração salva."));
    expect(body).toEqual({ first_close_month: "2026-07", version: 0 });
  });

  it("switches to Sem extrato without choosing a month, sending only what changed (m2)", async () => {
    serveMonth(() =>
      aMonthDetail({
        accounts: [
          aMonthAccount({
            state: "reconciled",
            first_close_month: null,
            last_closed_month: null,
            close_settings_version: 3,
            can_close: { ok: false, reason: "first_close_month_missing", differences: null, difference_cents: null, month: null },
          }),
        ],
      }),
    );
    const user = userEvent.setup();
    let body: unknown = null;
    server.use(
      closeHttp.patch("/accounts/{id}/close-settings", async ({ request, response }) => {
        body = await request.json();
        return response(200).json({
          data: aCloseSettingsAccount({ statement_mode: "without_statement", first_close_month: null, close_settings_version: 4 }),
        });
      }),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<MonthPage month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Configurar fechamento" }));
    const dialog = await screen.findByRole("dialog", { name: "Configurar o fechamento de Sicredi Principal" });
    await user.click(within(dialog).getByRole("radio", { name: "Sem extrato" }));
    await user.click(within(dialog).getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Configuração salva."));
    expect(body).toEqual({ statement_mode: "without_statement", version: 3 });
  });

  it("locks the settings of an account with a closed month", async () => {
    serveMonth(() => aMonthDetail());
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Ações da conta Caixa da balança" }));
    await user.click(await screen.findByRole("menuitem", { name: "Configurar fechamento" }));
    const dialog = await screen.findByRole("dialog", { name: "Configurar o fechamento de Caixa da balança" });
    expect(within(dialog).getByText("Não dá para mudar com meses fechados. Reabra a conta antes.")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Salvar" })).toBeDisabled();
    expect(within(dialog).getByRole("radio", { name: "Com extrato do banco" })).toHaveAccessibleDescription(
      /Só contas bancárias recebem extrato\./,
    );
  });

  it("keeps Com extrato disabled for a cash account even before any close (M3)", async () => {
    serveMonth(() => aMonthDetail({ accounts: [aCashAccount({ last_closed_month: null, state: "open" })] }));
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Ações da conta Caixa da balança" }));
    await user.click(await screen.findByRole("menuitem", { name: "Configurar fechamento" }));
    const dialog = await screen.findByRole("dialog", { name: "Configurar o fechamento de Caixa da balança" });
    expect(within(dialog).getByRole("radio", { name: "Com extrato do banco" })).toBeDisabled();
    expect(within(dialog).getByRole("radio", { name: "Sem extrato" })).toBeEnabled();
  });

  it("reopens a closed account with a reason and lists what else reopens (AC-18, AC-36)", async () => {
    serveMonth(() =>
      aMonthDetail({
        state: "closed",
        accounts: [
          aClosedAccount({
            last_closed_month: "2026-08",
            reopen_preview: { account_months: [MONTH, "2026-08"], company_months: [MONTH, "2026-08"] },
          }),
        ],
      }),
    );
    let body: unknown = null;
    server.use(
      closeHttp.post("/accounts/{id}/period-closes/{month}/reopen", async ({ request, response }) => {
        body = await request.json();
        return response(200).json({ data: { account_months: [MONTH, "2026-08"], company_months: [MONTH, "2026-08"] } });
      }),
    );
    const success = vi.spyOn(notify, "success");
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Ações da conta Sicredi Principal" }));
    await user.click(await screen.findByRole("menuitem", { name: "Reabrir" }));
    const dialog = await screen.findByRole("dialog", { name: "Reabrir Sicredi Principal em 07/2026?" });
    expect(within(dialog).getByText("Fechada em 03/08/2026 por Magno.")).toBeInTheDocument();
    expect(document.activeElement).toBe(within(dialog).getByLabelText("Motivo"));
    expect(await within(dialog).findByText("O mês 07/2026 (notas fiscais, compras, vendas, contas sem pagamento, valores não cobrados, contas pagas por outra pessoa, pagamentos entre companhias, folha e pagamentos a funcionários)")).toBeInTheDocument();
    expect(within(dialog).getByText("Sicredi Principal em 08/2026")).toBeInTheDocument();
    expect(within(dialog).getByText("O mês 08/2026 (notas fiscais, compras, vendas, contas sem pagamento, valores não cobrados, contas pagas por outra pessoa, pagamentos entre companhias, folha e pagamentos a funcionários)")).toBeInTheDocument();
    expect(
      await within(dialog).findByText("Os outros donos serão avisados aqui no sistema, com o seu nome e o motivo."),
    ).toBeInTheDocument();
    await user.type(within(dialog).getByLabelText("Motivo"), "curto");
    await user.click(within(dialog).getByRole("button", { name: "Reabrir conta" }));
    expect(await within(dialog).findByText("O motivo precisa ter de 10 a 200 caracteres.")).toBeInTheDocument();
    await user.clear(within(dialog).getByLabelText("Motivo"));
    await user.type(within(dialog).getByLabelText("Motivo"), "  Nota de julho chegou depois.  ");
    expect(within(dialog).getAllByText("28/200")[0]).toHaveAttribute("aria-hidden", "true");
    await user.click(within(dialog).getByRole("button", { name: "Reabrir conta" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Conta reaberta."));
    expect(body).toEqual({ reason: "Nota de julho chegou depois." });
  });

  it("keeps the reason and shows the conflict message (409)", async () => {
    serveMonth(() =>
      aMonthDetail({ state: "closed", closed_at: "2026-08-04T12:00:00Z", owner_count: 1, accounts: [aClosedAccount()] }),
    );
    failWith("post", "/period-closes/months/{month}/reopen", 409, apiError("conflict", "Conflito."));
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Reabrir mês" }));
    const dialog = await screen.findByRole("dialog", { name: "Reabrir o mês de julho de 2026?" });
    expect(within(dialog).getByText("Fechado em 04/08/2026.")).toBeInTheDocument();
    expect(within(dialog).getByText("Fica registrado quem reabriu e o motivo.")).toBeInTheDocument();
    expect(
      within(dialog).getByText(
        "Só o mês reabre: notas fiscais, compras, vendas, contas sem pagamento, valores não cobrados, contas pagas por outra pessoa, pagamentos entre companhias, folha e pagamentos a funcionários deste mês voltam a aceitar alterações. As contas continuam fechadas.",
      ),
    ).toBeInTheDocument();
    await user.type(within(dialog).getByLabelText("Motivo"), "Nota atrasada de julho.");
    await user.click(within(dialog).getByRole("button", { name: "Reabrir mês" }));
    expect(
      await within(dialog).findByText("Outra pessoa mexeu neste fechamento ao mesmo tempo. Tente de novo."),
    ).toBeInTheDocument();
    expect(within(dialog).getByLabelText("Motivo")).toHaveValue("Nota atrasada de julho.");
  });

  it("closes a month reopened alone, or says which accounts are missing (AC-37, AC-38)", async () => {
    serveMonth(() => aMonthDetail({ state: "reopened", accounts: [aMonthAccount({ state: "closed" }), aCashAccount({ state: "open" })] }));
    const first = renderPage(<MonthPage month={MONTH} />, { company: farmCompany });
    const button = await screen.findByRole("button", { name: "Fechar mês" });
    expect(button).toBeDisabled();
    expect(text(document.getElementById(button.getAttribute("aria-describedby") ?? ""))).toBe("Falta fechar: Caixa da balança.");
    expect(screen.getByText("Este mês está reaberto: notas fiscais, compras, vendas, contas sem pagamento, valores não cobrados, contas pagas por outra pessoa, pagamentos entre companhias, folha e pagamentos a funcionários voltam a aceitar alterações.")).toBeInTheDocument();
    expect(screen.queryByText("Funrural")).not.toBeInTheDocument();
    first.unmount();

    serveMonth(() => aMonthDetail({ state: "reopened", accounts: [aMonthAccount({ state: "closed" })] }));
    failWith(
      "post",
      "/period-closes/months/{month}/close",
      422,
      apiError("month_accounts_open", "Ainda há contas abertas neste mês: Caixa da balança.", {
        open_accounts: [{ id: CASH_ID, name: "Caixa da balança" }],
      }),
    );
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />);
    expect(
      await screen.findByText(
        "Este mês está reaberto: notas fiscais, compras, vendas, contas sem pagamento, valores não cobrados, contas pagas por outra pessoa, pagamentos entre companhias, folha e pagamentos a funcionários voltam a aceitar alterações.",
      ),
    ).toBeInTheDocument();
    await user.click(await screen.findByRole("button", { name: "Fechar mês" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Fechar o mês de julho de 2026?" });
    expect(within(dialog).getByText("O mês volta a travar notas fiscais, compras, vendas, contas sem pagamento, valores não cobrados, contas pagas por outra pessoa, pagamentos entre companhias, folha e pagamentos a funcionários. As contas continuam fechadas.")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Fechar mês" }));
    expect(await within(dialog).findByText("Ainda há contas abertas neste mês: Caixa da balança.")).toBeInTheDocument();
    expect(within(dialog).getByRole("link", { name: "Caixa da balança" })).toHaveAttribute(
      "href",
      `/financeiro/fechamento/${MONTH}/${CASH_ID}`,
    );
  });

  it("closes the month of the company shown after another tab chose another company", async () => {
    setActiveCompanyId("company-1");
    serveMonth(() => aMonthDetail({ state: "reopened", accounts: [aMonthAccount({ state: "closed" })] }));
    const companies: (string | null)[] = [];
    server.use(
      closeHttp.post("/period-closes/months/{month}/close", ({ request, response }) => {
        companies.push(request.headers.get("X-Company-Id"));
        return response(200).json({ data: null });
      }),
    );
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Fechar mês" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Fechar o mês de julho de 2026?" });

    otherTabChooses("company-2");
    await user.click(within(dialog).getByRole("button", { name: "Fechar mês" }));

    await waitFor(() => expect(companies).toEqual(["company-1"]));
  });

  it("closes the month and reads it again when the answer has no data", async () => {
    let detail = aMonthDetail({ state: "reopened", accounts: [aMonthAccount({ state: "closed" })] });
    const reads = serveMonth(() => detail);
    server.use(
      closeHttp.post("/period-closes/months/{month}/close", ({ response }) => {
        detail = aMonthDetail({ state: "closed", accounts: [aMonthAccount({ state: "closed" })] });
        return response(200).json({ data: null });
      }),
    );
    const success = vi.spyOn(notify, "success");
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Fechar mês" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Fechar o mês de julho de 2026?" });
    const before = reads.requests;
    await user.click(within(dialog).getByRole("button", { name: "Fechar mês" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Mês fechado."));
    await waitFor(() => expect(reads.requests).toBeGreaterThan(before));
    expect(await screen.findByRole("button", { name: "Reabrir mês" })).toBeInTheDocument();
  });

  it("reopens the month with the reason on the real route", async () => {
    let detail = aMonthDetail({ state: "closed", closed_at: "2026-08-04T12:00:00Z", accounts: [aMonthAccount({ state: "closed" })] });
    serveMonth(() => detail);
    let body: unknown = null;
    server.use(
      closeHttp.post("/period-closes/months/{month}/reopen", async ({ request, response }) => {
        body = await request.json();
        detail = aMonthDetail({ state: "reopened", accounts: [aMonthAccount({ state: "closed" })] });
        return response(200).json({ data: detail });
      }),
    );
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Reabrir mês" }));
    const dialog = await screen.findByRole("dialog");
    await user.type(within(dialog).getByLabelText("Motivo"), "Nota atrasada de julho.");
    await user.click(within(dialog).getByRole("button", { name: "Reabrir mês" }));
    expect(await screen.findByRole("button", { name: "Fechar mês" })).toBeInTheDocument();
    expect(body).toEqual({ reason: "Nota atrasada de julho." });
  });

  it.each([
    { state: "open", stock: false },
    { state: "open", stock: true },
    { state: "closed", stock: false },
    { state: "closed", stock: true },
  ] as const)("lists what the server locks today: month $state, stock lock $stock", async ({ state, stock }) => {
    serveMonth(() => aMonthDetail({ state, locks: { stock }, accounts: [aMonthAccount({ state })] }));
    renderPage(<MonthPage month={MONTH} />);

    const list = await screen.findByRole("region", { name: "O que este mês trava" });
    const notYet = "Ainda não trava, mesmo com o mês fechado";
    const closed = state === "closed";
    const stockLine = closed
      ? "Travado: entradas e saídas com data neste mês, inclusive de ticket, compra e aplicação"
      : "Aberto: Trava quando o mês fecha";
    expect(within(list).getAllByRole("listitem").map(text)).toEqual([
      `Dinheiro das contas · ${closed ? "Travado: lançamentos, baixas e transferências de cada conta fechada" : "Aberto: Trava conta por conta, quando a conta fecha"}`,
      `Valores não cobrados e contas pagas por outra pessoa · ${closed ? "Travado: com data neste mês" : "Aberto: Trava quando o mês fecha"}`,
      `Notas fiscais recebidas · ${closed ? "Travado: notas deste mês; a que chega depois entra como atrasada" : "Aberto: Trava quando o mês fecha"}`,
      `Compras e vendas de grão · ${closed ? "Travado: preço, fixação e cancelamento com data neste mês" : "Aberto: Trava quando o mês fecha"}`,
      `Contas sem pagamento, fretes e serviços · ${closed ? "Travado: contas e fretes que vencem neste mês e serviços emitidos nele" : "Aberto: Trava quando o mês fecha"}`,
      `Funrural · ${closed ? "Travado: retenções e guias desta competência" : "Aberto: Trava quando o mês fecha"}`,
      `Folha de pagamento · ${closed ? "Travado: folhas, guias e rateios desta competência" : "Aberto: Trava quando o mês fecha"}`,
      `Pagamentos a funcionários · ${closed ? "Travado: lançar e cancelar os deste mês; pagar continua livre" : "Aberto: Trava quando o mês fecha"}`,
      `Compensações da troca por insumos · ${closed ? "Travado: com data neste mês" : "Aberto: Trava quando o mês fecha"}`,
      `Pagamentos entre companhias · ${closed ? "Travado: com data neste mês, se o mês estiver fechado em qualquer uma das duas companhias" : "Aberto: Trava quando o mês fecha em qualquer uma das duas companhias"}`,
      `Estoque · ${stock ? stockLine : notYet}`,
    ]);
  });

  it("shows the mark of a SEFAZ cancellation after the close (AC-39)", async () => {
    serveMonth(() =>
      aMonthDetail({
        state: "closed",
        changed_after_close: true,
        locks: { stock: true },
        marks: [{ kind: "sefaz_cancellation", invoice_id: "inv-1", invoice_number: 1234, occurred_at: "2026-08-20T12:00:00Z" }],
        accounts: [aMonthAccount({ state: "closed" })],
      }),
    );
    renderPage(<MonthPage month={MONTH} />);
    expect(await screen.findByRole("link", { name: "20/08/2026 · Nota 1234 cancelada na SEFAZ" })).toHaveAttribute("href", "/fiscal/notas/inv-1");
    expect(screen.getAllByText("Alterado após o fechamento").length).toBeGreaterThan(0);
    expect(screen.queryByText(/ainda não trava/i)).not.toBeInTheDocument();
  });

  it("promises no notice to the other owners when only the month is reopened", async () => {
    serveMonth(() => aMonthDetail({ state: "closed", closed_at: "2026-08-04T12:00:00Z", owner_count: 2, accounts: [aClosedAccount()] }));
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Reabrir mês" }));
    const dialog = await screen.findByRole("dialog", { name: "Reabrir o mês de julho de 2026?" });
    expect(within(dialog).getByText("Fica registrado quem reabriu e o motivo.")).toBeInTheDocument();
    expect(within(dialog).queryByText(/serão avisados/)).not.toBeInTheDocument();
  });

  it("shows not found for a future or invalid month", () => {
    const first = renderPage(<MonthPage month="2999-01" />);
    expect(screen.getByRole("link", { name: "Voltar para Fechamento" })).toHaveAttribute("href", "/financeiro/fechamento");
    first.unmount();
    renderPage(<MonthPage month="2026-13" />);
    expect(screen.getByRole("heading", { name: "Registro não encontrado" })).toBeInTheDocument();
  });

  it("shows not found when the API refuses the month as invalid (year outside 2000-2100)", async () => {
    failWith("get", "/period-closes/months/{month}", 422, apiError("invalid", "Mês inválido.", { field: "month" }));
    renderPage(<MonthPage month="1999-01" />);
    expect(await screen.findByRole("heading", { name: "Registro não encontrado" })).toBeInTheDocument();
  });

  it("shows no accounts required", async () => {
    serveMonth(() => aMonthDetail({ accounts: [] }));
    renderPage(<MonthPage month={MONTH} />);
    expect(await screen.findByText("Nenhuma conta estava ativa em julho de 2026. Não há o que fechar.")).toBeInTheDocument();
  });

  it("opens the reconciliation after an upload only for who can open it (M1)", async () => {
    serveMonth(() => aMonthDetail({ accounts: [aMonthAccount({ statement: null, can_close: null })] }));
    serveUpload(() => ({
      status: 201,
      body: { data: aReconciliation(), replaced: false, lines_read: 1, auto_matched: 0, duplicates: 0, dropped_matches: [] },
    }));
    const success = vi.spyOn(notify, "success");
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />, { membership: restrictedTo("account:read", "bank_statement:create") });
    await user.click(await screen.findByRole("button", { name: "Enviar extrato Sicredi Principal em 07/2026" }));
    const dialog = await screen.findByRole("dialog", { name: "Enviar extrato" });
    await user.upload(within(dialog).getByLabelText("Arquivo do extrato"), sampleOfxFile());
    await user.click(within(dialog).getByRole("button", { name: "Enviar extrato" }));
    await waitFor(() =>
      expect(success).toHaveBeenCalledWith("Extrato enviado. 1 lançamento lido, 0 conciliados sozinhos.", expect.anything()),
    );
    expect(router.push).not.toHaveBeenCalled();
  });

  it.each(["open", "reconciled"])("lets who only uploads replace a wrong file of an account %s", async (state) => {
    serveMonth(() => aMonthDetail({ accounts: [aMonthAccount({ state })] }));
    serveUpload(() => ({
      status: 201,
      body: { data: aReconciliation(), replaced: true, lines_read: 1, auto_matched: 0, duplicates: 0, dropped_matches: [] },
    }));
    const success = vi.spyOn(notify, "success");
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />, { membership: restrictedTo("account:read", "bank_statement:create") });
    await user.click(await screen.findByRole("button", { name: "Substituir extrato Sicredi Principal em 07/2026" }));
    const dialog = await screen.findByRole("dialog", { name: "Enviar extrato" });
    await user.upload(within(dialog).getByLabelText("Arquivo do extrato"), sampleOfxFile());
    await user.click(within(dialog).getByRole("button", { name: "Substituir extrato" }));
    await waitFor(() =>
      expect(success).toHaveBeenCalledWith("Extrato substituído. 1 lançamento lido, 0 conciliados sozinhos.", expect.anything()),
    );
  });

  it("goes to the reconciliation after the owner's upload", async () => {
    router.push.mockReset();
    serveMonth(() => aMonthDetail({ accounts: [aMonthAccount({ statement: null, can_close: null })] }));
    serveUpload(() => ({
      status: 201,
      body: { data: aReconciliation(), replaced: false, lines_read: 1, auto_matched: 0, duplicates: 0, dropped_matches: [] },
    }));
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Enviar extrato Sicredi Principal em 07/2026" }));
    const dialog = await screen.findByRole("dialog", { name: "Enviar extrato" });
    await user.upload(within(dialog).getByLabelText("Arquivo do extrato"), sampleOfxFile());
    await user.click(within(dialog).getByRole("button", { name: "Enviar extrato" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/financeiro/fechamento/${MONTH}/${ACCOUNT_ID}`));
  });

  it("is closed to a member with only the statement permissions (M2)", () => {
    renderPage(<MonthPage month={MONTH} />, { membership: restrictedTo("bank_statement:create", "bank_statement:reconcile") });
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("tells a repeated account reopen by 409 period_not_closed and refetches", async () => {
    const served = serveMonth(() => aMonthDetail({ state: "closed", accounts: [aClosedAccount()] }));
    failWith("post", "/accounts/{id}/period-closes/{month}/reopen", 409, apiError("period_not_closed", "Essa conta já tinha sido reaberta."));
    const info = vi.spyOn(notify, "info");
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Ações da conta Sicredi Principal" }));
    await user.click(await screen.findByRole("menuitem", { name: "Reabrir" }));
    const dialog = await screen.findByRole("dialog", { name: "Reabrir Sicredi Principal em 07/2026?" });
    await user.type(within(dialog).getByLabelText("Motivo"), "Nota de julho chegou depois.");
    await user.click(within(dialog).getByRole("button", { name: "Reabrir conta" }));
    await waitFor(() => expect(info).toHaveBeenCalledWith("Essa conta já tinha sido reaberta."));
    await waitFor(() => expect(served.requests).toBeGreaterThan(1));
  });

  it("shows a 422 on the reason only once", async () => {
    serveMonth(() => aMonthDetail({ state: "closed", closed_at: "2026-08-04T12:00:00Z", accounts: [aClosedAccount()] }));
    failWith("post", "/period-closes/months/{month}/reopen", 422, {
      error: { code: "invalid", message: "O motivo precisa ter de 10 a 200 caracteres.", field: "reason" },
    });
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Reabrir mês" }));
    const dialog = await screen.findByRole("dialog", { name: "Reabrir o mês de julho de 2026?" });
    await user.type(within(dialog).getByLabelText("Motivo"), "Nota atrasada de julho.");
    await user.click(within(dialog).getByRole("button", { name: "Reabrir mês" }));
    expect(await within(dialog).findByText("O motivo precisa ter de 10 a 200 caracteres.")).toBeInTheDocument();
    expect(within(dialog).getAllByText("O motivo precisa ter de 10 a 200 caracteres.")).toHaveLength(1);
  });
});
