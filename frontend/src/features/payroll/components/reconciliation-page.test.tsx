import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { delay } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { components } from "@/lib/api/schema";
import { anEmployeePayment } from "@/features/finance/test/employee-payments";
import { seriousAxeViolations } from "@/test/axe";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderPayrollPage } from "@/test/payroll/render";
import { restrictedTo } from "@/test/render";

import { NET_LINE_NAME, type ReconciliationRow } from "../lib/reconciliation";
import { ReconciliationPage } from "./reconciliation-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 90_000 });

const PAYMENT_ID = "01960000-0000-7000-8000-0000000005f1";

function aRow(name: string, net: number, launched: number, paid = 0): ReconciliationRow {
  return {
    employee_id: `employee-${name}`,
    employee_name: name,
    employee_purged: false,
    payroll_run_employee_id: `line-${name}`,
    purpose: "salary",
    adjustment_origin_id: `line-${name}`,
    net,
    origins: [],
    payments: [{ id: PAYMENT_ID, amount: launched, paid, due_on: "2026-11-07", reference_month: "2026-10-01" }],
    difference: net - launched,
    action: "replace",
    blocked_reason: null,
    payment_kind: "salary",
    deadline: "2026-11-07",
    unmatched_payroll_titles: [],
  };
}

type Taken = { advance_id: string; month: string; amount: number };

const VALE: Taken = { advance_id: "vale", month: "2026-09", amount: 80_001 };
const UNCHECKED = "Não foi possível conferir os vales.";
const UNCHECKED_IN_WINDOW = `${UNCHECKED} Pode confirmar assim mesmo: o vale deste salário é conferido antes de salvar.`;
const NOT_SAVED_YET = "Nada foi salvo ainda. Confira quanto do vale volta para o funcionário e confirme de novo.";

function serve(rows: ReconciliationRow[], amount = 300_000, taken?: Taken[]) {
  const bodies: components["schemas"]["SetSalaryLinesBody"][] = [];
  const payment = anEmployeePayment({ id: PAYMENT_ID, origin: "scheduled_salary", amount, version: 4 });
  const salary = taken ? { ...payment, advances_from_other_months: taken } : payment;
  const totals = { amount, waiting_advances: 0 };
  server.use(
    http.get("/payroll/reconciliation", ({ response }) => response(200).json({ data: rows })),
    http.get("/employee-payments", ({ response }) =>
      response(200).json({ data: [salary], meta: { page: 1, per_page: 100, total: 1, totals } }),
    ),
    http.get("/employee-payments/{id}", ({ response }) => response(200).json({ data: salary })),
    http.put("/employee-payments/{id}/salary-lines", async ({ request, response }) => {
      bodies.push(await request.json());
      return response(200).json({ data: salary });
    }),
  );
  return bodies;
}

function failTheList() {
  const asked = vi.fn();
  server.use(
    http.get("/employee-payments", ({ response }) => {
      asked();
      return response(500).json(errorBody("internal", "Algo deu errado."));
    }),
  );
  return asked;
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-11-14T13:00:00Z") });
});

afterEach(() => {
  vi.useRealTimers();
});

