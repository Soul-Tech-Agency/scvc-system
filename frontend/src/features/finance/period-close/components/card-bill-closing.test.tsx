import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { aCard, aCardBillLine, anAccountDetail } from "@/features/finance/test/factories";
import { renderPage } from "@/features/finance/test/helpers";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import type { BillToClose, Reconciliation } from "../api/types";
import { ACCOUNT_ID, aMonthDetail, aReconciliation } from "../test/factories";
import { apiError, serveMonth, serveMovements, serveReconciliation } from "../test/serve";
import { ReconciliationPage } from "./reconciliation-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const MONTH = "2026-01";
const CLOSE = "Fechar Cartão Exemplo em 01/2026";
const TOTAL = "Total da fatura que fechou em 01/2026";

function serveCardMonth(
  bill: Partial<BillToClose> = {},
  { hasBills = true, ...overrides }: Partial<Reconciliation> & { hasBills?: boolean } = {},
) {
  serveMonth(() => aMonthDetail());
  serveMovements();
  serveReconciliation(() =>
    aReconciliation({
      account: { id: ACCOUNT_ID, name: "Cartão Exemplo", kind: "card" },
      month: MONTH,
      statement_mode: "without_statement",
      statement: null,
      missing_in_system: [],
      missing_in_statement: [],
      balances: { as_of: "2026-01-31", statement_cents: null, system_cents: -53_000, difference_cents: null },
      can_close: { ok: true, reason: null, differences: null, difference_cents: null, month: null },
      ...overrides,
    }),
  );
  const reads = { bill: 0 };
  server.use(
    http.get("/accounts/{id}", ({ response }) =>
      response(200).json({ data: anAccountDetail(aCard({ id: ACCOUNT_ID, has_bills: hasBills })) }),
    ),
    http.get("/accounts/{id}/bill-to-close/{month}", ({ response }) => {
      reads.bill += 1;
      return response(200).json({
        data: {
          month: MONTH,
          closes_on: "2026-01-25",
          total: 50_000,
          credit_in: 10_000,
          figure: 40_000,
          not_printed: [],
          not_printed_total: 0,
          not_printed_due_on: null,
          ...bill,
        },
      });
    }),
  );
  return reads;
}

function failAccountOnce() {
  let failing = true;
  server.use(
    http.get("/accounts/{id}", ({ response }) =>
      failing
        ? response(500).json(errorBody("internal", "Algo deu errado."))
        : response(200).json({ data: anAccountDetail(aCard({ id: ACCOUNT_ID, has_bills: true })) }),
    ),
  );
  return () => {
    failing = false;
  };
}

function captureClose(refusal?: string) {
  const bodies: unknown[] = [];
  server.use(
    http.post("/accounts/{id}/period-closes", async ({ request, response }) => {
      bodies.push(await request.json());
      if (refusal) return response(422).json(errorBody("counted_balance_differs", refusal));
      return response(500).json(apiError("internal", "Falhou.") as ReturnType<typeof errorBody>);
    }),
  );
  return bodies;
}

const page = () => <ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />;

