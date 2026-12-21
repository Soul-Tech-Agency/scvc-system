import { configure, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { renderPage } from "@/features/finance/test/helpers";

import { MONTH_CLOSE_ENABLED } from "../lib/flags";
import { MONTH, aCashAccount, aClosedAccount, aMonthAccount, aMonthDetail } from "../test/factories";
import { serveMonth } from "../test/serve";
import { MonthPage } from "./month-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

describe("month close and reopen hidden for deploy 1", () => {
  it("ships with the company-month writes turned off", () => {
    expect(MONTH_CLOSE_ENABLED).toBe(false);
  });

  it("does not draw Reabrir mês on a closed month", async () => {
    serveMonth(() => aMonthDetail({ state: "closed", accounts: [aClosedAccount()] }));
    renderPage(<MonthPage month={MONTH} />);

    expect(await screen.findByText("Sicredi Principal")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Reabrir mês" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Fechar mês" })).not.toBeInTheDocument();
  });

  it("does not draw Fechar mês on a reopened month", async () => {
    serveMonth(() =>
      aMonthDetail({ state: "reopened", accounts: [aMonthAccount({ state: "closed" }), aCashAccount({ state: "open" })] }),
    );
    renderPage(<MonthPage month={MONTH} />);

    expect(await screen.findByText("Sicredi Principal")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Fechar mês" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Reabrir mês" })).not.toBeInTheDocument();
  });
});
