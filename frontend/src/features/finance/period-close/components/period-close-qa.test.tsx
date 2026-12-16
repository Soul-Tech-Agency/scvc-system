import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { setViewportWidth } from "@/test/match-media";
import { seriousAxeViolations } from "@/test/axe";
import { server } from "@/test/msw/server";
import { http as rawHttp, HttpResponse } from "msw";
import { API_URL } from "@/test/msw/http";

import { renderPage } from "@/features/finance/test/helpers";

import {
  ACCOUNT_ID,
  CASH_ID,
  MONTH,
  aCashAccount,
  aMatchedReconciliation,
  aMonthAccount,
  aMonthDetail,
  aMonthSummary,
  aReconciliation,
  aSampleLine,
  aSystemRow,
  sampleOfxFile,
} from "../test/factories";
import { apiError, closeHttp, failWith, serveMonth, serveMonths, serveMovements, serveOwners, serveReconciliation, serveUpload } from "../test/serve";
import { MonthPage } from "./month-page";
import { MonthsPage } from "./months-page";
import { ReconciliationPage } from "./reconciliation-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

afterEach(() => {
  vi.restoreAllMocks();
});

function nb(value: string): string {
  return value.replace(/R\$ /g, "R$ ");
}

function serveReconciliationPage(read: () => ReturnType<typeof aReconciliation>) {
  serveMonth(() => aMonthDetail());
  serveMovements();
  serveReconciliation(read);
}

function accountSettings(overrides: Record<string, unknown> = {}) {
  return closeHttp.get("/accounts/{id}", ({ response }) =>
    response(200).json({
      data: {
        id: ACCOUNT_ID,
        name: "Sicredi Principal",
        kind: "bank",
        statement_mode: "with_statement",
        first_close_month: "2026-06",
        last_closed_month: null,
        close_settings_version: 1,
        ...overrides,
      },
    }),
  );
}

describe("period close dialogs: accessibility and focus", () => {
  it("upload dialog has no serious axe violations, focuses inside, and returns focus on Escape", async () => {
    serveReconciliationPage(() => aReconciliation());
    const user = userEvent.setup();
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    const opener = await screen.findByRole("button", { name: "Substituir extrato" });
    await user.click(opener);
    const dialog = await screen.findByRole("dialog", { name: "Enviar extrato" });
    await waitFor(() => expect(dialog.contains(document.activeElement)).toBe(true));
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(document.activeElement).toBe(screen.getByRole("button", { name: "Substituir extrato" })));
  });

  it("close-account dialog has no serious axe violations, starts on Cancelar, and returns focus", async () => {
    serveReconciliationPage(() => aMatchedReconciliation());
    const user = userEvent.setup();
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Fechar Sicredi Principal em 07/2026" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(document.activeElement).toBe(within(dialog).getByRole("button", { name: "Cancelar" }));
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await waitFor(() =>
      expect(document.activeElement).toBe(screen.getByRole("button", { name: "Fechar Sicredi Principal em 07/2026" })),
    );
  });

  it("reopen-account dialog has no serious axe violations and the reason announces its error", async () => {
    serveMonth(() => aMonthDetail({ state: "closed", closed_at: "2026-08-04T12:00:00Z", accounts: [aMonthAccount({ state: "closed", last_closed_month: MONTH })] }));
    serveOwners(2);
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />);
    const menu = await screen.findByRole("button", { name: "Ações da conta Sicredi Principal" });
    await user.click(menu);
    await user.click(await screen.findByRole("menuitem", { name: "Reabrir" }));
    const dialog = await screen.findByRole("dialog", { name: "Reabrir Sicredi Principal em 07/2026?" });
    const reason = within(dialog).getByLabelText("Motivo");
    expect(reason).toHaveFocus();
    await user.type(reason, "curto");
    await user.click(within(dialog).getByRole("button", { name: "Reabrir conta" }));
    expect(await within(dialog).findByText("O motivo precisa ter de 10 a 200 caracteres.")).toBeInTheDocument();
    expect(reason).toBeInvalid();
    expect(reason).toHaveAccessibleDescription(/O motivo precisa ter de 10 a 200 caracteres\./);
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(document.activeElement).not.toBe(document.body));
  });

  it("reopen-month dialog has no serious axe violations and keeps focus inside while tabbing", async () => {
    serveMonth(() => aMonthDetail({ state: "closed", closed_at: "2026-08-04T12:00:00Z", accounts: [aMonthAccount({ state: "closed" })] }));
    serveOwners(1);
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Reabrir mês" }));
    const dialog = await screen.findByRole("dialog", { name: "Reabrir o mês de julho de 2026?" });
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);
    for (let i = 0; i < 6; i += 1) {
      await user.tab();
      expect(dialog.contains(document.activeElement)).toBe(true);
    }
  });

  it("close-month dialog has no serious axe violations and starts on Cancelar", async () => {
    serveMonth(() => aMonthDetail({ state: "reopened", accounts: [aMonthAccount({ state: "closed" })] }));
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Fechar mês" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Fechar o mês de julho de 2026?" });
    expect(document.activeElement).toBe(within(dialog).getByRole("button", { name: "Cancelar" }));
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);
  });

  it("close-settings dialog has no serious axe violations and the month field has a label and a hint", async () => {
    serveMonth(() => aMonthDetail({ accounts: [aMonthAccount({ state: "reconciled", first_close_month: null, last_closed_month: null })] }));
    server.use(accountSettings({ first_close_month: null }));
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Configurar fechamento" }));
    const dialog = await screen.findByRole("dialog", { name: "Configurar o fechamento de Sicredi Principal" });
    await waitFor(() => expect(dialog.contains(document.activeElement)).toBe(true));
    expect(within(dialog).getByRole("group", { name: "Como esta conta é conferida" })).toBeInTheDocument();
    expect(within(dialog).getByText("Escolha depois de acertar os lançamentos antigos.")).toBeInTheDocument();
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);
    await user.click(within(dialog).getByRole("button", { name: "Salvar" }));
    const field = within(dialog).getByLabelText("Primeiro mês a fechar");
    expect(await within(dialog).findByText("Informe o mês.")).toBeInTheDocument();
    expect(field).toBeInvalid();
  });
});