describe("closing a card's month by its bill", () => {
  it("asks for the printed total without showing the system's, and shows the refusal", async () => {
    const message = "O total da fatura (R$ 390,00) difere do sistema (R$ 400,00). Acerte a fatura antes de fechar.";
    serveCardMonth();
    const bodies = captureClose(message);
    renderPage(page());

    const total = await screen.findByLabelText(TOTAL);
    expect(total).toHaveValue("");
    expect(await screen.findByText(/^Crédito da fatura anterior: R\$\s100,00$/)).toBeInTheDocument();
    expect(
      screen.getByText("Nenhum lançamento de 25/01 a 31/01. Se houve compra nesses dias, lance antes de fechar."),
    ).toBeInTheDocument();
    expect(screen.queryByText(/400,00/)).not.toBeInTheDocument();
    expect(screen.queryByText(/530,00/)).not.toBeInTheDocument();
    const close = screen.getByRole("button", { name: CLOSE });
    expect(close).toHaveAccessibleDescription("Informe o total da fatura.");

    await userEvent.type(total, "39000");
    await userEvent.click(close);
    const dialog = within(await screen.findByRole("alertdialog"));
    expect(dialog.getByText(/^Total impresso na fatura: R\$\s390,00\.$/)).toBeInTheDocument();
    await userEvent.click(dialog.getByRole("button", { name: "Fechar conta" }));
    expect(await dialog.findByText(message)).toBeInTheDocument();
    expect(bodies).toEqual([{ month: MONTH, counted_balance_cents: 39_000 }]);
  });

  it("sends a bill in the company's favor as a negative total", async () => {
    serveCardMonth({ total: 0, figure: -10_000 });
    const bodies = captureClose("Difere.");
    renderPage(page());
    await userEvent.type(await screen.findByLabelText(TOTAL), "10000");
    await userEvent.click(screen.getByRole("checkbox", { name: /crédito a favor da companhia/ }));
    await userEvent.click(screen.getByRole("button", { name: CLOSE }));
    const dialog = within(await screen.findByRole("alertdialog"));
    await userEvent.click(dialog.getByRole("button", { name: "Fechar conta" }));
    await waitFor(() => expect(bodies).toEqual([{ month: MONTH, counted_balance_cents: -10_000 }]));
  });

  it("lists what the printed bill doesn't show, and still lets the owner close", async () => {
    serveCardMonth({
      not_printed: [
        aCardBillLine({ description: "Peças", amount: 5_000, occurred_on: "2026-01-26" }),
        aCardBillLine({ entry_id: "e2", description: "Diesel", amount: 8_000, occurred_on: "2026-01-30" }),
      ],
      not_printed_total: 13_000,
      not_printed_due_on: "2026-03-05",
    });
    renderPage(page());
    expect(
      await screen.findByText(
        "Estes lançamentos de 25/01 a 31/01 não estão na fatura impressa. Eles vão para a fatura que vence em 05/03/2026. Confira se falta algum: depois de fechar, incluir outro exige reabrir o mês.",
      ),
    ).toBeInTheDocument();
    const list = screen.getByRole("list", { name: "Lançamentos que não estão na fatura impressa" });
    expect(within(list).getAllByRole("listitem")).toHaveLength(2);
    expect(screen.getByText(/^R\$\s130,00$/)).toBeInTheDocument();
    await userEvent.type(screen.getByLabelText(TOTAL), "40000");
    expect(screen.getByRole("button", { name: CLOSE })).toBeEnabled();
  });

  it("asks a member who is not an owner for nothing", async () => {
    const reads = serveCardMonth();
    renderPage(page(), {
      membership: restrictedTo("bank_statement:reconcile", "transaction:read", "account:read"),
    });
    expect(await screen.findByText("Falta o dono informar o total da fatura.")).toBeInTheDocument();
    expect(screen.queryByLabelText(TOTAL)).not.toBeInTheDocument();
    expect(reads.bill).toBe(0);
  });

  it("keeps the counted balance on a card without bills", async () => {
    const reads = serveCardMonth({}, { hasBills: false });
    renderPage(page());
    expect(await screen.findByLabelText("Saldo contado em 31/01/2026")).toBeInTheDocument();
    expect(reads.bill).toBe(0);
  });

  it("keeps the month on the screen when the card can't be read, and closes only after the retry", async () => {
    serveCardMonth();
    const recover = failAccountOnce();
    renderPage(page());
    const retry = await screen.findByRole("button", { name: "Tentar de novo" });
    const close = screen.getByRole("button", { name: CLOSE });
    expect(close).toBeDisabled();
    expect(screen.queryByLabelText(/Saldo contado/)).not.toBeInTheDocument();
    recover();
    await userEvent.click(retry);
    await userEvent.type(await screen.findByLabelText(TOTAL), "40000");
    expect(close).toBeEnabled();
  });
});
