import { configure, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { setViewportWidth } from "@/test/match-media";
import { restrictedTo } from "@/test/render";

import { PURCHASE_ID, TITLE_ID, aPurchase } from "../test/factories";
import { renderPage, serveNoInvoices, servePurchase, servePurchases } from "../test/helpers";
import { PIS_ID, aPurchaseWithholding } from "../test/withholdings";
import { PurchasePage } from "./purchase-page";
import { PurchasesPage } from "./purchases-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/ /g, " ");
}

const withheld = aPurchase({
  producer_name: "Pedro",
  purchased_on: "2026-03-10",
  value: 3_000_000,
  gross_value: 3_000_000,
  withheld_value: 48_900,
  net_value: 2_951_100,
  withholdings: [aPurchaseWithholding()],
  stock_movement_id: "01960000-0000-7000-8000-0000000004c1",
  title_id: TITLE_ID,
  title_description: "Compra de Soja em 10/03/2026",
  title_amount: 2_951_100,
  title_status: "open",
  title_overdue: false,
  title_next_due_on: "2026-03-10",
  title_installments_count: 1,
  title_has_settlements: false,
});

describe("PurchasePage: taxes withheld", () => {
  it("shows the gross, each tax, and the net the producer is paid (AC-2, AC-15)", async () => {
    servePurchase(() => withheld);
    serveNoInvoices();
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    expect(
      plain(await screen.findByText(/^A compra está registrada:/)),
    ).toBe("A compra está registrada: R$ 29.511,00 a pagar a Pedro (R$ 30.000,00 menos R$ 489,00 de impostos retidos).");
    const heading = screen.getByRole("heading", { level: 2, name: "Impostos retidos" });
    const section = heading.closest("section");
    if (!section) throw new Error("no section");
    expect(plain(section)).toContain("Valor da compraR$ 30.000,00");
    expect(plain(section)).toContain("Impostos retidosR$ 489,00");
    expect(plain(section)).toContain("A pagar ao produtorR$ 29.511,00");
    expect(plain(section)).toContain("Mês do imposto03/2026");
    expect(within(section).queryByRole("button", { name: "Simular a mudança" })).not.toBeInTheDocument();
    const table = within(section).getByRole("table", { name: "Impostos retidos da compra" });
    const rows = within(table).getAllByRole("row");
    expect(rows.map((row) => plain(row))).toEqual(["ImpostoPercentualValorSituação", "Funrural1,63%R$ 489,00Retido"]);
    expect(within(section).getByText("O imposto vai para a conta do governo do mês. A companhia retém e paga.")).toBeInTheDocument();
    expect(within(section).getByRole("link", { name: "Ver os impostos retidos de 03/2026" })).toHaveAttribute(
      "href",
      "/financeiro/impostos-retidos?periodo=personalizado&de=2026-03-01&ate=2026-03-31",
    );
    expect(within(section).getByRole("link", { name: "Mudar os impostos retidos" })).toHaveAttribute(
      "href",
      `/comercial/compras/${PURCHASE_ID}/impostos`,
    );
    expect(
      screen.getByText(/Para mudar só os impostos retidos, use «Mudar os impostos retidos» enquanto a conta a pagar não tem baixa\.$/),
    ).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
      "Ver o movimento",
      "Ver conta a pagar",
      "Mudar os impostos retidos",
      "Ver os impostos retidos do mês",
      "Ver histórico",
      "Estornar compra",
    ]);
  });

  it("says the month of the tax and why it stayed there, and links to that month (#172, AC-1, AC-2)", async () => {
    servePurchase(() => ({
      ...withheld,
      competence: "2026-02-01",
      competence_pending: "2026-03-01",
      competence_pending_reason: "held_leaving_settled",
    }));
    serveNoInvoices();
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    const section = (await screen.findByRole("heading", { level: 2, name: "Impostos retidos" })).closest("section");
    if (!section) throw new Error("no section");
    expect(plain(section)).toContain("Mês do imposto02/2026");
    expect(within(section).getByText("Mantida no mês já pago")).toBeInTheDocument();
    expect(
      within(section).getByText(
        "O imposto desta compra continua em 02/2026, porque a guia desse mês já tinha pagamento. Pela nota, o mês seria 03/2026.",
      ),
    ).toBeInTheDocument();
    const month = "/financeiro/impostos-retidos?periodo=personalizado&de=2026-02-01&ate=2026-02-28";
    expect(within(section).getByRole("link", { name: "Ver os impostos retidos de 02/2026" })).toHaveAttribute("href", month);
    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    expect(await screen.findByRole("menuitem", { name: "Ver os impostos retidos do mês" })).toHaveAttribute("href", month);
  });

  it.each([
    [null, "Não informado", "Informar se há nota"],
    ["with_note", "Tem nota", "Mudar a resposta"],
    ["note_to_come", "A nota ainda vai chegar", "Mudar a resposta"],
    ["without_note", "Não tem nota", "Mudar a resposta"],
  ] as const)("shows the producer's note %s and lets it change while nothing was paid", async (note, text, link) => {
    servePurchase(() => ({ ...withheld, producer_note: note }));
    serveNoInvoices();
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(screen.getByText("Nota do produtor")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: link })).toHaveAttribute("href", `/comercial/compras/${PURCHASE_ID}/impostos`);
  });

  it("only shows the note once the conta has a baixa", async () => {
    servePurchase(() => ({ ...withheld, producer_note: null, title_has_settlements: true }));
    serveNoInvoices();
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    expect(await screen.findByText("Não informado")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Informar se há nota" })).not.toBeInTheDocument();
  });

  it("disables the change once the conta has a baixa, saying why", async () => {
    servePurchase(() => ({ ...withheld, title_has_settlements: true }));
    serveNoInvoices();
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    const button = await screen.findByRole("button", { name: "Mudar os impostos retidos" });
    expect(button).toBeDisabled();
    expect(button).toHaveAccessibleDescription(
      "A conta a pagar desta compra já tem baixa. Estorne as baixas para mudar os impostos.",
    );
  });

  it("sends who can't reverse a baixa to who can, on the disabled change", async () => {
    servePurchase(() => ({ ...withheld, title_has_settlements: true }));
    renderPage(<PurchasePage id={PURCHASE_ID} />, {
      membership: restrictedTo("purchase:read", "purchase:update", "withholding_tax:read"),
    });
    expect(await screen.findByRole("button", { name: "Mudar os impostos retidos" })).toHaveAccessibleDescription(
      "A conta a pagar desta compra já tem baixa. Peça a quem pode estornar as baixas para mudar os impostos.",
    );
  });

  it("explains a reverted and a canceled withholding and hides the change on an undone purchase (AC-13)", async () => {
    servePurchase(() => ({
      ...withheld,
      status: "reverted",
      withholdings: [
        aPurchaseWithholding({ status: "reverted" }),
        aPurchaseWithholding({ tax_id: PIS_ID, name: "PIS", rate: "0.2", amount: 6_000, status: "canceled" }),
      ],
    }));
    serveNoInvoices();
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    expect(await screen.findByText("Revertido")).toHaveAttribute(
      "title",
      expect.stringContaining("A compra foi desfeita, ou deixou de reter o imposto"),
    );
    expect(screen.getByText("Cancelado")).toHaveAttribute("title", "Saiu da conta do governo do mês.");
    expect(
      screen.getByText(
        "A compra foi desfeita, ou deixou de reter o imposto, depois de a guia do mês ser paga, mesmo em parte. O valor continua na conta do governo daquele mês, para o contador compensar.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Mudar os impostos retidos" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Mudar os impostos retidos" })).not.toBeInTheDocument();
  });

  it("waits for the price to work the amounts out (AC-9)", async () => {
    servePurchase(() => ({
      ...withheld,
      status: "pending",
      value: null,
      gross_value: null,
      withheld_value: null,
      net_value: null,
      items: [{ ...withheld.items[0], price_per_sack: null, value: null }],
      withholdings: [aPurchaseWithholding({ amount: null })],
      title_id: null,
      title_description: null,
      title_amount: null,
      title_status: null,
      title_overdue: null,
      title_next_due_on: null,
      title_installments_count: null,
      title_has_settlements: null,
    }));
    serveNoInvoices();
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    expect(await screen.findByText("O valor retido é calculado quando o preço for definido.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Mudar os impostos retidos" })).toBeInTheDocument();
  });

  it("does not offer the change to a member who cannot read the taxes", async () => {
    servePurchase(() => withheld);
    serveNoInvoices();
    renderPage(<PurchasePage id={PURCHASE_ID} />, { membership: restrictedTo("purchase:read", "purchase:update") });
    await screen.findByRole("heading", { level: 2, name: "Impostos retidos" });
    expect(screen.queryByRole("link", { name: "Mudar os impostos retidos" })).not.toBeInTheDocument();
  });
});

describe("PurchasesPage: the net value", () => {
  it("adds what the producer is paid under the value", async () => {
    servePurchases(() => [withheld, aPurchase({ id: "01960000-0000-7000-8000-0000000002e9" })]);
    renderPage(<PurchasesPage />);
    const table = await screen.findByRole("table", { name: "Lista de compras de grão" });
    const rows = within(table).getAllByRole("row");
    expect(plain(rows[1])).toContain("A pagar R$ 29.511,00");
    expect(plain(rows[2])).not.toContain("A pagar");
  });

  it("shows it on a phone too", async () => {
    setViewportWidth(360);
    servePurchases(() => [withheld]);
    renderPage(<PurchasesPage />);
    const item = (await screen.findByRole("link", { name: "Pedro" })).closest("li");
    expect(item && plain(item)).toContain("A pagar R$ 29.511,00");
  });
});
