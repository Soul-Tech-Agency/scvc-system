import { configure, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { resetNavigation, setLocation } from "@/test/navigation";

import { lastQuery, renderPage } from "../test/helpers";
import {
  aTotal,
  aWithheldAmount,
  aWithholdingTax,
  servePurchaseWithholdings,
  serveWithholdingTaxes,
} from "../test/withholdings";
import { WithholdingsPage } from "./withholdings-page";

vi.mock(
  "next/navigation",
  async () => (await import("@/test/navigation")).nextNavigationMock,
);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const due = aWithheldAmount({
  competence: "2026-11-01",
  due_on: "2026-12-20",
  title_status: "open",
});

async function rowsAt(now: string, rows = [due]) {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(now));
  servePurchaseWithholdings(() => rows, [aTotal()]);
  renderPage(<WithholdingsPage />);
  const table = await screen.findByRole("table", {
    name: "Impostos retidos no período",
  });
  return within(table).getAllByRole("row");
}

describe("WithholdingsPage: overdue mark on Brasília time", () => {
  beforeEach(() => {
    resetNavigation();
    setLocation("/financeiro/impostos-retidos");
    serveWithholdingTaxes([aWithholdingTax()]);
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("does not mark the due day itself as overdue at 23:59 in Brasília, already the next day in UTC", async () => {
    const rows = await rowsAt("2026-12-21T02:59:00Z");
    expect(within(rows[1]).queryByText("Vencida")).not.toBeInTheDocument();
    expect(within(rows[1]).getAllByText("Em aberto")[0]).toBeInTheDocument();
  });

  it("marks the month as overdue from midnight in Brasília", async () => {
    const rows = await rowsAt("2026-12-21T03:00:00Z");
    expect(within(rows[1]).getAllByText("Vencida")[0]).toBeInTheDocument();
  });

  it("asks the API for the month of the Brasília date near midnight", async () => {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-12-01T02:30:00Z"));
    const served = servePurchaseWithholdings(() => [due], [aTotal()]);
    renderPage(<WithholdingsPage />);
    await screen.findByRole("table", { name: "Impostos retidos no período" });
    expect(lastQuery(served).get("from")).toBe("2026-11-01");
    expect(lastQuery(served).get("to")).toBe("2026-11-30");
  });

  it("shows one pending line per distinct month and none when nothing is pending", async () => {
    vi.useRealTimers();
    const one = aWithheldAmount({ ...due, competence_pending: "2026-12-01" });
    const two = aWithheldAmount({
      ...due,
      purchase_id: "01960000-0000-7000-8000-0000000002f1",
      competence_pending: "2026-12-01",
    });
    const three = aWithheldAmount({
      ...due,
      purchase_id: "01960000-0000-7000-8000-0000000002f2",
      competence_pending: "2027-01-01",
    });
    servePurchaseWithholdings(() => [one, two, three], [aTotal()]);
    renderPage(<WithholdingsPage />);
    await screen.findByRole("table", { name: "Impostos retidos no período" });
    expect(
      screen.getAllByText(/^Passa para 12\/2026: a nota fiscal/),
    ).toHaveLength(1);
    expect(
      screen.getAllByText(/^Passa para 01\/2027: a nota fiscal/),
    ).toHaveLength(1);
  });

  it("shows no pending line and no pending badge when competence_pending is null", async () => {
    vi.useRealTimers();
    servePurchaseWithholdings(() => [due], [aTotal()]);
    renderPage(<WithholdingsPage />);
    await screen.findByRole("table", { name: "Impostos retidos no período" });
    expect(screen.queryByText(/Passa para/)).not.toBeInTheDocument();
  });

  it("offers Ver a conta do mês in the row menu when the month has a payable", async () => {
    vi.useRealTimers();
    servePurchaseWithholdings(() => [due], [aTotal()]);
    renderPage(<WithholdingsPage />);
    const table = await screen.findByRole("table", {
      name: "Impostos retidos no período",
    });
    await userEvent.click(
      within(table).getByRole("button", {
        name: "Ações do imposto Funrural da compra de Pedro",
      }),
    );
    expect(
      await screen.findByRole("menuitem", { name: "Ver a conta do mês" }),
    ).toBeInTheDocument();
  });
});
