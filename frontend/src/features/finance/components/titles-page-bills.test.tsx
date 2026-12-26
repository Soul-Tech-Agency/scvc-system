import { configure, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { setViewportWidth } from "@/test/match-media";

import { CARD_BILL_ID, aCardBill, aCategory, aTitle, anAccount } from "../test/factories";
import { lastQuery, renderPage, serveAccounts, serveCategories, servePayables, serveTitles } from "../test/helpers";
import { TitlesPage } from "./titles-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const offered = vi.hoisted(() => ({ value: true }));
vi.mock("../lib/credit-cards", () => ({
  get CREDIT_CARDS_OFFERED() {
    return offered.value;
  },
}));

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const BILL = "Fatura Cartão Exemplo, vence 05/11/2026";
const BILL_PATH = `/financeiro/contas-a-pagar/faturas/${CARD_BILL_ID}`;

const rows = () => [
  { type: "card_bill", bill: aCardBill({ state: "partially_paid", paid: 40_000, open_amount: 60_000 }), title: null },
  { type: "title", bill: null, title: aTitle() },
];

beforeEach(() => {
  offered.value = true;
  serveAccounts([anAccount()]);
  serveCategories([aCategory()]);
});

describe("card bills in Contas a pagar", () => {
  it("shows a bill among the accounts, with its state, and links to it", async () => {
    const payables = servePayables(rows(), { open_amount: 244_000, overdue_amount: 0 });
    const titles = serveTitles(() => []);
    renderPage(<TitlesPage kind="payable" />);
    const link = await screen.findByRole("link", { name: BILL });
    expect(link).toHaveAttribute("href", BILL_PATH);
    const row = within(link.closest("tr")!);
    expect(row.getByText("Parcialmente paga")).toBeInTheDocument();
    expect(row.getAllByText(/^R\$\s1\.000,00$/)).not.toHaveLength(0);
    expect(row.getAllByText(/^R\$\s600,00$/)).not.toHaveLength(0);
    expect(screen.getByRole("link", { name: aTitle().description })).toBeInTheDocument();
    expect(screen.getByText("2 contas")).toBeInTheDocument();
    expect(lastQuery(payables).get("status")).toBeTruthy();
    expect(lastQuery(payables).has("kind")).toBe(false);
    expect(titles.queries).toHaveLength(0);

    await userEvent.click(row.getByRole("button", { name: `Ações da ${BILL}` }));
    expect(await screen.findByRole("menuitem", { name: "Ver fatura" })).toHaveAttribute("href", BILL_PATH);
    expect(screen.queryByRole("menuitem", { name: /Dar baixa/ })).not.toBeInTheDocument();
  });

  it("shows the total printed on the bill, without the credit of the bill before", async () => {
    const printed = aCardBill({ total: 100_000, credit_in: 20_000, open_amount: 30_000 });
    servePayables([{ type: "card_bill", bill: printed, title: null }]);
    const { unmount } = renderPage(<TitlesPage kind="payable" />);
    const row = within((await screen.findByRole("link", { name: BILL })).closest("tr")!);
    expect(row.getAllByText(/^R\$\s800,00$/)).not.toHaveLength(0);
    expect(row.queryByText(/^R\$\s1\.000,00$/)).not.toBeInTheDocument();
    unmount();
    setViewportWidth(360);
    renderPage(<TitlesPage kind="payable" />);
    await screen.findByRole("link", { name: BILL });
    expect(screen.getByText(/^R\$\s800,00$/)).toBeInTheDocument();
    expect(screen.queryByText(/^R\$\s1\.000,00$/)).not.toBeInTheDocument();
  });

  it.each([
    [{ total: 100_000, open_amount: 60_000 }, "R$ 1.000,00", "R$ 600,00de R$ 1.000,00"],
    [{ total: 100_000, credit_in: 20_000, open_amount: 30_000 }, "R$ 800,00", "R$ 300,00de R$ 800,00"],
    [{ total: 100_000, open_amount: 100_000 }, "R$ 1.000,00", "R$ 1.000,00"],
  ])("keeps the bill's own total and open amount in their columns: %o", async (values, total, open) => {
    servePayables([{ type: "card_bill", bill: aCardBill(values), title: null }]);
    renderPage(<TitlesPage kind="payable" />);
    const row = (await screen.findByRole("link", { name: BILL })).closest("tr")!;
    const headers = within(row.closest("table")!).getAllByRole("columnheader").map((header) => header.textContent);
    const cell = (header: string) => (row.cells[headers.indexOf(header)]?.textContent ?? "").replaceAll("\u00a0", " ");
    expect(cell("Total")).toBe(total);
    expect(cell("Em aberto")).toBe(open);
  });

  it("shows a bill on a phone", async () => {
    setViewportWidth(360);
    servePayables(rows());
    renderPage(<TitlesPage kind="payable" />);
    expect(await screen.findByRole("link", { name: BILL })).toHaveAttribute("href", BILL_PATH);
    expect(screen.getByText("Parcialmente paga")).toBeInTheDocument();
  });

  it("reads only the accounts in Contas a receber, and while cards are not offered", async () => {
    const payables = servePayables(rows());
    serveTitles(() => [aTitle()]);
    const { unmount } = renderPage(<TitlesPage kind="receivable" />);
    expect(await screen.findByRole("link", { name: aTitle().description })).toBeInTheDocument();
    unmount();
    offered.value = false;
    renderPage(<TitlesPage kind="payable" />);
    expect(await screen.findByRole("link", { name: aTitle().description })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: BILL })).not.toBeInTheDocument();
    expect(payables.queries).toHaveLength(0);
  });
});
