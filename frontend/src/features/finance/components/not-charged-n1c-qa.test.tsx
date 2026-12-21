import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { setViewportWidth } from "@/test/match-media";

import type { ExpenseForgiven } from "../api/expense-report";
import type { NotChargedEntry } from "../api/not-charged";
import { anExpenseReport, anExpenseCategory, serveExpenseReport } from "../test/expense-report";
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
  return (element?.textContent ?? "").replace(/\u00a0/g, " ");
}

const nbsp = (value: string) => value.replace(/R\$ /g, "R$\u00a0");

type Kind = "receivable" | "payable";

function splitTitle(kind: Kind, entries: NotChargedEntry[], overrides: Record<string, unknown> = {}) {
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
        Object.assign(
          anInstallment({ number: 1, amount: 150_000, settled: 150_000, open: 0, status: "settled" }),
          { settled_money: 50_000, not_charged: 100_000 },
        ),
        Object.assign(
          anInstallment({ number: 2, amount: 150_000, settled: 50_000, open: 100_000, status: "partial", due_on: "2026-12-02" }),
          { settled_money: 50_000, not_charged: 0 },
        ),
      ],
      settlements: [
        Object.assign(
          aSettlement({ kind: "offset", account_id: null, account_name: null, offset: null, amount: 100_000, net: 100_000 }),
          { not_charged: true, offset_purpose: kind === "payable" ? "creditor_forgave" : "not_charged" },
        ),
        aSettlement({ id: "01960000-0000-7000-8000-0000000000f9", amount: 100_000, net: 100_000 }),
      ],
      ...overrides,
    }),
    not_charged: entries,
    not_charged_amount: live,
  };
}

const LIVE = anEntry({ amount: 100_000 });

