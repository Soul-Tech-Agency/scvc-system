import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { setViewportWidth } from "@/test/match-media";
import { aChargeProfile, aRunSummary } from "@/test/payroll/factories";
import { anError, serveChargeProfiles, serveRuns } from "@/test/payroll/handlers";
import { aProvisionBalance, aStatementRow, amounts, serveProvisions, serveStatement } from "@/test/payroll/provisions";
import { renderPayrollPage } from "@/test/payroll/render";

import { ProvisionsPage } from "./provisions-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 90_000 });

const ana = aProvisionBalance({ balance: amounts(151_666, 41_354, 43_334, 4_666) });
const maria = aProvisionBalance({
  employee_id: "01960000-0000-7000-8000-0000000e0003",
  employee_name: "Maria Souza",
  balance: amounts(-10_000, -2_000, 21_667, 2_333),
});

const anaStatement = [
  aStatementRow({
    competence: "2026-08-01",
    kind: "opening",
    amounts: amounts(100_000, 27_000, 0, 0),
    base_salary: null,
    months_counted: 0,
    balance: amounts(100_000, 27_000, 0, 0),
  }),
  aStatementRow({
    competence: "2026-09-01",
    amounts: amounts(25_833, 7_177, 21_667, 2_333),
    balance: amounts(125_833, 34_177, 21_667, 2_333),
  }),
  aStatementRow({
    competence: "2026-09-01",
    kind: "consumption",
    amounts: amounts(50_000, 13_500, 0, 0),
    base_salary: null,
    balance: amounts(75_833, 20_677, 21_667, 2_333),
    run_type: "vacation",
    version: 1,
    run_id: "01960000-0000-7000-8000-0000000f0001",
    recorded_at: "2026-09-20T13:00:00Z",
  }),
  aStatementRow({
    competence: "2026-09-01",
    kind: "consumption_reversal",
    amounts: amounts(-50_000, -13_500, 0, 0),
    base_salary: null,
    balance: amounts(125_833, 34_177, 21_667, 2_333),
    run_type: "vacation",
    version: 2,
    run_id: "01960000-0000-7000-8000-0000000f0001",
    recorded_at: "2026-10-02T13:00:00Z",
  }),
  aStatementRow({
    competence: "2026-10-01",
    amounts: amounts(25_833, 7_177, 21_667, 2_333),
    balance: amounts(151_666, 41_354, 43_334, 4_666),
  }),
];

const MARIA_MONTHS = ["2025-11", "2025-12", ...Array.from({ length: 10 }, (_, index) => `2026-${String(index + 1).padStart(2, "0")}`)];

const mariaStatement = MARIA_MONTHS.map((month, index) =>
  aStatementRow({
    competence: `${month}-01`,
    amounts: amounts(0, 0, 1_000, 0),
    balance: amounts(-10_000, -2_000, 1_000 * (index + 1), 0),
  }),
);

function rowTexts(table: HTMLElement): string[][] {
  const body = table.querySelector("tbody");
  if (!body) return [];
  return within(body)
    .getAllByRole("row")
    .map((row) => within(row).getAllByRole("cell").map((cell) => cell.textContent?.replace(/\s/g, " ") ?? ""));
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-11-14T13:00:00Z") });
  setViewportWidth(1280);
  serveChargeProfiles([aChargeProfile({ confirmed: true })]);
  serveProvisions([ana, maria]);
  serveRuns([aRunSummary({ competence: "2026-10-01" })]);
});

afterEach(() => {
  vi.useRealTimers();
});

