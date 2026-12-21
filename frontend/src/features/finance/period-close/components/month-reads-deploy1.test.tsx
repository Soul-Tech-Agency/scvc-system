import { configure, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { renderPage } from "@/features/finance/test/helpers";

import { MONTH, aMonthAccount, aMonthDetail, aMonthSummary } from "../test/factories";
import { serveMonth, serveMonths } from "../test/serve";
import { MonthPage } from "./month-page";
import { MonthsPage } from "./months-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

describe("month reads with the month writes off (deploy 1)", () => {
  it("draws no Fechar mês on an open month whose accounts are all closed, for the owner", async () => {
    serveMonth(() =>
      aMonthDetail({
        state: "open",
        closed_at: null,
        closed_by_name: null,
        history: [],
        marks: [],
        accounts: [aMonthAccount({ state: "closed", last_closed_month: MONTH })],
      }),
    );
    renderPage(<MonthPage month={MONTH} />);

    expect(await screen.findByText("Sicredi Principal")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Fechar mês" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Reabrir mês" })).not.toBeInTheDocument();
  });

  it("shows an account the API did not reconcile (cap fields null) with a dash and the Conciliar action", async () => {
    serveMonth(() =>
      aMonthDetail({
        accounts: [
          aMonthAccount({
            state: "open",
            difference_cents: null,
            can_close: null,
            balances: { as_of: "2026-07-31", statement_cents: null, system_cents: 39500, difference_cents: null },
          }),
        ],
      }),
    );
    renderPage(<MonthPage month={MONTH} />);

    const row = (await screen.findByText("Sicredi Principal")).closest("tr")!;
    expect(within(row).getAllByText("—").length).toBeGreaterThan(0);
    expect(within(row).getByRole("link", { name: /Conciliar/ })).toBeInTheDocument();
  });

  it("lists every month as open when no month has a close", async () => {
    serveMonths(() => [
      aMonthSummary({ month: "2026-07", state: "open", closed_accounts: 0, required_accounts: 2 }),
      aMonthSummary({ month: "2026-06", state: "open", closed_accounts: 0, required_accounts: 2 }),
    ]);
    renderPage(<MonthsPage />);

    expect(await screen.findByText("07/2026")).toBeInTheDocument();
    expect(screen.getByText("06/2026")).toBeInTheDocument();
    expect(screen.queryByText("Fechado")).not.toBeInTheDocument();
    expect(screen.queryByText("Reaberto")).not.toBeInTheDocument();
  });
});
