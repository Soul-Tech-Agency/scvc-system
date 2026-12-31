import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import type { ReactElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import { monthEnd } from "@/lib/month";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { AREA_ID, EMPLOYEE_LUIZ, JOAO, JOAO_ID, aResponsible, aSummary, someFigures } from "../test/factories";
import { errorJson, type Served, wire } from "../test/helpers";
import { MonthSummaryPage } from "./month-summary-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

function serveSummary(summary = aSummary()): Served {
  const served: Served = { queries: [] };
  server.use(
    http.get("/tasks/summary", ({ request, response }) => {
      served.queries.push(new URL(request.url).searchParams);
      return response(200).json(wire({ data: summary }));
    }),
  );
  return served;
}

function renderPage(
  ui: ReactElement,
  { membership, searchParams = "" }: { membership?: ActiveCompany["membership"]; searchParams?: string } = {},
) {
  return renderInCompany(
    <NuqsTestingAdapter searchParams={searchParams} hasMemory>
      {ui}
    </NuqsTestingAdapter>,
    membership ? { membership } : {},
  );
}

const summary = aSummary({
  responsibles: [
    { ...JOAO, figures: someFigures({ open: 4, overdue: 1, due_today: 0, created_in_month: 5, on_time_percent: 75 }) },
    { ...aResponsible({ id: "u9", user_id: "u9", name: "Maria", member: false, status: "removed" }), figures: someFigures({ open: 1, on_time_percent: null }) },
    { ...aResponsible({ id: "u8", user_id: "u8", name: null, member: false, status: "removed" }), figures: someFigures() },
    { ...EMPLOYEE_LUIZ, figures: someFigures({ open: 2 }) },
  ],
});

describe("MonthSummaryPage", () => {
  beforeEach(() => {
    resetNavigation();
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-10-17T15:00:00Z"));
  });

  afterEach(() => vi.useRealTimers());

  it("shows the month's figures, per person and per area, with links to the list", async () => {
    const served = serveSummary(summary);
    renderPage(<MonthSummaryPage />);

    const people = await screen.findByRole("table", { name: "Tarefas por responsável em outubro de 2026" });
    expect(served.queries[0].get("month")).toBe("2026-10");
    const rows = within(people).getAllByRole("row");
    expect(within(rows[1]).getByRole("rowheader")).toHaveTextContent("João Silva");
    expect(within(rows[1]).getByRole("link", { name: "4, tarefas abertas de João Silva" })).toHaveAttribute(
      "href",
      `/tarefas?responsavel=${JOAO_ID}`,
    );
    expect(within(rows[1]).getByRole("link", { name: "1, tarefas atrasadas de João Silva" })).toHaveAttribute(
      "href",
      `/tarefas?responsavel=${JOAO_ID}&situacao=overdue`,
    );
    expect(within(rows[1]).getByRole("link", { name: "5, tarefas criadas no mês de João Silva" })).toHaveAttribute(
      "href",
      `/tarefas?responsavel=${JOAO_ID}&status=all&periodo=personalizado&de=2026-10-01&ate=2026-10-31`,
    );
    expect(rows[1]).toHaveTextContent("75%");
    expect(within(rows[1]).queryByRole("link", { name: /vencem hoje/ })).not.toBeInTheDocument();
    expect(rows[2]).toHaveTextContent("Maria (não é mais membro)");
    expect(within(rows[2]).queryByRole("link")).not.toBeInTheDocument();
    expect(rows[2]).toHaveTextContent("nenhuma concluída com prazo");
    expect(within(rows[2]).getByText("—")).toHaveAttribute("aria-hidden", "true");
    expect(within(rows[3]).getByRole("rowheader")).toHaveTextContent("—pessoa removida");
    expect(within(rows[3]).getByRole("rowheader").querySelector('[aria-hidden="true"]')).toHaveTextContent("—");
    expect(within(rows[3]).queryByRole("link")).not.toBeInTheDocument();
    expect(rows.at(-1)).toHaveTextContent("Total");

    const areas = screen.getByRole("table", { name: "Tarefas por área em outubro de 2026" });
    expect(within(areas).getByRole("link", { name: "3, tarefas atrasadas em Silos e Armazenagem" })).toHaveAttribute(
      "href",
      `/tarefas?area=${AREA_ID}&situacao=overdue`,
    );
    expect(screen.getByRole("heading", { name: "Em outubro de 2026" })).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("ends Por área with the tasks without an area, and opens them (AC-29)", async () => {
    serveSummary(
      aSummary({
        areas: [
          { id: AREA_ID, name: "Silos e Armazenagem", figures: someFigures() },
          { id: null, name: null, figures: someFigures({ open: 2 }) },
        ],
      }),
    );
    renderPage(<MonthSummaryPage />);

    const areas = await screen.findByRole("table", { name: "Tarefas por área em outubro de 2026" });
    const row = within(areas).getAllByRole("row")[2];
    expect(within(row).getByRole("rowheader")).toHaveTextContent("Sem área");
    expect(within(row).getByRole("link", { name: "2, tarefas abertas sem área" })).toHaveAttribute("href", "/tarefas?area=sem");
  });

  it("moves between months and blocks the future", async () => {
    const served = serveSummary();
    renderPage(<MonthSummaryPage />);
    await screen.findByRole("heading", { name: "Agora" });
    expect(screen.getByRole("button", { name: "Próximo mês" })).toBeDisabled();

    await userEvent.click(screen.getByRole("button", { name: "Mês anterior" }));
    await waitFor(() => expect(served.queries.at(-1)?.get("month")).toBe("2026-09"));
    expect(screen.getByRole("button", { name: "Próximo mês" })).toBeEnabled();
  });

  it("reads the month from the URL", async () => {
    const served = serveSummary();
    renderPage(<MonthSummaryPage />, { searchParams: "mes=2026-02" });
    await screen.findByRole("heading", { name: "Em fevereiro de 2026" });
    expect(served.queries[0].get("month")).toBe("2026-02");
  });

  it("says when the month has nothing", async () => {
    serveSummary(
      aSummary({
        total: someFigures({ open: 0, overdue: 0, due_today: 0, created_in_month: 0, concluded_in_month: 0, on_time_percent: null }),
        responsibles: [],
        areas: [],
      }),
    );
    renderPage(<MonthSummaryPage />, { membership: restrictedTo("task:read") });
    expect(await screen.findByRole("heading", { name: "Nada neste mês" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Registrar tarefa" })).not.toBeInTheDocument();
  });

  it("shows the API's error and no permission", async () => {
    server.use(http.get("/tasks/summary", ({ response }) => response(500).json(errorJson("internal", "Erro interno. Tente novamente."))));
    const { unmount } = renderPage(<MonthSummaryPage />);
    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    unmount();

    renderPage(<MonthSummaryPage />, { membership: restrictedTo() });
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("knows the last day of each month", () => {
    expect(monthEnd("2026-02")).toBe("2026-02-28");
    expect(monthEnd("2028-02")).toBe("2028-02-29");
    expect(monthEnd("2026-12")).toBe("2026-12-31");
  });
});