describe("ProvisionStatementSheet", () => {
  it("opens an employee's statement with the opening, accruals, consumption and its reversal", async () => {
    const served = serveStatement({ [ana.employee_id]: anaStatement });
    const onUrlUpdate = vi.fn();
    const { container } = renderPayrollPage(<ProvisionsPage />, { searchParams: "?competencia=2026-10", onUrlUpdate });

    await userEvent.click(await screen.findByRole("button", { name: "Ver extrato de Ana Souza" }));
    const sheet = await screen.findByRole("dialog", { name: "Provisões de Ana Souza" });
    expect(onUrlUpdate.mock.calls.at(-1)?.[0].searchParams.get("funcionario")).toBe(ana.employee_id);
    expect(served.requests[0]).toEqual({ employeeId: ana.employee_id, from: "2025-11-01", to: "2026-10-01" });

    const vacation = await within(sheet).findByRole("table", { name: "Extrato da provisão de férias" });
    expect(rowTexts(vacation)).toEqual([
      ["10/2026", "Provisão do mês (1/12 + 1/3)", "+R$ 258,33", "+R$ 71,77", "R$ 1.930,20", ""],
      ["09/2026", "Estorno do consumo (versão 2)", "+R$ 500,00", "+R$ 135,00", "R$ 1.600,10", "Ver a folha"],
      ["09/2026", "Consumo: folha Férias de 09/2026 (versão 1)", "−R$ 500,00", "−R$ 135,00", "R$ 965,10", "Ver a folha"],
      ["09/2026", "Provisão do mês (1/12 + 1/3)", "+R$ 258,33", "+R$ 71,77", "R$ 1.600,10", ""],
      ["08/2026", "Saldo inicial", "+R$ 1.000,00", "+R$ 270,00", "R$ 1.270,00", ""],
    ]);
    expect(within(vacation).getByRole("link", { name: "Ver a folha Férias de 09/2026, versão 1" })).toHaveAttribute(
      "href",
      "/folha/01960000-0000-7000-8000-0000000f0001?versao=1",
    );
    expect(within(vacation).getByRole("link", { name: "Ver a folha Férias de 09/2026, versão 2" })).toHaveAttribute(
      "href",
      "/folha/01960000-0000-7000-8000-0000000f0001?versao=2",
    );
    const thirteenth = within(sheet).getByRole("table", { name: "Extrato da provisão de 13º salário" });
    expect(rowTexts(thirteenth)).toEqual([
      ["10/2026", "Provisão do mês (1/12)", "+R$ 216,67", "+R$ 23,33", "R$ 480,00", ""],
      ["09/2026", "Provisão do mês (1/12)", "+R$ 216,67", "+R$ 23,33", "R$ 240,00", ""],
    ]);
    expect(within(sheet).queryByRole("button", { name: "Ver anteriores" })).not.toBeInTheDocument();

    // D4 (axe scrollable-region-focusable at 360 px): each table scrolls in its own named, focusable region,
    // with no nested scroller between them.
    for (const [table, name] of [
      [vacation, "Extrato da provisão de férias"],
      [thirteenth, "Extrato da provisão de 13º salário"],
    ] as const) {
      const region = within(sheet).getByRole("region", { name });
      expect(region).toHaveAttribute("tabindex", "0");
      expect(table.parentElement).toBe(region);
      region.focus();
      expect(region).toHaveFocus();
    }

    await userEvent.click(within(sheet).getByRole("button", { name: "Como é calculado" }));
    expect(within(sheet).getByText(/Férias: 1\/12 do mês mais 1\/3 de férias/)).toBeInTheDocument();
    expect(await seriousAxeViolations(container, { modalOpen: true })).toEqual([]);

    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.getByRole("button", { name: "Ver extrato de Ana Souza" })).toHaveFocus();
    expect(onUrlUpdate.mock.calls.at(-1)?.[0].searchParams.has("funcionario")).toBe(false);
  });

  it("states a negative balance and loads earlier months", async () => {
    const served = serveStatement({ [maria.employee_id]: mariaStatement });
    renderPayrollPage(<ProvisionsPage />, {
      searchParams: `?competencia=2026-10&funcionario=${maria.employee_id}`,
    });

    const sheet = await screen.findByRole("dialog", { name: "Provisões de Maria Souza" });
    expect(await within(sheet).findByText("Pago além do provisionado.")).toBeInTheDocument();
    expect(within(sheet).getByText(/−R\$\s120,00/)).toHaveClass("text-destructive");

    await userEvent.click(within(sheet).getByRole("button", { name: "Ver anteriores" }));
    await waitFor(() => expect(served.requests.at(-1)).toMatchObject({ from: "2024-11-01", to: "2026-10-01" }));
  });

  it("titles a removed employee's statement and says why the name is missing", async () => {
    const removed = aProvisionBalance({
      employee_id: "01960000-0000-7000-8000-0000000e0009",
      employee_name: null,
      employee_purged: true,
    });
    serveProvisions([ana, removed]);
    serveStatement({ [removed.employee_id]: anaStatement });
    renderPayrollPage(<ProvisionsPage />, { searchParams: "?competencia=2026-10" });

    await userEvent.click(await screen.findByRole("button", { name: "Ver extrato de Funcionário removido" }));
    const sheet = await screen.findByRole("dialog", { name: "Provisões de funcionário removido" });
    expect(
      within(sheet).getByText(
        "Este funcionário foi removido do cadastro. O nome e o cargo não estão mais disponíveis; os valores continuam na folha.",
      ),
    ).toBeInTheDocument();
  });

  it("shows the statement's error with a retry", async () => {
    serveStatement({}, { failure: { status: 500, body: anError("internal", "Erro interno.") } });
    renderPayrollPage(<ProvisionsPage />, { searchParams: `?competencia=2026-10&funcionario=${ana.employee_id}` });

    const sheet = await screen.findByRole("dialog", { name: "Provisões de Ana Souza" });
    expect(await within(sheet).findByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });

  it("opens full screen at 360 px", async () => {
    setViewportWidth(360);
    serveStatement({ [ana.employee_id]: anaStatement });
    renderPayrollPage(<ProvisionsPage />, { searchParams: "?competencia=2026-10" });

    await userEvent.click(await screen.findByRole("button", { name: "Ver extrato de Ana Souza" }));
    const sheet = await screen.findByRole("dialog", { name: "Provisões de Ana Souza" });
    expect(sheet).toHaveClass("h-svh");
    expect(await within(sheet).findByRole("table", { name: "Extrato da provisão de férias" })).toBeInTheDocument();
  });
});
