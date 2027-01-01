import { configure, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { aTransaction } from "@/features/finance/test/factories";
import { renderPage } from "@/features/finance/test/helpers";
import { seriousAxeViolations } from "@/test/axe";

import { ACCOUNT_ID, MONTH, aMonthDetail, aReconciliation } from "../test/factories";
import { serveMonth, serveMovements, serveReconciliation } from "../test/serve";
import { ReconciliationPage } from "./reconciliation-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const STATEMENT_HREF = `/financeiro/lancamentos?conta=${ACCOUNT_ID}&periodo=personalizado&de=2026-07-01&ate=2026-07-31`;

function rows(count: number) {
  return Array.from({ length: count }, (_, index) =>
    aTransaction({
      id: `01960000-0000-7000-8000-${String(index).padStart(12, "0")}`,
      account_id: ACCOUNT_ID,
      occurred_on: "2026-07-20",
      description: `Movimento ${index + 1}`,
    }),
  );
}

function serveCash(count: number, total?: number, movements = rows(count)) {
  serveMonth(() => aMonthDetail());
  serveReconciliation(() =>
    aReconciliation({
      account: { id: ACCOUNT_ID, name: "Caixa da balança", kind: "cash" },
      statement_mode: "without_statement",
      statement: null,
      missing_in_system: [],
      missing_in_statement: [],
    }),
  );
  return serveMovements(movements, total);
}

describe("CashMovements (m6)", () => {
  it("shows the partial count before the link when the month has more than 50 entries", async () => {
    const served = serveCash(50, 132);
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);

    expect(await screen.findByRole("heading", { name: "Movimentos de julho de 2026 (132)" })).toBeInTheDocument();
    expect(screen.getAllByText(/^Movimento \d+$/)).toHaveLength(50);
    const count = screen.getByText("Mostrando 50 de 132");
    const link = screen.getByRole("link", { name: "Ver no extrato completo" });
    expect(link).toHaveAttribute("href", STATEMENT_HREF);
    expect(count.parentElement).toBe(link.parentElement);
    expect(count.compareDocumentPosition(link) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(count.parentElement).toHaveTextContent("Mostrando 50 de 132 · Ver no extrato completo");
    expect(served.queries[0]?.get("per_page")).toBe("50");
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("draws a payroll line the member may not see as in the extrato (#158)", async () => {
    const [plain, hidden] = rows(2);
    serveCash(2, 2, [plain, { ...hidden, description: "Pagamento de pessoal", payroll_hidden: true }]);
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);

    expect((await screen.findByText("Pagamento de pessoal")).parentElement).toHaveClass("text-muted-foreground");
    expect(screen.getByText("Movimento 1").closest("td")).not.toHaveClass("text-muted-foreground");
  });

  it("formats a total in the thousands with the pt-BR separator", async () => {
    serveCash(50, 1250);
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);

    expect(await screen.findByText("Mostrando 50 de 1.250")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Movimentos de julho de 2026 (1.250)" })).toBeInTheDocument();
  });

  it("shows only the link with exactly 50 entries", async () => {
    serveCash(50, 50);
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);

    expect(await screen.findByRole("heading", { name: "Movimentos de julho de 2026 (50)" })).toBeInTheDocument();
    expect(screen.getAllByText(/^Movimento \d+$/)).toHaveLength(50);
    expect(screen.queryByText(/Mostrando/)).not.toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: "Ver no extrato completo" })).toHaveLength(1);
  });

  it("shows only the link with fewer than 50 entries", async () => {
    serveCash(46);
    renderPage(<ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />);

    expect(await screen.findByRole("heading", { name: "Movimentos de julho de 2026 (46)" })).toBeInTheDocument();
    expect(screen.getAllByText(/^Movimento \d+$/)).toHaveLength(46);
    expect(screen.queryByText(/Mostrando/)).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver no extrato completo" })).toHaveAttribute("href", STATEMENT_HREF);
  });
});