describe("title.md: the parcelas and the figures (N1c)", () => {
  it("keeps the old column name Recebido on a conta without Não cobrado (title.md, Parcelas: same columns as today)", async () => {
    serveTitle(() => aTitle({ kind: "receivable" }));
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const table = await screen.findByRole("table", { name: /parcelas/i });
    const headers = within(table).getAllByRole("columnheader").map((header) => header.textContent);
    expect(headers).toContain("Recebido");
    expect(headers).not.toContain("Recebido/Pago");
    expect(headers).not.toContain("Não cobrado");
  });

  it("keeps the old column name Pago on a payable without Perdoado (title.md, Parcelas: same columns as today)", async () => {
    serveTitle(() => aTitle({ kind: "payable" }));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const table = await screen.findByRole("table", { name: /parcelas/i });
    const headers = within(table).getAllByRole("columnheader").map((header) => header.textContent);
    expect(headers).toContain("Pago");
  });

  it("shows Pago as the API sends it and the Não cobrado row between Pago and Em aberto", async () => {
    serveTitle(() => splitTitle("receivable", [LIVE]));
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const link = await screen.findByRole("link", { name: nbsp("R$ 1.000,00") });
    expect(link).toHaveAttribute("href", "#nao-cobrado");
    const block = link.closest("dl") ?? link.closest("section");
    const content = text(block);
    expect(content.indexOf("Recebido")).toBeGreaterThan(-1);
    expect(content.indexOf("Não cobrado")).toBeGreaterThan(content.indexOf("Recebido"));
    expect(content.indexOf("Em aberto")).toBeGreaterThan(content.indexOf("Não cobrado"));
    expect(content).toContain("R$ 1.000,00");
  });

  it("shows Recebida for a parcela closed by money and Não cobrado together, Não cobrado when only it closed it", async () => {
    const closedByNotCharged = splitTitle("receivable", [LIVE], {
      installments: [
        Object.assign(anInstallment({ number: 1, amount: 100_000, settled: 100_000, open: 0, status: "settled" }), {
          settled_money: 0,
          not_charged: 100_000,
        }),
        Object.assign(anInstallment({ number: 2, amount: 100_000, settled: 100_000, open: 0, status: "settled", due_on: "2026-12-02" }), {
          settled_money: 40_000,
          not_charged: 60_000,
        }),
      ],
    });
    serveTitle(() => closedByNotCharged);
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const table = await screen.findByRole("table", { name: /parcelas/i });
    const rows = within(table).getAllByRole("row");
    expect(text(rows[1])).toContain("Não cobrado");
    expect(text(rows[2])).toContain("Recebida");
    expect(text(rows[2])).not.toMatch(/Não cobrado(?!.*R\$)/);
  });

  it("does not draw the column or the footnote when every line is reversed", async () => {
    const reversed = anEntry({ amount: 100_000, reversed: { by_name: "Carlos Lima", at: "2026-12-11T15:00:00Z", reason: "Foi lançado na conta errada." } });
    serveTitle(() => splitTitle("receivable", [reversed]));
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const table = await screen.findByRole("table", { name: /parcelas/i });
    expect(within(table).queryByRole("columnheader", { name: "Não cobrado" })).not.toBeInTheDocument();
    expect(screen.queryByText(/é só dinheiro/)).not.toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Não cobrado", level: 2 })).toBeInTheDocument();
  });

  it("uses the payable words in the column, the row and the footnote", async () => {
    serveTitle(() => splitTitle("payable", [anEntry({ purpose: "creditor_forgave", amount: 100_000 })]));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const table = await screen.findByRole("table", { name: /parcelas/i });
    expect(within(table).getByRole("columnheader", { name: "Perdoado" })).toBeInTheDocument();
    expect(screen.getByText("Recebido/Pago é só dinheiro. Não cobrado e Perdoado pelo credor não são pagamento.")).toBeInTheDocument();
    expect(screen.getByText("Perdoado pelo credor", { selector: "dt" })).toBeInTheDocument();
  });

  it("gives each parcela block on a phone its Não cobrado pair and the footnote", async () => {
    setViewportWidth(360);
    serveTitle(() => splitTitle("receivable", [LIVE]));
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const heading = await screen.findByRole("heading", { name: "Parcelas" });
    const section = heading.closest("section") as HTMLElement;
    expect(within(section).getAllByText("Não cobrado", { selector: "dt" })).toHaveLength(2);
    expect(within(section).getByText(/é só dinheiro/)).toBeInTheDocument();
  });

  it("keeps a barter baixa as Compensado na troca and hides every not_charged row", async () => {
    serveTitle(() =>
      splitTitle("receivable", [LIVE], {
        settlements: [
          Object.assign(
            aSettlement({ kind: "offset", account_id: null, account_name: null, offset: null, amount: 100_000, net: 100_000 }),
            { not_charged: true, offset_purpose: "not_charged" },
          ),
          Object.assign(
            aSettlement({
              id: "01960000-0000-7000-8000-0000000000fa",
              kind: "offset",
              account_id: null,
              account_name: null,
              amount: 20_000,
              net: 20_000,
              offset: { id: "01960000-0000-7000-8000-0000000000fb", kind: "barter" } as never,
            }),
            { not_charged: false, offset_purpose: "barter" },
          ),
        ],
      }),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const baixas = (await screen.findByRole("heading", { name: "Baixas" })).closest("section");
    expect(text(baixas)).toContain("Compensado na troca");
    expect(text(baixas)).toContain("R$ 200,00");
    expect(text(baixas)).not.toContain("R$ 1.000,00");
  });

  it("says there is no baixa when only Não cobrado rows exist", async () => {
    serveTitle(() => splitTitle("receivable", [LIVE], { settlements: [Object.assign(aSettlement({ kind: "offset", account_id: null, account_name: null, offset: null }), { not_charged: true })] }));
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    expect(await screen.findByText("Nenhuma baixa nesta conta.")).toBeInTheDocument();
  });

  it("lists the lines newest first by reading the API's oldest-first array backwards", async () => {
    const older = anEntry({ offset_id: "01960000-0000-7000-8000-0000000001f2", amount: 13_300, settled_on: "2026-12-01", reason: "Primeiro motivo registrado." });
    const newer = anEntry({ offset_id: "01960000-0000-7000-8000-0000000001f3", amount: 20_000, settled_on: "2026-12-09", reason: "Segundo motivo registrado." });
    serveTitle(() => splitTitle("receivable", [older, newer]));
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const section = (await screen.findByRole("heading", { name: "Não cobrado", level: 2 })).closest("section") as HTMLElement;
    const items = within(section).getAllByRole("listitem");
    expect(text(items[0])).toContain("Segundo motivo registrado.");
    expect(text(items[1])).toContain("Primeiro motivo registrado.");
  });

  it("keeps the estorno button's name when the name of who recorded it is missing", async () => {
    serveTitle(() => splitTitle("receivable", [anEntry({ amount: 100_000, created_by_name: null })]));
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    expect(
      await screen.findByRole("button", { name: nbsp("Estornar o Não cobrado de 14/12/2026, R$ 1.000,00") }),
    ).toBeInTheDocument();
    expect(screen.getByText(/\(não é mais membro\), 14\/12\/2026/)).toBeInTheDocument();
  });
});

describe("titles.md: the Não cobrado filter (N1c)", () => {
  it("names the control, the option and the chip in the creditor's words for a payable", async () => {
    serveTitles(() => [
      Object.assign(aTitle({ kind: "payable", status: "not_charged", open_amount: 0 }), { not_charged_amount: 50_000 }),
    ]);
    renderPage(<TitlesPage kind="payable" />, { searchParams: "?nao-cobrado=sim" });
    expect(await screen.findByRole("button", { name: "Só com Perdoado pelo credor (remover filtro)" })).toBeInTheDocument();
    const table = await screen.findByRole("table");
    expect(within(table).getByRole("columnheader", { name: "Perdoado" })).toBeInTheDocument();
  });

  it("removes the filter and the column when the chip is clicked", async () => {
    const served = serveTitles(() => []);
    renderPage(<TitlesPage kind="receivable" />, { searchParams: "?nao-cobrado=sim" });
    await userEvent.click(await screen.findByRole("button", { name: "Só com Não cobrado (remover filtro)" }));
    await waitFor(() => expect(lastQuery(served).get("not_charged")).toBeNull());
    expect(screen.queryByRole("button", { name: /Só com Não cobrado/ })).not.toBeInTheDocument();
  });

  it("restores the defaults with Limpar filtros", async () => {
    const served = serveTitles(() => []);
    renderPage(<TitlesPage kind="receivable" />, { searchParams: "?nao-cobrado=sim" });
    await screen.findByRole("button", { name: "Só com Não cobrado (remover filtro)" });
    await userEvent.click(screen.getAllByRole("button", { name: /Limpar filtros/ })[0] as HTMLElement);
    await waitFor(() => expect(lastQuery(served).get("not_charged")).toBeNull());
  });

  it("shows only the status, not the selo, on a conta closed only by Não cobrado", async () => {
    serveTitles(() => [
      Object.assign(aTitle({ kind: "receivable", description: "Manutenção L200", status: "not_charged", open_amount: 0 }), {
        not_charged_amount: 184_000,
      }),
    ]);
    renderPage(<TitlesPage kind="receivable" />, { searchParams: "?nao-cobrado=sim" });
    await screen.findByRole("table");
    expect(screen.queryByText(/^Não cobrado: R\$/, { selector: "[data-slot='badge']" })).not.toBeInTheDocument();
    expect(screen.getAllByText("Não cobrado", { selector: "[data-slot='badge']" }).length).toBeGreaterThan(0);
  });

  it("draws no selo on a conta without a live Não cobrado", async () => {
    serveTitles(() => [Object.assign(aTitle({ kind: "receivable", status: "open" }), { not_charged_amount: 0 })]);
    renderPage(<TitlesPage kind="receivable" />);
    await screen.findByRole("table");
    expect(screen.queryByText(/Não cobrado/, { selector: "[data-slot='badge']" })).not.toBeInTheDocument();
  });

  it("falls back to the generic empty state when another filter is also on", async () => {
    serveTitles(() => []);
    renderPage(<TitlesPage kind="receivable" />, { searchParams: "?nao-cobrado=sim&comprovante=sem" });
    expect(await screen.findByRole("heading", { name: "Nada encontrado" })).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Nenhuma conta com Não cobrado" })).not.toBeInTheDocument();
  });

  it("writes nao-cobrado=sim in the URL when chosen in Mais filtros", async () => {
    const onUrlUpdate = vi.fn();
    serveTitles(() => []);
    serveCategories([]);
    renderPage(<TitlesPage kind="receivable" />, { onUrlUpdate });
    await screen.findByRole("heading", { name: "Nenhuma conta em aberto" });
    await userEvent.click(screen.getByRole("button", { name: /Mais filtros/ }));
    await userEvent.click(await screen.findByRole("combobox", { name: /Não cobrado/ }));
    await userEvent.click(await screen.findByRole("option", { name: "Só com Não cobrado" }));
    const apply = screen.queryByRole("button", { name: /Aplicar|Ver resultados|Mostrar/ });
    if (apply) await userEvent.click(apply);
    await waitFor(() => {
      const written = onUrlUpdate.mock.calls.at(-1)?.[0] as { searchParams: URLSearchParams } | undefined;
      expect(written?.searchParams.get("nao-cobrado")).toBe("sim");
    });
  });

  it("shows the Não cobrado amount as a line of the first column and as a column", async () => {
    serveTitles(() => [
      Object.assign(aTitle({ kind: "receivable", description: "Manutenção L200", status: "partial" }), { not_charged_amount: 13_300 }),
    ]);
    renderPage(<TitlesPage kind="receivable" />, { searchParams: "?nao-cobrado=sim" });
    const table = await screen.findByRole("table");
    expect(text(table)).toContain("Não cobrado R$ 133,00");
    expect(within(table).getAllByText("R$ 133,00").length).toBeGreaterThan(0);
  });

  it("offers no Não cobrar item on a row of an inter-company conta", async () => {
    serveTitles(() => [aTitle({ kind: "receivable", description: "Acerto", origin: "intercompany_receivable" })]);
    renderPage(<TitlesPage kind="receivable" />);
    const menus = await screen.findAllByRole("button", { name: "Ações da conta Acerto" });
    await userEvent.click(menus[0] as HTMLElement);
    await screen.findByRole("menu");
    expect(screen.queryByRole("menuitem", { name: /Não cobrar/ })).not.toBeInTheDocument();
  });

  it("shows only a warning with Fechar when the conta read says can_not_charge is false (not-charged-dialog.md section 1, lists)", async () => {
    serveTitles(() => [aTitle({ kind: "receivable", description: "Manutenção L200", amount: 140_500, open_amount: 140_500 })]);
    serveTitle(() => ({ ...aTitle({ kind: "receivable", description: "Manutenção L200", amount: 140_500, open_amount: 140_500 }), can_not_charge: false }));
    renderPage(<TitlesPage kind="receivable" />);
    const menus = await screen.findAllByRole("button", { name: "Ações da conta Manutenção L200" });
    await userEvent.click(menus[0] as HTMLElement);
    await userEvent.click(await screen.findByRole("menuitem", { name: "Não cobrar a conta Manutenção L200" }));
    const dialog = await screen.findByRole("dialog");
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Esta conta tem comissão de corretor e, por enquanto, não pode deixar de ser cobrada.",
    );
    expect(within(dialog).queryByRole("textbox", { name: "Motivo" })).not.toBeInTheDocument();
    expect(within(dialog).getByText("Fechar", { selector: "button" })).toBeInTheDocument();
  });
});