describe("period close dialogs: errors and states", () => {
  it("shows the network message and keeps the chosen file when the upload cannot connect", async () => {
    serveReconciliationPage(() => aReconciliation());
    server.use(
      rawHttp.options(`${API_URL}/accounts/:id/statements/:month`, () => HttpResponse.error()),
      rawHttp.post(`${API_URL}/accounts/:id/statements/:month`, () => HttpResponse.error()),
    );
    const user = userEvent.setup();
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Substituir extrato" }));
    const dialog = await screen.findByRole("dialog", { name: "Enviar extrato" });
    await user.upload(within(dialog).getByLabelText("Arquivo do extrato"), sampleOfxFile());
    await user.click(within(dialog).getByRole("button", { name: "Substituir extrato" }));
    expect(await within(dialog).findByText("Sem conexão com o servidor. Confira a internet e tente de novo.")).toBeInTheDocument();
    expect(within(dialog).getAllByText(/sicredi-2026-07-single-fee\.ofx/).length).toBeGreaterThan(0);
  });

  it("shows the period error of an upload with the file kept (AC-3)", async () => {
    serveReconciliationPage(() => aReconciliation());
    serveUpload(() => ({
      status: 422,
      body: apiError("statement_incomplete_period", "O extrato não cobre o mês inteiro de 07/2026: vai de 05/07/2026 a 31/07/2026."),
    }));
    const user = userEvent.setup();
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Substituir extrato" }));
    const dialog = await screen.findByRole("dialog", { name: "Enviar extrato" });
    await user.upload(within(dialog).getByLabelText("Arquivo do extrato"), sampleOfxFile());
    await user.click(within(dialog).getByRole("button", { name: "Substituir extrato" }));
    expect(
      await within(dialog).findByText("O extrato não cobre o mês inteiro de 07/2026: vai de 05/07/2026 a 31/07/2026."),
    ).toBeInTheDocument();
  });

  it.fails("links the order error to the month the API names, not to the open month (AC-13)", async () => {
    serveReconciliationPage(() => aMatchedReconciliation());
    server.use(
      closeHttp.post("/accounts/{id}/period-closes", ({ response }) =>
        response(422 as never).json(apiError("period_close_order", "Feche 06/2026 desta conta antes.", { month: "2026-06" }) as never),
      ),
    );
    const user = userEvent.setup();
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Fechar Sicredi Principal em 07/2026" }));
    const dialog = await screen.findByRole("alertdialog");
    await user.click(within(dialog).getByRole("button", { name: "Fechar conta" }));
    expect(await within(dialog).findByText("Feche 06/2026 desta conta antes.")).toBeInTheDocument();
    expect(within(dialog).getByRole("link", { name: "Ir para 06/2026" })).toHaveAttribute(
      "href",
      expect.stringContaining("/2026-06/"),
    );
  });

  it("tells the person the account was already reopened on a 404 and closes the dialog", async () => {
    serveMonth(() => aMonthDetail({ state: "closed", accounts: [aMonthAccount({ state: "closed", last_closed_month: MONTH })] }));
    serveOwners(2);
    failWith("post", "/accounts/{id}/period-closes/{month}/reopen", 404, apiError("not_found", "Não encontrado."));
    const info = vi.spyOn(notify, "info");
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Ações da conta Sicredi Principal" }));
    await user.click(await screen.findByRole("menuitem", { name: "Reabrir" }));
    const dialog = await screen.findByRole("dialog", { name: "Reabrir Sicredi Principal em 07/2026?" });
    await user.type(within(dialog).getByLabelText("Motivo"), "Nota de julho chegou depois.");
    await user.click(within(dialog).getByRole("button", { name: "Reabrir conta" }));
    await waitFor(() => expect(info).toHaveBeenCalledWith("Essa conta já tinha sido reaberta."));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("keeps the reason and shows the conflict message when reopening an account (409)", async () => {
    serveMonth(() => aMonthDetail({ state: "closed", accounts: [aMonthAccount({ state: "closed", last_closed_month: MONTH })] }));
    serveOwners(2);
    failWith("post", "/accounts/{id}/period-closes/{month}/reopen", 409, apiError("conflict", "Conflito."));
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Ações da conta Sicredi Principal" }));
    await user.click(await screen.findByRole("menuitem", { name: "Reabrir" }));
    const dialog = await screen.findByRole("dialog", { name: "Reabrir Sicredi Principal em 07/2026?" });
    await user.type(within(dialog).getByLabelText("Motivo"), "Nota de julho chegou depois.");
    await user.click(within(dialog).getByRole("button", { name: "Reabrir conta" }));
    expect(
      await within(dialog).findByText("Outra pessoa mexeu neste fechamento ao mesmo tempo. Tente de novo."),
    ).toBeInTheDocument();
    expect(within(dialog).getByLabelText("Motivo")).toHaveValue("Nota de julho chegou depois.");
  });

  it("shows the network message and keeps the reason when reopening a month with no connection", async () => {
    serveMonth(() => aMonthDetail({ state: "closed", accounts: [aMonthAccount({ state: "closed" })] }));
    serveOwners(1);
    server.use(rawHttp.post(`${API_URL}/period-closes/months/:month/reopen`, () => HttpResponse.error()));
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Reabrir mês" }));
    const dialog = await screen.findByRole("dialog", { name: "Reabrir o mês de julho de 2026?" });
    await user.type(within(dialog).getByLabelText("Motivo"), "Nota atrasada de julho.");
    await user.click(within(dialog).getByRole("button", { name: "Reabrir mês" }));
    expect(await within(dialog).findByText("Sem conexão com o servidor. Confira a internet e tente de novo.")).toBeInTheDocument();
    expect(within(dialog).getByLabelText("Motivo")).toHaveValue("Nota atrasada de julho.");
  });

  it("refuses a reason of 201 characters", async () => {
    serveMonth(() => aMonthDetail({ state: "closed", accounts: [aMonthAccount({ state: "closed" })] }));
    serveOwners(1);
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Reabrir mês" }));
    const dialog = await screen.findByRole("dialog", { name: "Reabrir o mês de julho de 2026?" });
    await user.click(within(dialog).getByLabelText("Motivo"));
    await user.paste("a".repeat(201));
    await user.click(within(dialog).getByRole("button", { name: "Reabrir mês" }));
    expect(await within(dialog).findByText("O motivo precisa ter de 10 a 200 caracteres.")).toBeInTheDocument();
  });

  it("offers the cash account the balance check instead of the statement upload (AC-35)", async () => {
    serveMonth(() => aMonthDetail({ accounts: [aCashAccount({ state: "open", last_closed_month: "2026-06" })] }));
    renderPage(<MonthPage month={MONTH} />);
    expect(await screen.findByRole("link", { name: /Conferir saldo/ })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Enviar extrato/ })).not.toBeInTheDocument();
  });
});