describe("ReconciliationPage", () => {
  it("shows the net, what was launched, what was paid and the difference of each person", async () => {
    serve([aRow("Ana Souza", 270_000, 300_000), aRow("Pedro Alves", 235_000, 235_000), aRow("Maria Lima", 310_000, 290_000, 290_000)]);
    const { container } = renderPayrollPage(<ReconciliationPage />);

    const table = await screen.findByRole("table", { name: "Conciliação do líquido com o salário de 10/2026" });
    expect(within(table).getByRole("row", { name: /Ana Souza/ })).toHaveTextContent(/2\.700,00.*3\.000,00.*300,00.*Diferença/);
    expect(within(table).getByRole("row", { name: /Pedro Alves/ })).toHaveTextContent("Confere");
    expect(within(table).getByRole("row", { name: /Maria Lima/ })).toHaveTextContent("Diferença, já com pagamento");
    expect(within(table).getAllByRole("button")).toHaveLength(1);
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("uses the accountant's net after the confirmation, with one line in the salary", async () => {
    const bodies = serve([aRow("Ana Souza", 270_000, 300_000)]);
    renderPayrollPage(<ReconciliationPage />);
    const user = userEvent.setup();

    await user.click(await screen.findByRole("button", { name: "Usar o líquido do contador para Ana Souza" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(dialog).toHaveTextContent(/passa de R\$\s3\.000,00 para R\$\s2\.700,00/);
    expect(bodies).toEqual([]);
    await user.click(within(dialog).getByRole("button", { name: "Usar o líquido do contador" }));

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toEqual({
      version: 4,
      lines: [{ name: NET_LINE_NAME, kind: "deduct", amount: 30_000, notes: null }],
    });
  });

  it("changes nothing when the salary is no longer the one shown", async () => {
    const bodies = serve([aRow("Ana Souza", 270_000, 300_000)], 280_000);
    renderPayrollPage(<ReconciliationPage />);
    const user = userEvent.setup();

    await user.click(await screen.findByRole("button", { name: "Usar o líquido do contador para Ana Souza" }));
    const dialog = await screen.findByRole("alertdialog");
    await user.click(within(dialog).getByRole("button", { name: "Usar o líquido do contador" }));

    expect(await within(dialog).findByText("O salário mudou enquanto você conferia. Confira os valores de novo.")).toBeInTheDocument();
    expect(bodies).toEqual([]);
  });

  it.each([
    ["the owner", undefined, "cancele o pagamento e registre de novo com o valor certo."],
    [
      "who can't cancel it",
      restrictedTo("payroll:read", "employee_payment:read", "employee_payment:create", "partner:read", "category:read"),
      "peça a quem pode cancelar o pagamento e registrar de novo com o valor certo.",
    ],
  ])("tells %s what to do about a salary registered by hand", async (_who, membership, way) => {
    serve([aRow("Ana Souza", 270_000, 300_000)]);
    server.use(
      http.put("/employee-payments/{id}/salary-lines", ({ response }) =>
        response(422).json(errorBody("not_scheduled_salary", "Só o salário automático pode ser ajustado.")),
      ),
    );
    renderPayrollPage(<ReconciliationPage />, membership ? { membership } : undefined);
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Usar o líquido do contador para Ana Souza" }));
    const dialog = await screen.findByRole("alertdialog");
    await user.click(within(dialog).getByRole("button", { name: "Usar o líquido do contador" }));

    expect(await within(dialog).findByText(`Este salário foi registrado à mão: ${way}`)).toBeInTheDocument();
  });

  it("says the vale of another month behind a difference, and that using the net gives it back", async () => {
    const bodies = serve([aRow("João", 300_000, 219_999)], 219_999, [VALE]);
    renderPayrollPage(<ReconciliationPage />);
    const user = userEvent.setup();

    const reason = await screen.findByText("Já descontado: R$ 800,01 do vale de 09/2026");
    expect(reason.closest("td")).toHaveTextContent(/^\+R\$ 800,01Já descontado/);
    expect(reason.closest("tr")).toHaveTextContent("Diferença");
    await user.click(screen.getByRole("button", { name: "Usar o líquido do contador para João" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(dialog).toHaveAccessibleDescription(/O funcionário vai receber de volta os R\$\s800,01 do vale\./);
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
    await user.click(within(dialog).getByRole("button", { name: "Usar o líquido do contador" }));

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0].lines).toEqual([{ name: NET_LINE_NAME, kind: "add", amount: 80_001, notes: null }]);
  });

  it.each([
    ["two months", 300_000, [VALE, { ...VALE, advance_id: "older", month: "2026-08", amount: 20_000 }], "R$ 1.000,01 do vale de 08/2026 e de 09/2026", "R$ 800,01 do vale."],
    ["two vales of one month", 320_000, [VALE, { ...VALE, advance_id: "other", amount: 20_000 }], "R$ 1.000,01 do vale de 09/2026", "os R$ 1.000,01 do vale."],
  ])("adds up %s and gives back at most the difference", async (_what, net, taken, reason, back) => {
    serve([aRow("João", net, 219_999)], 219_999, taken);
    renderPayrollPage(<ReconciliationPage />);

    expect(await screen.findByText(`Já descontado: ${reason}`)).toBeInTheDocument();
    await userEvent.setup().click(screen.getByRole("button", { name: "Usar o líquido do contador para João" }));
    expect(await screen.findByText(`O funcionário vai receber de volta ${back}`)).toBeInTheDocument();
  });

  it.each([
    ["a difference that no vale of another month explains", 300_000, []],
    ["a server that doesn't answer them yet", 300_000, undefined],
    ["a net smaller than what was launched", 200_000, [VALE]],
  ])("gives no reason for %s", async (_what, net, taken) => {
    serve([aRow("João", net, 219_999)], 219_999, taken);
    const { queryClient } = renderPayrollPage(<ReconciliationPage />);

    await userEvent.setup().click(await screen.findByRole("button", { name: "Usar o líquido do contador para João" }));
    const dialog = await screen.findByRole("alertdialog");
    await waitFor(() => expect(queryClient.isFetching()).toBe(0));
    expect(dialog).not.toHaveTextContent("de volta");
    expect(screen.queryByText(/^Já descontado/)).not.toBeInTheDocument();
  });

  it("saves nothing while the window hasn't said that a vale goes back", async () => {
    const bodies = serve([aRow("João", 300_000, 219_999)], 219_999, [VALE]);
    server.use(
      http.get("/employee-payments", ({ response }) => response(500).json(errorBody("internal", "Algo deu errado.")), { once: true }),
    );
    renderPayrollPage(<ReconciliationPage />);
    const user = userEvent.setup();

    await user.click(await screen.findByRole("button", { name: "Usar o líquido do contador para João" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(dialog).not.toHaveTextContent("de volta");
    await user.click(within(dialog).getByRole("button", { name: "Usar o líquido do contador" }));
    expect(await within(dialog).findByText(NOT_SAVED_YET)).toBeInTheDocument();
    expect(bodies).toEqual([]);

    expect(await within(dialog).findByText("O funcionário vai receber de volta os R$ 800,01 do vale.")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Usar o líquido do contador" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
  });

  it("says that the vales couldn't be checked, and tries again from the page", async () => {
    serve([aRow("João", 300_000, 219_999)], 219_999, [VALE]);
    server.use(
      http.get("/employee-payments", ({ response }) => response(500).json(errorBody("internal", "Algo deu errado.")), { once: true }),
    );
    renderPayrollPage(<ReconciliationPage />);

    expect(await screen.findByText(UNCHECKED)).toBeInTheDocument();
    expect(screen.queryByText(/^Já descontado/)).not.toBeInTheDocument();
    await userEvent.setup().click(screen.getByRole("button", { name: "Tentar de novo" }));

    expect(await screen.findByText("Já descontado: R$ 800,01 do vale de 09/2026")).toBeInTheDocument();
    expect(screen.queryByText(UNCHECKED)).not.toBeInTheDocument();
  });

  it("lets the person go on while the list keeps failing, saying the vale from the salary itself", async () => {
    const bodies = serve([aRow("João", 300_000, 219_999)], 219_999, [VALE]);
    const asked = failTheList();
    renderPayrollPage(<ReconciliationPage />);
    const user = userEvent.setup();

    await user.click(await screen.findByRole("button", { name: "Usar o líquido do contador para João" }));
    const dialog = await screen.findByRole("alertdialog");
    await within(dialog).findByText(UNCHECKED_IN_WINDOW);
    expect(asked).toHaveBeenCalledTimes(1);
    await user.click(within(dialog).getByRole("button", { name: "Tentar de novo" }));
    await waitFor(() => expect(asked).toHaveBeenCalledTimes(2));
    expect(await within(dialog).findByText(UNCHECKED_IN_WINDOW)).toBeInTheDocument();

    await user.click(within(dialog).getByRole("button", { name: "Usar o líquido do contador" }));
    expect(await within(dialog).findByText(NOT_SAVED_YET)).toBeInTheDocument();
    expect(within(dialog).getByText("O funcionário vai receber de volta os R$ 800,01 do vale.")).toBeInTheDocument();
    expect(within(dialog).queryByText(UNCHECKED_IN_WINDOW)).not.toBeInTheDocument();
    expect(bodies).toEqual([]);

    await user.click(within(dialog).getByRole("button", { name: "Usar o líquido do contador" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0].lines).toEqual([{ name: NET_LINE_NAME, kind: "add", amount: 80_001, notes: null }]);
  });

  it("answers the confirmation without waiting for a list that never comes", async () => {
    const bodies = serve([aRow("João", 300_000, 219_999)], 219_999, [VALE]);
    server.use(
      http.get("/employee-payments", async ({ response }) => {
        await delay("infinite");
        return response(500).json(errorBody("internal", "Algo deu errado."));
      }),
    );
    renderPayrollPage(<ReconciliationPage />);
    const user = userEvent.setup();

    await user.click(await screen.findByRole("button", { name: "Usar o líquido do contador para João" }));
    const dialog = await screen.findByRole("alertdialog");
    await user.click(within(dialog).getByRole("button", { name: "Usar o líquido do contador" }));
    expect(await within(dialog).findByText(NOT_SAVED_YET)).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Cancelar" })).toBeEnabled();
    await user.click(within(dialog).getByRole("button", { name: "Usar o líquido do contador" }));

    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(bodies).toHaveLength(1);
  });

  it("saves at once a salary without a vale while the list fails, and says nothing of vales when the net is smaller", async () => {
    const bodies = serve([aRow("João", 300_000, 219_999), aRow("Ana Souza", 200_000, 219_999)], 219_999, []);
    failTheList();
    renderPayrollPage(<ReconciliationPage />);
    const user = userEvent.setup();
    await screen.findByText(UNCHECKED);

    await user.click(screen.getByRole("button", { name: "Usar o líquido do contador para Ana Souza" }));
    const smaller = await screen.findByRole("alertdialog");
    expect(within(smaller).queryByText(UNCHECKED_IN_WINDOW)).not.toBeInTheDocument();
    await user.click(within(smaller).getByRole("button", { name: "Cancelar" }));

    await user.click(await screen.findByRole("button", { name: "Usar o líquido do contador para João" }));
    const dialog = await screen.findByRole("alertdialog");
    await within(dialog).findByText(UNCHECKED_IN_WINDOW);
    await user.click(within(dialog).getByRole("button", { name: "Usar o líquido do contador" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
  });

  it("neither reads nor shows the vale without employee_payment:read", async () => {
    serve([aRow("João", 300_000, 219_999)], 219_999, [VALE]);
    const asked = vi.fn();
    server.use(
      http.get("/employee-payments", ({ response }) => {
        asked();
        return response(403).json(errorBody("forbidden", "Sem permissão."));
      }),
    );
    const { queryClient } = renderPayrollPage(<ReconciliationPage />, { membership: restrictedTo("payroll:read") });

    expect(await screen.findByRole("row", { name: /João/ })).toHaveTextContent("+R$ 800,01");
    await waitFor(() => expect(queryClient.isFetching()).toBe(0));
    expect(asked).not.toHaveBeenCalled();
    expect(screen.queryByText(/^Já descontado/)).not.toBeInTheDocument();
  });

  it("only shows the difference to who can't register employee payments", async () => {
    serve([aRow("Ana Souza", 270_000, 300_000)]);
    renderPayrollPage(<ReconciliationPage />, { membership: restrictedTo("payroll:read") });

    const table = await screen.findByRole("table");
    expect(within(table).queryByRole("button")).not.toBeInTheDocument();
    expect(within(table).queryByRole("link")).not.toBeInTheDocument();
  });
});
