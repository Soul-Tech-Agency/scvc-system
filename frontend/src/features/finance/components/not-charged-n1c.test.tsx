import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { setViewportWidth } from "@/test/match-media";

import type { ExpenseForgiven } from "../api/expense-report";
import type { NotChargedEntry } from "../api/not-charged";
import { anExpenseReport, serveExpenseReport } from "../test/expense-report";
import { TITLE_ID, aSettlement, aTitle, anInstallment } from "../test/factories";
import { lastQuery, renderPage, serveCategories, serveTitle, serveTitles } from "../test/helpers";
import { anEntry } from "../test/not-charged";
import { ExpenseReportPage } from "./expense-report-page";
import { TitlePage } from "./title-page";
import { TitlesPage } from "./titles-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

function text(element: Element | null | undefined): string {
  return (element?.textContent ?? "").replace(/ /g, " ");
}

const FOOTNOTE = "Recebido/Pago é só dinheiro. Não cobrado e Perdoado pelo credor não são pagamento.";

function splitTitle(kind: "receivable" | "payable", entries: NotChargedEntry[]) {
  const live = entries.reduce((sum, entry) => (entry.reversed ? sum : sum + entry.amount), 0);
  return {
    ...aTitle({
      kind,
      description: "Manutenção L200",
      amount: 300_000,
      settled_amount: 100_000,
      open_amount: 300_000 - 100_000 - live,
      status: "partial",
      has_settlements: true,
      installments: [
        Object.assign(anInstallment({ number: 1, amount: 150_000, settled: 150_000, open: 0, status: "settled" }), {
          settled_money: 0,
          not_charged: 150_000,
        }),
        Object.assign(
          anInstallment({ number: 2, amount: 150_000, settled: 100_000, open: 50_000, status: "partial", due_on: "2026-12-02" }),
          { settled_money: 100_000, not_charged: 0 },
        ),
      ],
      settlements: [
        Object.assign(
          aSettlement({ kind: "offset", account_id: null, account_name: null, offset: null, amount: 150_000, net: 150_000 }),
          { not_charged: true },
        ),
        aSettlement({ id: "01960000-0000-7000-8000-0000000000f9", amount: 100_000, net: 100_000 }),
      ],
    }),
    not_charged: entries,
    not_charged_amount: live,
  };
}

describe("the conta's page split (N1c)", () => {
  it("shows money and Não cobrado apart in Parcelas, with the footnote", async () => {
    serveTitle(() => splitTitle("receivable", [anEntry({ amount: 150_000 })]));
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const table = await screen.findByRole("table", { name: /parcelas/i });
    expect(within(table).getByRole("columnheader", { name: "Recebido/Pago" })).toBeInTheDocument();
    expect(within(table).getByRole("columnheader", { name: "Não cobrado" })).toBeInTheDocument();
    const rows = within(table).getAllByRole("row");
    expect(text(rows[1])).toContain("Não cobrado");
    expect(text(rows[1])).toContain("R$ 0,00");
    expect(text(rows[2])).toContain("Parcial");
    expect(screen.getByText(FOOTNOTE)).toBeInTheDocument();
    const baixas = screen.getByRole("heading", { name: "Baixas" }).closest("section");
    expect(text(baixas)).toContain("R$ 1.000,00");
    expect(text(baixas)).not.toContain("R$ 1.500,00");
  });

  it("keeps the old table when there is no Não cobrado", async () => {
    serveTitle(() => aTitle({ kind: "payable" }));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const table = await screen.findByRole("table", { name: /parcelas/i });
    expect(within(table).queryByRole("columnheader", { name: "Perdoado" })).not.toBeInTheDocument();
    expect(screen.queryByText(FOOTNOTE)).not.toBeInTheDocument();
  });

  it("names the payable column Perdoado and the parcela Perdoado pelo credor", async () => {
    serveTitle(() => splitTitle("payable", [anEntry({ purpose: "creditor_forgave", amount: 150_000 })]));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const table = await screen.findByRole("table", { name: /parcelas/i });
    expect(within(table).getByRole("columnheader", { name: "Perdoado" })).toBeInTheDocument();
    expect(text(within(table).getAllByRole("row")[1])).toContain("Perdoado pelo credor");
  });

  it("writes (não é mais membro) for a missing name and ends a reversal without a reason", async () => {
    const entries = [
      anEntry({
        offset_id: "01960000-0000-7000-8000-0000000001f2",
        amount: 13_300,
        settled_on: "2026-12-10",
        created_by_name: null,
        reversed: { by_name: null, at: "2026-12-15T15:00:00Z", reason: null },
      }),
      anEntry({ amount: 150_000, created_by_name: null }),
    ];
    serveTitle(() => splitTitle("receivable", entries));
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const section = (await screen.findByRole("heading", { name: "Não cobrado", level: 2 })).closest("section");
    const items = within(section as HTMLElement).getAllByRole("listitem");
    expect(text(items[0])).toContain("Não cobrado: R$ 1.500,00 · Combinado com o dono: não será cobrado. · (não é mais membro), 14/12/2026");
    expect(text(items[1])).toContain("Estornado por (não é mais membro) em 15/12/2026.");
  });
});