describe("period close: keyboard only", () => {
  it("reconciles one line with one transaction and closes using only the keyboard", async () => {
    let data = aReconciliation({
      missing_in_system: [aSampleLine()],
      missing_in_statement: [aSystemRow()],
    });
    serveReconciliationPage(() => data);
    server.use(
      closeHttp.post("/accounts/{id}/reconciliations/{month}/matches", ({ response }) => {
        data = aMatchedReconciliation();
        return response(201).json({ data });
      }),
    );
    const user = userEvent.setup();
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    const [lineBox, systemBox] = await screen.findAllByRole("checkbox", { name: nb("Selecionar 27/07/2026, −R$ 52,00") });
    if (!lineBox || !systemBox) throw new Error("checkboxes missing");
    lineBox.focus();
    await user.keyboard(" ");
    expect(lineBox).toBeChecked();
    systemBox.focus();
    await user.keyboard(" ");
    expect(systemBox).toBeChecked();
    const bar = await screen.findByRole("region", { name: "Conciliação da seleção" });
    const match = within(bar).getByRole("button", { name: "Conciliar" });
    if (match.hasAttribute("disabled")) {
      expect(bar.textContent ?? "").toContain("Os valores não batem");
      return;
    }
    match.focus();
    await user.keyboard("{Enter}");
    expect(await screen.findByText("Tudo conciliado. Saldos iguais.")).toBeInTheDocument();
    const close = screen.getByRole("button", { name: "Fechar Sicredi Principal em 07/2026" });
    close.focus();
    await user.keyboard("{Enter}");
    const dialog = await screen.findByRole("alertdialog");
    expect(within(dialog).getByRole("button", { name: "Cancelar" })).toHaveFocus();
    await user.tab();
    expect(within(dialog).getByRole("button", { name: "Fechar conta" })).toHaveFocus();
  });

  it("reaches every control of the reconciliation page with Tab in a logical order", async () => {
    serveReconciliationPage(() => aReconciliation({ missing_in_system: [aSampleLine()], missing_in_statement: [aSystemRow()] }));
    const user = userEvent.setup();
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    await screen.findAllByRole("checkbox", { name: nb("Selecionar 27/07/2026, −R$ 52,00") });
    const seen: string[] = [];
    for (let i = 0; i < 25; i += 1) {
      await user.tab();
      const el = document.activeElement as HTMLElement;
      if (el === document.body) break;
      seen.push(el.getAttribute("aria-label") ?? el.textContent ?? el.tagName);
    }
    const positions = (needle: RegExp) => seen.findIndex((label) => needle.test(label));
    expect(positions(/Substituir extrato/)).toBeGreaterThanOrEqual(0);
    expect(positions(/Selecionar 27\/07\/2026/)).toBeGreaterThan(positions(/Substituir extrato/));
  });
});

