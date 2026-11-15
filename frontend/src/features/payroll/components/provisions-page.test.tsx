import { screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { setViewportWidth } from "@/test/match-media";
import { aChargeProfile, aRunSummary } from "@/test/payroll/factories";
import { serveChargeProfiles, serveRuns } from "@/test/payroll/handlers";
import { aProvisionBalance, amounts, serveProvisions } from "@/test/payroll/provisions";
import { renderPayrollPage } from "@/test/payroll/render";

import { ProvisionsPage } from "./provisions-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 90_000 });

const ana = aProvisionBalance();
const jose = aProvisionBalance({
  employee_id: "01960000-0000-7000-8000-0000000e0002",
  employee_name: "José Lima",
  month: amounts(0, 0, 17_000, 4_250),
  balance: amounts(0, 0, 50_000, 11_250),
});
const maria = aProvisionBalance({
  employee_id: "01960000-0000-7000-8000-0000000e0003",
  employee_name: "Maria Souza",
  month: amounts(15_000, 3_000, 2_500, 500),
  balance: amounts(-10_000, -2_000, 60_000, 10_000),
});
const pedro = aProvisionBalance({
  employee_id: "01960000-0000-7000-8000-0000000e0004",
  employee_name: "Pedro Alves",
  month: amounts(0, 0, 0, 0),
  balance: amounts(0, 0, 0, 0),
});
const removed = aProvisionBalance({
  employee_id: "01960000-0000-7000-8000-0000000e0005",
  employee_name: null,
  employee_purged: true,
  month: amounts(0, 0, 0, 0),
  balance: amounts(1_000, 0, 0, 0),
});

const ROWS = [maria, removed, pedro, jose, ana];

function serveScreen({ profileConfirmed = false }: { profileConfirmed?: boolean } = {}) {
  serveChargeProfiles([aChargeProfile({ confirmed: profileConfirmed })]);
  return serveProvisions(ROWS);
}

function bodyRows(table: HTMLElement): HTMLElement[] {
  const body = table.querySelector("tbody");
  return body ? within(body).getAllByRole("row") : [];
}

function firstCellTexts(table: HTMLElement): string[] {
  return bodyRows(table).map((row) => within(row).getAllByRole("cell")[0]?.textContent ?? "");
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-11-14T13:00:00Z") });
  setViewportWidth(1280);
  serveRuns([aRunSummary({ competence: "2026-10-01" })]);
});

afterEach(() => {
  vi.useRealTimers();
});

describe("ProvisionsPage", () => {
  it("shows each employee's balances with charges, the totals and the profile line", async () => {
    const served = serveScreen();
    const { container } = renderPayrollPage(<ProvisionsPage />, { searchParams: "?competencia=2026-10" });

    const table = await screen.findByRole("table", { name: "Saldo das provisões em 10/2026" });
    // N1: the table scrolls in its own named, focusable region (axe scrollable-region-focusable).
    expect(table.parentElement).toBe(screen.getByRole("region", { name: "Saldo das provisões em 10/2026" }));
    expect(table.parentElement).toHaveAttribute("tabindex", "0");
    expect(served.queries[0].get("competence")).toBe("2026-10-01");
    expect(within(table).getAllByRole("columnheader").map((cell) => cell.textContent)).toEqual([
      "Funcionário",
      "Férias (c/ encargos)",
      "13º (c/ encargos)",
      "Total",
      "No mês",
      "Situação",
    ]);
    expect(firstCellTexts(table)).toEqual([
      "Ana Souza",
      "José Lima",
      "Maria Souza",
      "Funcionário removido Este funcionário foi removido do cadastro.",
    ]);
    expect(within(table).getByTitle("Este funcionário foi removido do cadastro.")).toHaveClass("text-muted-foreground");

    const [anaRow, , mariaRow] = bodyRows(table);
    const anaCells = within(anaRow).getAllByRole("cell");
    expect(anaCells[1]).toHaveTextContent(/R\$\s2\.120,10/);
    expect(anaCells[2]).toHaveTextContent(/R\$\s980,00/);
    expect(anaCells[3]).toHaveTextContent(/R\$\s3\.100,10/);
    expect(anaCells[4]).toHaveTextContent(/\+R\$\s570,10/);
    const mariaCells = within(mariaRow).getAllByRole("cell");
    expect(mariaCells[1]).toHaveTextContent(/−R\$\s120,00 saldo negativo/);
    expect(within(mariaRow).getByText("Saldo negativo")).toBeInTheDocument();

    const footer = table.querySelector("tfoot");
    expect(footer).not.toBeNull();
    if (footer) expect(within(footer).getByRole("rowheader")).toHaveTextContent("Total");

    const figures = screen.getByRole("region", { name: "Totais das provisões em 10/2026" });
    expect(within(figures).getByText("Férias").nextElementSibling).toHaveTextContent(/R\$\s2\.010,10/);
    expect(within(figures).getByText("13º").nextElementSibling).toHaveTextContent(/R\$\s2\.292,50/);
    expect(within(figures).getByText("Total").nextElementSibling).toHaveTextContent(/R\$\s4\.302,60/);
    expect(within(figures).getByText("Provisionado no mês").nextElementSibling).toHaveTextContent(/R\$\s992,60/);

    expect(screen.getByText("Saldo no fim de 10/2026 · perfil de encargos de 01/2026")).toBeInTheDocument();
    expect(screen.getByText("Confirmar com o contador")).toBeInTheDocument();
    expect(await seriousAxeViolations(container)).toEqual([]);
  });
});
