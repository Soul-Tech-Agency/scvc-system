import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { setViewportWidth } from "@/test/match-media";
import { restrictedTo } from "@/test/render";

import { renderPage } from "@/features/finance/test/helpers";

import { aMonthSummary } from "../test/factories";
import { apiError, failWith, serveMonths } from "../test/serve";
import { lastClosedMonth, nextMonthToClose } from "../lib/months";
import { MonthsPage, defaultCloseYear } from "./months-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const ROWS = [
  aMonthSummary({ month: "2026-12", closed_accounts: 0, required_accounts: 4 }),
  aMonthSummary({ month: "2026-11", closed_accounts: 2, required_accounts: 4 }),
  aMonthSummary({ month: "2026-10", state: "closed", closed_accounts: 4, required_accounts: 4 }),
  aMonthSummary({ month: "2026-09", state: "reopened", closed_accounts: 4, required_accounts: 4 }),
  aMonthSummary({ month: "2026-08", state: "closed", changed_after_close: true, closed_accounts: 4, required_accounts: 4 }),
];

describe("MonthsPage", () => {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-12-10T12:00:00Z") });
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("lists the months with their states and the last closed month (AC-29)", async () => {
    serveMonths((year) => (year === 2026 ? ROWS : []));
    renderPage(<MonthsPage />, { searchParams: "?ano=2026" });

    const table = await screen.findByRole("table", { name: "Meses do fechamento, do mais recente para o mais antigo" });
    expect(await screen.findByText("Último mês fechado no financeiro: outubro de 2026")).toBeInTheDocument();
    expect(within(table).getByRole("link", { name: "Abrir novembro de 2026" })).toHaveAttribute(
      "href",
      "/financeiro/fechamento/2026-11",
    );
    expect(within(table).getAllByText("Fechado no financeiro")).toHaveLength(2);
    expect(within(table).getByText("Reaberto")).toBeInTheDocument();
    expect(within(table).getByText("Alterado após o fechamento")).toBeInTheDocument();
    expect(within(table).getByText("2 de 4")).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("says no month was closed yet", async () => {
    serveMonths(() => [aMonthSummary()]);
    renderPage(<MonthsPage />, { searchParams: "?ano=2026" });
    expect(await screen.findByText("Nenhum mês fechado ainda.")).toBeInTheDocument();
  });

  it("changes the year, focuses the first month and counts them", async () => {
    const served = serveMonths((year) => (year === 2025 ? [aMonthSummary({ month: "2025-12" })] : ROWS));
    const user = userEvent.setup();
    renderPage(<MonthsPage />, { searchParams: "?ano=2026" });
    await screen.findByRole("link", { name: "Abrir dezembro de 2026" });
    await user.click(screen.getByRole("combobox", { name: "Ano" }));
    await user.click(await screen.findByRole("option", { name: "2025" }));
    await waitFor(() => expect(served.queries.some((query) => query.get("year") === "2025")).toBe(true));
    await waitFor(() => expect(document.activeElement).toBe(screen.getByRole("link", { name: "Abrir dezembro de 2025" })));
    expect(screen.getByText("1 mês.")).toBeInTheDocument();
  });

  it("shows the empty state with the link to register an account", async () => {
    serveMonths(() => []);
    renderPage(<MonthsPage />, { searchParams: "?ano=2026" });
    expect(await screen.findByRole("heading", { name: "Nenhuma conta para fechar" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Cadastrar conta" })).toHaveAttribute("href", "/financeiro/contas/nova");
  });

  it("shows the API's message with a retry", async () => {
    failWith("get", "/period-closes/months", 500, apiError("internal", "Erro interno. Tente novamente."));
    renderPage(<MonthsPage />, { searchParams: "?ano=2026" });
    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });

  it("is closed to members without the permissions", () => {
    renderPage(<MonthsPage />, { membership: restrictedTo("title:read") });
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("shows each month as one link on a phone", async () => {
    setViewportWidth(360);
    serveMonths(() => ROWS);
    renderPage(<MonthsPage />, { searchParams: "?ano=2026" });
    expect(await screen.findByText("2 de 4 contas fechadas")).toBeInTheDocument();
  });

  it("starts at the year of the month to close next", () => {
    expect(lastClosedMonth(ROWS)).toBe("2026-10");
    expect(nextMonthToClose("2024-12", null)).toBe("2025-01");
    expect(nextMonthToClose(null, "2023-04")).toBe("2023-04");
    expect(defaultCloseYear("2025-01")).toBe(2025);
    expect(defaultCloseYear(null, "2027-01")).toBe(2026);
  });

  it("opens on the year after the last closed month (m5)", async () => {
    const served = serveMonths((year) => {
      if (year === 2024) return [aMonthSummary({ month: "2024-12", state: "closed" })];
      if (year < 2024) return [];
      return [aMonthSummary({ month: `${year}-12` })];
    });
    renderPage(<MonthsPage />);
    expect(await screen.findByRole("link", { name: "Abrir dezembro de 2025" })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Ano" })).toHaveTextContent("2025");
    expect(served.queries.filter((query) => query.get("year") === "2025").length).toBeGreaterThan(0);
  });

  it("opens on the first close month's year when nothing is closed (m5)", async () => {
    serveMonths((year) => {
      if (year === 2025) return [aMonthSummary({ month: "2025-12" }), aMonthSummary({ month: "2025-03" })];
      if (year < 2025) return [];
      return [aMonthSummary({ month: `${year}-12` })];
    });
    renderPage(<MonthsPage />);
    expect(await screen.findByRole("link", { name: "Abrir março de 2025" })).toBeInTheDocument();
  });
});