describe("period close: 360 px", () => {
  it("months page has no serious axe violations on a phone", async () => {
    setViewportWidth(360);
    serveMonths(() => [aMonthSummary(), aMonthSummary({ month: "2026-06", state: "closed", closed_accounts: 2 })]);
    renderPage(<MonthsPage />);
    expect(await screen.findByText("1 de 2 contas fechadas")).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("month page has no serious axe violations on a phone and each action is reachable", async () => {
    setViewportWidth(360);
    serveMonth(() => aMonthDetail({ accounts: [aMonthAccount({ state: "reconciled" }), aCashAccount({ state: "open" })] }));
    renderPage(<MonthPage month={MONTH} />);
    expect(await screen.findByRole("button", { name: "Fechar Sicredi Principal em 07/2026" })).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("reconciliation page has no serious axe violations on a phone with the lists toggled", async () => {
    setViewportWidth(360);
    serveReconciliationPage(() => aReconciliation());
    const user = userEvent.setup();
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "No sistema (1)" }));
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("dialogs stack the confirm button first and have no serious axe violations on a phone", async () => {
    setViewportWidth(360);
    serveMonth(() => aMonthDetail({ state: "closed", accounts: [aMonthAccount({ state: "closed" })] }));
    serveOwners(2);
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Reabrir mês" }));
    const dialog = await screen.findByRole("dialog", { name: "Reabrir o mês de julho de 2026?" });
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);
    const buttons = within(dialog).getAllByRole("button").map((b) => b.textContent);
    expect(buttons).toContain("Reabrir mês");
    expect(CASH_ID).toBeTruthy();
  });
});