describe("the list's Não cobrado filter (N1c)", () => {
  it("sends not_charged=true with Situação Todas, shows the column and the chip", async () => {
    const served = serveTitles(() => [
      Object.assign(aTitle({ kind: "receivable", description: "Manutenção L200", status: "not_charged", open_amount: 0 }), {
        not_charged_amount: 184_000,
      }),
    ]);
    renderPage(<TitlesPage kind="receivable" />, { searchParams: "?nao-cobrado=sim" });
    const table = await screen.findByRole("table");
    await waitFor(() => expect(lastQuery(served).get("not_charged")).toBe("true"));
    expect(lastQuery(served).get("status")).toBeNull();
    expect(within(table).getByRole("columnheader", { name: "Não cobrado" })).toBeInTheDocument();
    expect(within(table).getAllByText("Não cobrado").length).toBeGreaterThan(0);
    expect(screen.getByRole("button", { name: "Só com Não cobrado (remover filtro)" })).toBeInTheDocument();
  });

  it("shows the selo beside another status", async () => {
    serveTitles(() => [Object.assign(aTitle({ kind: "receivable", status: "partial" }), { not_charged_amount: 13_300 })]);
    renderPage(<TitlesPage kind="receivable" />);
    expect(await screen.findByText("Não cobrado: R$ 133,00", { normalizer: (v) => v.replace(/ /g, " ") })).toBeInTheDocument();
  });

  it("has its own empty state when it is the only filter, in the creditor's words for a payable", async () => {
    serveTitles(() => []);
    renderPage(<TitlesPage kind="payable" />, { searchParams: "?nao-cobrado=sim" });
    expect(await screen.findByRole("heading", { name: "Nenhuma conta com Perdoado pelo credor" })).toBeInTheDocument();
    expect(screen.getByText("Quando o credor perdoar uma conta, ela aparece aqui, com o valor.")).toBeInTheDocument();
  });

  it("is chosen in Mais filtros", async () => {
    const served = serveTitles(() => []);
    serveCategories([]);
    const user = userEvent.setup();
    renderPage(<TitlesPage kind="receivable" />);
    await screen.findByRole("heading", { name: "Nenhuma conta em aberto" });
    await user.click(screen.getByRole("button", { name: /Mais filtros/ }));
    await user.click(await screen.findByRole("combobox", { name: /Não cobrado/ }));
    await user.click(await screen.findByRole("option", { name: "Só com Não cobrado" }));
    const apply = screen.queryByRole("button", { name: /Aplicar|Ver resultados|Mostrar/ });
    if (apply) await user.click(apply);
    await waitFor(() => expect(lastQuery(served).get("not_charged")).toBe("true"));
  });

  it("clears the chosen Situação when the filter is turned on (Situação: Todas)", async () => {
    const served = serveTitles(() => []);
    serveCategories([]);
    const user = userEvent.setup();
    renderPage(<TitlesPage kind="receivable" />, { searchParams: "?situacao=overdue" });
    await waitFor(() => expect(lastQuery(served).get("status")).toBe("overdue"));
    await user.click(screen.getByRole("button", { name: /Mais filtros/ }));
    await user.click(await screen.findByRole("combobox", { name: /Não cobrado/ }));
    await user.click(await screen.findByRole("option", { name: "Só com Não cobrado" }));
    const apply = screen.queryByRole("button", { name: /Aplicar|Ver resultados|Mostrar/ });
    if (apply) await user.click(apply);
    await waitFor(() => expect(lastQuery(served).get("not_charged")).toBe("true"));
    expect(lastQuery(served).get("status")).toBeNull();
  });
});

const FORGIVEN: ExpenseForgiven = {
  total: { forgiven: 320_000, previous_forgiven: 200_000, year_before_forgiven: 0 },
  categories: [
    {
      category_id: "01960000-0000-7000-8000-0000000000e1",
      category_name: "Manutenção",
      removed: false,
      forgiven: 280_000,
      previous_forgiven: 200_000,
      year_before_forgiven: 0,
    },
  ],
  personnel: { forgiven: 40_000, previous_forgiven: 0, year_before_forgiven: 0 },
  outside: {
    grain_purchase: { forgiven: 50_000, previous_forgiven: 0, year_before_forgiven: 0 },
    withheld_taxes: null,
  },
};