function forgiven(overrides: Partial<ExpenseForgiven> = {}): ExpenseForgiven {
  return {
    total: { forgiven: 320_000, previous_forgiven: 200_000, year_before_forgiven: 0 },
    categories: [
      {
        category_id: "01960000-0000-7000-8000-0000000000e1",
        category_name: "Manutenção",
        removed: false,
        forgiven: 200_000,
        previous_forgiven: 100_000,
        year_before_forgiven: 0,
      },
      {
        category_id: "01960000-0000-7000-8000-0000000000e2",
        category_name: "Antiga",
        removed: true,
        forgiven: 80_000,
        previous_forgiven: 100_000,
        year_before_forgiven: 0,
      },
    ],
    personnel: { forgiven: 40_000, previous_forgiven: 0, year_before_forgiven: 0 },
    outside: { grain_purchase: null, withheld_taxes: null },
    ...overrides,
  };
}

function reportWith(block: ExpenseForgiven | null, extra: Record<string, unknown> = {}) {
  return { ...anExpenseReport(), forgiven: block, ...extra } as ReturnType<typeof anExpenseReport>;
}

describe("expense-report.md: Perdoado pelo credor (A14)", () => {
  it("keeps the paid total and the bars free of the forgiven amounts", async () => {
    serveExpenseReport(reportWith(forgiven()));
    renderPage(<ExpenseReportPage />, { searchParams: "?periodo=mes&mes=2026-10" });
    await screen.findByRole("heading", { name: "Perdoado pelo credor", level: 3 });
    const paid = await screen.findByRole("region", { name: /^Gastos pagos em/ });
    expect(text(paid)).toContain("R$ 132.580,00");
    const table = screen.getByRole("table", { name: /Gastos por categoria/ });
    expect(text(table)).not.toContain("Perdoado");
    expect(text(within(table).getByRole("rowheader", { name: "Total" }).closest("tr"))).toContain("R$ 132.580,00");
  });

  it("puts the summary block after Fora dos gastos and the table between the categories and the suppliers", async () => {
    serveExpenseReport(
      reportWith(forgiven(), {
        outside: { grain_purchase: { paid: 50_000, due: 0, previous_paid: 0, year_before_paid: 0, offset_paid: 0 }, withheld_taxes: null },
      }),
    );
    renderPage(<ExpenseReportPage />, { searchParams: "?periodo=mes&mes=2026-10" });
    const outsideHeading = await screen.findByRole("heading", { name: /Fora dos gastos/ });
    const forgivenHeading = screen.getByRole("heading", { name: "Perdoado pelo credor", level: 3 });
    expect(outsideHeading.compareDocumentPosition(forgivenHeading) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    const categories = screen.getByRole("heading", { name: "Gastos por categoria", level: 2 });
    const table = screen.getByRole("heading", { name: "Perdoado pelo credor, por categoria", level: 2 });
    const suppliers = screen.getByRole("heading", { name: "Maiores fornecedores", level: 2 });
    expect(categories.compareDocumentPosition(table) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(table.compareDocumentPosition(suppliers) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("writes R$ 0,00 no período when only a comparison has a figure", async () => {
    serveExpenseReport(
      reportWith(
        forgiven({
          total: { forgiven: 0, previous_forgiven: 200_000, year_before_forgiven: 0 },
          categories: [],
          personnel: null,
        }),
      ),
    );
    renderPage(<ExpenseReportPage />, { searchParams: "?periodo=mes&mes=2026-10" });
    const summary = (await screen.findByRole("heading", { name: "Perdoado pelo credor", level: 3 })).closest("section");
    expect(text(summary)).toContain("R$ 0,00no período");
    expect(text(summary)).toContain("↓ R$ 2.000,00 a menos que setembro de 2026 (−100,0%)");
  });

  it("shows one comparison line and two table columns for a year", async () => {
    serveExpenseReport(
      reportWith(forgiven(), { period: { from: "2025-01-01", to: "2025-12-31" }, previous: { from: "2024-01-01", to: "2024-12-31" }, year_before: { from: "2024-01-01", to: "2024-12-31" } }),
    );
    renderPage(<ExpenseReportPage />, { searchParams: "?periodo=ano&ano=2025" });
    const heading = await screen.findByRole("heading", { name: "Perdoado pelo credor", level: 3 });
    const summary = heading.closest("section") as HTMLElement;
    expect(text(summary).match(/a mais que|a menos que|que não teve perdão/g)).toHaveLength(1);
    const table = screen.getByRole("table", { name: /Perdoado pelo credor por categoria/ });
    expect(within(table).getAllByRole("columnheader")).toHaveLength(3);
  });

  it("marks a removed category, puts Pessoal last and keeps the API's order otherwise", async () => {
    serveExpenseReport(reportWith(forgiven()));
    renderPage(<ExpenseReportPage />, { searchParams: "?periodo=mes&mes=2026-10" });
    const table = await screen.findByRole("table", { name: /Perdoado pelo credor por categoria/ });
    const rows = within(table).getAllByRole("rowheader").map((row) => text(row));
    expect(rows[0]).toContain("Manutenção");
    expect(rows[1]).toContain("Antiga (removida)");
    expect(rows[2]).toContain("Pessoal");
    expect(rows[3]).toBe("Total perdoado");
    expect(within(table).getByText("Pagamentos a funcionários e folha, sem nomes.")).toBeInTheDocument();
  });

  it("reads Total perdoado, sem pessoal and draws no Pessoal row without the personnel figure", async () => {
    serveExpenseReport(reportWith(forgiven({ personnel: null })));
    renderPage(<ExpenseReportPage />, { searchParams: "?periodo=mes&mes=2026-10" });
    const table = await screen.findByRole("table", { name: /Perdoado pelo credor por categoria/ });
    expect(within(table).getByRole("rowheader", { name: "Total perdoado, sem pessoal" })).toBeInTheDocument();
    expect(within(table).queryByRole("rowheader", { name: /Pessoal/ })).not.toBeInTheDocument();
  });

  it("draws Fora do total with its rows, never inside the total, and the sentence", async () => {
    serveExpenseReport(
      reportWith(
        forgiven({
          outside: {
            grain_purchase: { forgiven: 50_000, previous_forgiven: 0, year_before_forgiven: 0 },
            withheld_taxes: { forgiven: 0, previous_forgiven: 20_000, year_before_forgiven: 0 },
          },
        }),
      ),
    );
    renderPage(<ExpenseReportPage />, { searchParams: "?periodo=mes&mes=2026-10" });
    const main = await screen.findByRole("table", { name: /Perdoado pelo credor por categoria/ });
    await within(main).findByRole("rowheader", { name: "Total perdoado" });
    const heading = await screen.findByRole("heading", { name: "Fora do total", level: 3 });
    const outside = heading.closest("tbody") as HTMLElement;
    expect(main).toContainElement(outside);
    expect(main.querySelector("tfoot")).toBeNull();
    expect(within(outside).getByRole("rowheader", { name: "Compras de grão, fora do total" })).toBeInTheDocument();
    expect(within(outside).getByRole("rowheader", { name: "Impostos retidos repassados, fora do total" })).toBeInTheDocument();
    expect(
      screen.getByText("Compras de grão e impostos retidos perdoados não entram no total acima, como nos gastos."),
    ).toBeInTheDocument();
    const totalRow = within(main).getByRole("rowheader", { name: "Total perdoado" }).closest("tr");
    const rows = within(main).getAllByRole("row");
    expect(rows.indexOf(totalRow as HTMLTableRowElement)).toBeLessThan(
      rows.indexOf(within(outside).getByRole("rowheader", { name: "Compras de grão, fora do total" }).closest("tr") as HTMLTableRowElement),
    );
    expect(text(totalRow)).toContain("R$ 3.200,00");
  });

  it("draws no Fora do total heading when both rows are null", async () => {
    serveExpenseReport(reportWith(forgiven()));
    renderPage(<ExpenseReportPage />, { searchParams: "?periodo=mes&mes=2026-10" });
    await screen.findByRole("table", { name: /Perdoado pelo credor por categoria/ });
    expect(screen.queryByRole("heading", { name: "Fora do total" })).not.toBeInTheDocument();
  });

  it("repeats the help line and the cut-date sentence under the detail heading", async () => {
    serveExpenseReport(
      reportWith(forgiven(), { compared_until: "2026-10-15", period: { from: "2026-10-01", to: "2026-10-15" } }),
    );
    renderPage(<ExpenseReportPage />, { searchParams: "?periodo=mes&mes=2026-10" });
    const heading = await screen.findByRole("heading", { name: "Perdoado pelo credor, por categoria", level: 2 });
    const section = heading.closest("section") as HTMLElement;
    expect(within(section).getByText("Contas a pagar que o credor perdoou. Não entram em Pago nem no total.")).toBeInTheDocument();
    expect(text(section)).toMatch(/Comparado até o mesmo dia/);
  });

  it("is not the empty page when only the Perdoado block has figures", async () => {
    const zero = { paid: 0, due: 0, previous_paid: 0, year_before_paid: 0, offset_paid: 0 };
    serveExpenseReport(
      reportWith(forgiven(), {
        categories: [],
        personnel: null,
        total: zero,
        suppliers: null,
        outside: { grain_purchase: null, withheld_taxes: null },
      }),
    );
    renderPage(<ExpenseReportPage />, { searchParams: "?periodo=mes&mes=2026-10" });
    expect(await screen.findByRole("heading", { name: "Perdoado pelo credor", level: 3 })).toBeInTheDocument();
    expect(screen.queryByText("Nem nos períodos comparados. Escolha outro período.")).not.toBeInTheDocument();
  });

  it("draws neither block when forgiven is null", async () => {
    serveExpenseReport(reportWith(null, { categories: [anExpenseCategory()] }));
    renderPage(<ExpenseReportPage />, { searchParams: "?periodo=mes&mes=2026-10" });
    await screen.findByRole("heading", { name: "Gastos por categoria", level: 2 });
    expect(screen.queryByRole("heading", { name: /Perdoado pelo credor/ })).not.toBeInTheDocument();
    expect(screen.queryByText(/Nenhum perdão/)).not.toBeInTheDocument();
  });

  it("lists Fora do total as its own list on a phone", async () => {
    setViewportWidth(360);
    serveExpenseReport(
      reportWith(forgiven({ outside: { grain_purchase: { forgiven: 50_000, previous_forgiven: 0, year_before_forgiven: 0 }, withheld_taxes: null } })),
    );
    renderPage(<ExpenseReportPage />, { searchParams: "?periodo=mes&mes=2026-10" });
    const heading = await screen.findByRole("heading", { name: "Fora do total", level: 3 });
    expect(within(heading.closest("section") as HTMLElement).getByRole("list", { name: "Fora do total" })).toBeInTheDocument();
  });
});

describe("N1c accessibility", () => {
  it("has no serious axe violation on the conta page with the split and the section", async () => {
    serveTitle(() => splitTitle("receivable", [LIVE]));
    const { container } = renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    await screen.findByRole("heading", { name: "Não cobrado", level: 2 });
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("has no serious axe violation on the conta page on a phone", async () => {
    setViewportWidth(360);
    serveTitle(() => splitTitle("payable", [anEntry({ purpose: "creditor_forgave", amount: 100_000 })]));
    const { container } = renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    await screen.findByRole("heading", { name: "Não cobrado", level: 2 });
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("has no serious axe violation on the list with the filter on", async () => {
    serveTitles(() => [
      Object.assign(aTitle({ kind: "receivable", description: "Manutenção L200", status: "partial" }), { not_charged_amount: 13_300 }),
    ]);
    const { container } = renderPage(<TitlesPage kind="receivable" />, { searchParams: "?nao-cobrado=sim" });
    await screen.findByRole("table");
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("has no serious axe violation on the empty state of the filter", async () => {
    serveTitles(() => []);
    const { container } = renderPage(<TitlesPage kind="payable" />, { searchParams: "?nao-cobrado=sim" });
    await screen.findByRole("heading", { name: "Nenhuma conta com Perdoado pelo credor" });
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("has no serious axe violation on the expense report with both blocks", async () => {
    serveExpenseReport(
      reportWith(
        forgiven({ outside: { grain_purchase: { forgiven: 50_000, previous_forgiven: 0, year_before_forgiven: 0 }, withheld_taxes: null } }),
      ),
    );
    const { container } = renderPage(<ExpenseReportPage />, { searchParams: "?periodo=mes&mes=2026-10" });
    await screen.findByRole("heading", { name: "Perdoado pelo credor, por categoria", level: 2 });
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("has no serious axe violation on the expense report on a phone", async () => {
    setViewportWidth(360);
    serveExpenseReport(reportWith(forgiven()));
    const { container } = renderPage(<ExpenseReportPage />, { searchParams: "?periodo=mes&mes=2026-10" });
    await screen.findByRole("heading", { name: "Perdoado pelo credor, por categoria", level: 2 });
    expect(await seriousAxeViolations(container)).toEqual([]);
  });
});
