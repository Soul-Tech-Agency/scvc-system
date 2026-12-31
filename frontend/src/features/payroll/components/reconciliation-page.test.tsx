import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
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

function serve(rows: ReconciliationRow[], amount = 300_000) {
  const bodies: components["schemas"]["SetSalaryLinesBody"][] = [];
  const salary = anEmployeePayment({ id: PAYMENT_ID, origin: "scheduled_salary", amount, version: 4 });
  server.use(
    http.get("/payroll/reconciliation", ({ response }) => response(200).json({ data: rows })),
    http.get("/employee-payments/{id}", ({ response }) => response(200).json({ data: salary })),
    http.put("/employee-payments/{id}/salary-lines", async ({ request, response }) => {
      bodies.push(await request.json());
      return response(200).json({ data: salary });
    }),
  );
  return bodies;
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

  it("only shows the difference to who can't register employee payments", async () => {
    serve([aRow("Ana Souza", 270_000, 300_000)]);
    renderPayrollPage(<ReconciliationPage />, { membership: restrictedTo("payroll:read") });

    const table = await screen.findByRole("table");
    expect(within(table).queryByRole("button")).not.toBeInTheDocument();
    expect(within(table).queryByRole("link")).not.toBeInTheDocument();
  });
});