describe("the expense report's Perdoado pelo credor (A14)", () => {
  it("shows the summary line and the table apart from the total", async () => {
    const report = { ...anExpenseReport(), forgiven: FORGIVEN };
    serveExpenseReport(report);
    renderPage(<ExpenseReportPage />, { searchParams: "?periodo=mes&mes=2026-10" });
    const summary = (await screen.findByRole("heading", { name: "Perdoado pelo credor", level: 3 })).closest("section");
    expect(text(summary)).toContain("Contas a pagar que o credor perdoou. Não entram em Pago nem no total.");
    expect(text(summary)).toContain("R$ 3.200,00no período");
    expect(text(summary)).toContain("↑ R$ 1.200,00 a mais que setembro de 2026 (+60,0%)");
    expect(text(summary)).toContain("↑ R$ 3.200,00 a mais que outubro de 2025, que não teve perdão (—)");
    const table = screen.getByRole("table", { name: /Perdoado pelo credor por categoria/ });
    expect(table).toHaveAccessibleDescription("Contas a pagar que o credor perdoou. Não entram em Pago nem no total.");
    expect(within(table).getByRole("rowheader", { name: /Manutenção/ })).toBeInTheDocument();
    expect(within(table).getByRole("rowheader", { name: /Pessoal/ })).toBeInTheDocument();
    expect(text(within(table).getByRole("rowheader", { name: "Total perdoado" }).closest("tr"))).toContain("R$ 3.200,00");
    expect(within(table).getByRole("heading", { name: "Fora do total" })).toBeInTheDocument();
    const grain = within(table).getByRole("rowheader", { name: "Compras de grão, fora do total" });
    expect(table.querySelector("tfoot")).toBeNull();
    const order = within(table)
      .getAllByRole("rowheader")
      .map((header) => text(header).trim());
    expect(order).toEqual([
      "Manutenção",
      "PessoalPagamentos a funcionários e folha, sem nomes.",
      "Total perdoado",
      "Fora do total",
      "Compras de grão, fora do total",
    ]);
    expect(grain.closest("tbody")).not.toBe(within(table).getByRole("rowheader", { name: "Total perdoado" }).closest("tbody"));
    expect(within(table).queryByRole("rowheader", { name: /Impostos retidos repassados/ })).not.toBeInTheDocument();
  });

  it("draws nothing when the block is null", async () => {
    serveExpenseReport(anExpenseReport());
    renderPage(<ExpenseReportPage />, { searchParams: "?periodo=mes&mes=2026-10" });
    await screen.findByRole("heading", { name: "Gastos por categoria" });
    expect(screen.queryByText("Perdoado pelo credor")).not.toBeInTheDocument();
  });

  it("lists the rows on a phone", async () => {
    setViewportWidth(360);
    serveExpenseReport(Object.assign(anExpenseReport(), { forgiven: { ...FORGIVEN, personnel: null } }));
    renderPage(<ExpenseReportPage />, { searchParams: "?periodo=mes&mes=2026-10" });
    const list = await screen.findByRole("list", { name: /Perdoado pelo credor por categoria/ });
    expect(text(list)).toContain("Total perdoado, sem pessoal");
  });

  it("draws the withheld taxes row whenever the API sends it", async () => {
    const report = {
      ...anExpenseReport(),
      forgiven: { ...FORGIVEN, outside: { grain_purchase: null, withheld_taxes: { forgiven: 10_000, previous_forgiven: 0, year_before_forgiven: 0 } } },
    };
    serveExpenseReport(report);
    renderPage(<ExpenseReportPage />, { searchParams: "?periodo=mes&mes=2026-10" });
    const table = await screen.findByRole("table", { name: /Perdoado pelo credor por categoria/ });
    expect(within(table).getByRole("rowheader", { name: "Impostos retidos repassados, fora do total" })).toBeInTheDocument();
  });

  it("hides Não cobrar on a list row in the withheld-taxes category (L-4)", async () => {
    serveTitles(() => [aTitle({ kind: "payable", description: "Guia manual", category_system_key: "withheld_tax" })]);
    const user = userEvent.setup();
    renderPage(<TitlesPage kind="payable" />);
    const menus = await screen.findAllByRole("button", { name: "Ações da conta Guia manual" });
    await user.click(menus[0] as HTMLElement);
    await screen.findByRole("menu");
    expect(screen.queryByRole("menuitem", { name: /perdoada pelo credor/ })).not.toBeInTheDocument();
  });
});

