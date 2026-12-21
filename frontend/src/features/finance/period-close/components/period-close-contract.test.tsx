import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http as rawHttp } from "msw";
import { afterEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { API_URL } from "@/test/msw/http";
import { restrictedTo } from "@/test/render";
import { server } from "@/test/msw/server";

import { renderPage } from "@/features/finance/test/helpers";

import { ACCOUNT_ID, MONTH, aMatch, aMatchedReconciliation, aMonthDetail, aReconciliation, aSampleLine, aSystemRow, sampleOfxFile } from "../test/factories";
import { apiError, closeHttp, failWith, serveMonth, serveMovements, serveReconciliation, serveUpload } from "../test/serve";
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

function servePage(read: () => ReturnType<typeof aReconciliation>) {
  serveMonth(() => aMonthDetail());
  serveMovements();
  return serveReconciliation(read);
}

const ACCOUNT_LOCK =
  "A conta Sicredi Principal está fechada em 06/2026. Para lançar ou corrigir nesse mês, o dono precisa reabrir a conta.";

async function matchTheSampleLine(user: ReturnType<typeof userEvent.setup>) {
  const boxes = await screen.findAllByRole("checkbox", { name: nb("Selecionar 27/07/2026, −R$ 52,00") });
  for (const box of boxes) await user.click(box);
  await user.click(screen.getByRole("button", { name: "Conciliar" }));
}

describe("period close against the generated contract (#129)", () => {
  it("links a period_closed refusal to the month in its details, for the owner", async () => {
    servePage(() => aReconciliation({ missing_in_statement: [aSystemRow()], missing_in_system: [aSampleLine()] }));
    failWith(
      "post",
      "/accounts/{id}/reconciliations/{month}/matches",
      422,
      apiError("period_closed", ACCOUNT_LOCK, { scope: "account", month: "2026-06", account_id: ACCOUNT_ID }),
    );
    const user = userEvent.setup();
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);

    await matchTheSampleLine(user);

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(ACCOUNT_LOCK);
    expect(within(alert).getByRole("link", { name: "Ir para o fechamento" })).toHaveAttribute(
      "href",
      "/financeiro/fechamento/2026-06",
    );
  });

  it("shows an intercompany refusal with the API's text and no link", async () => {
    const text = "O mês 06/2026 está fechado na empresa Fazenda Boa Vista. Lançamentos entre empresas precisam do mês aberto nas duas.";
    servePage(() => aReconciliation({ missing_in_statement: [aSystemRow()], missing_in_system: [aSampleLine()] }));
    failWith(
      "post",
      "/accounts/{id}/reconciliations/{month}/matches",
      422,
      apiError("period_closed", text, { scope: "intercompany", month: "2026-06" }),
    );
    const user = userEvent.setup();
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);

    await matchTheSampleLine(user);

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(text);
    expect(within(alert).queryByRole("link")).not.toBeInTheDocument();
  });

  it("reads the reconciliation again when a match answers data null (R8.1)", async () => {
    let data = aReconciliation({ missing_in_statement: [aSystemRow()], missing_in_system: [aSampleLine()] });
    const reads = servePage(() => data);
    server.use(
      closeHttp.post("/accounts/{id}/reconciliations/{month}/matches", ({ response }) => {
        data = aMatchedReconciliation();
        return response(201).json({ data: null });
      }),
    );
    const success = vi.spyOn(notify, "success");
    const user = userEvent.setup();
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);

    await matchTheSampleLine(user);

    await waitFor(() => expect(success).toHaveBeenCalledWith("Conciliado."));
    await waitFor(() => expect(reads.requests).toBeGreaterThan(1));
    expect(await screen.findByText("Tudo conciliado. Saldos iguais.")).toBeInTheDocument();
  });

  it("says how many differences remain from a period_not_reconciled refusal's details", async () => {
    servePage(() => aMatchedReconciliation());
    server.use(
      rawHttp.post(`${API_URL}/accounts/:id/period-closes`, () =>
        HttpResponse.json(
          apiError("period_not_reconciled", "O mês desta conta ainda não está conciliado.", { differences: 3, difference_cents: 1200 }),
          { status: 422 },
        ),
      ),
    );
    const user = userEvent.setup();
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Fechar Sicredi Principal em 07/2026" }));
    const dialog = await screen.findByRole("alertdialog");

    await user.click(within(dialog).getByRole("button", { name: "Fechar conta" }));

    expect(await within(dialog).findByText("Ainda há 3 diferenças.")).toBeInTheDocument();
  });

  it("says the balance difference when period_not_reconciled has no differences left", async () => {
    servePage(() => aMatchedReconciliation());
    server.use(
      rawHttp.post(`${API_URL}/accounts/:id/period-closes`, () =>
        HttpResponse.json(
          apiError("period_not_reconciled", "O mês desta conta ainda não está conciliado.", { differences: 0, difference_cents: -1200 }),
          { status: 422 },
        ),
      ),
    );
    const user = userEvent.setup();
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Fechar Sicredi Principal em 07/2026" }));
    const dialog = await screen.findByRole("alertdialog");

    await user.click(within(dialog).getByRole("button", { name: "Fechar conta" }));

    expect(await within(dialog).findByText(/^O saldo do sistema difere do extrato em R\$\s12,00\.$/)).toBeInTheDocument();
  });

  it("keeps the API's text when period_not_reconciled has neither detail (statement or balance missing)", async () => {
    servePage(() => aMatchedReconciliation());
    server.use(
      rawHttp.post(`${API_URL}/accounts/:id/period-closes`, () =>
        HttpResponse.json(apiError("period_not_reconciled", "Informe o saldo do extrato."), { status: 422 }),
      ),
    );
    const user = userEvent.setup();
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Fechar Sicredi Principal em 07/2026" }));
    const dialog = await screen.findByRole("alertdialog");

    await user.click(within(dialog).getByRole("button", { name: "Fechar conta" }));

    expect(await within(dialog).findByText("Informe o saldo do extrato.")).toBeInTheDocument();
  });

  it("shows the month-scope lock text in the upload dialog when the details say the month is closed", async () => {
    servePage(() => aReconciliation());
    serveUpload(() => ({
      status: 422,
      body: apiError("period_closed", "O mês 07/2026 está fechado no financeiro.", { scope: "month", month: "2026-07" }),
    }));
    const user = userEvent.setup();
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Substituir extrato" }));
    const dialog = await screen.findByRole("dialog", { name: "Enviar extrato" });
    await user.upload(within(dialog).getByLabelText("Arquivo do extrato"), sampleOfxFile());

    await user.click(within(dialog).getByRole("button", { name: "Substituir extrato" }));

    expect(
      await within(dialog).findByText(
        "O mês 07/2026 está fechado no financeiro. Para lançar ou corrigir nesse mês, o dono precisa reabrir o mês.",
      ),
    ).toBeInTheDocument();
  });
  it("shows the period_closed text without the month link to a member who is not the owner", async () => {
    servePage(() => aReconciliation({ missing_in_statement: [aSystemRow()], missing_in_system: [aSampleLine()] }));
    failWith(
      "post",
      "/accounts/{id}/reconciliations/{month}/matches",
      422,
      apiError("period_closed", ACCOUNT_LOCK, { scope: "account", month: "2026-06", account_id: ACCOUNT_ID }),
    );
    const user = userEvent.setup();
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />, {
      membership: restrictedTo("bank_statement:reconcile", "transaction:read", "account:read"),
    });

    await matchTheSampleLine(user);

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(ACCOUNT_LOCK);
    expect(within(alert).queryByRole("link", { name: "Ir para o fechamento" })).not.toBeInTheDocument();
  });

  it("reads the reconciliation again when an undo answers data null (R8.1)", async () => {
    let data = aMatchedReconciliation({ matched: [aMatch({ kind: "manual", created_by_name: "Ana", created_at: "2026-08-04T12:00:00Z" })] });
    const reads = servePage(() => data);
    server.use(
      closeHttp.delete("/accounts/{id}/reconciliations/{month}/matches/{match_id}", ({ response }) => {
        data = aReconciliation({ missing_in_statement: [aSystemRow()], missing_in_system: [aSampleLine()] });
        return response(200).json({ data: null });
      }),
    );
    const success = vi.spyOn(notify, "success");
    const user = userEvent.setup();
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);

    await user.click(await screen.findByRole("button", { name: "Desfazer conciliação" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Conciliação desfeita."));
    await waitFor(() => expect(reads.requests).toBeGreaterThan(1));
    expect((await screen.findAllByRole("checkbox", { name: nb("Selecionar 27/07/2026, −R$ 52,00") })).length).toBe(2);
  });
});
