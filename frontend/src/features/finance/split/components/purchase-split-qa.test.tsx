import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { seriousAxeViolations } from "@/test/axe";
import { router } from "@/test/navigation";

import { BOARD_PRICE_ID, TICKET_ID, aBoardPrice } from "../../test/factories";
import { renderPage, serveBoardPrices, serveContract, serveSales } from "../../test/helpers";
import { CONTRACT_A, CONTRACT_B, aCandidate, aPurchaseSplitView, aSplitPurchase, aSplitSale, aTicketPurchase, sc } from "../test/factories";
import { serveFixPurchase, servePurchaseSplit, serveRegisterSplit } from "../test/serve";
import { PurchaseFixationDialog } from "./purchase-fixation-dialog";
import { PurchaseSplitPage } from "./purchase-split-page";
import { TicketPartsPanel } from "./ticket-parts-panel";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 90_000 });
configure({ asyncUtilTimeout: 5_000 });

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/ /g, " ");
}

function summary(): string {
  const node = document.querySelector<HTMLElement>("[data-split-summary]");
  if (!node) throw new Error("no summary");
  return plain(node);
}

function quantityInput(line: number): HTMLInputElement {
  return screen.getByRole("textbox", { name: `Quantidade da linha ${line}, em kg` });
}

async function typeQuantity(line: number, kg: string) {
  await userEvent.clear(quantityInput(line));
  await userEvent.type(quantityInput(line), kg);
}

const A = aCandidate({ contract_id: CONTRACT_A, number: "003/2026", partner_name: "Ana", delivered: sc(900), remaining: sc(100), price_per_sack: 11_800 });
const B = aCandidate({
  contract_id: CONTRACT_B,
  number: "004/2026",
  partner_name: "Ana",
  delivery_from: "2026-03-01",
  pricing: "to_be_fixed",
  price_per_sack: null,
  premium: 100,
});

function example() {
  return aPurchaseSplitView({
    candidates: [A, B],
    suggestion: { lines: [{ contract_id: CONTRACT_A, quantity: sc(100) }, { contract_id: CONTRACT_B, quantity: sc(300) }] },
  });
}

describe("QA: dividir a entrega (feature 130)", () => {
  beforeEach(() => {
    vi.spyOn(notify, "success").mockImplementation(() => "");
    vi.spyOn(notify, "error").mockImplementation(() => "");
  });

  it("registers with Ctrl+Enter from a quantity field, once", async () => {
    servePurchaseSplit(example);
    const post = serveRegisterSplit(() => example());
    renderPage(<PurchaseSplitPage ticketId={TICKET_ID} />);
    await screen.findByText(/Sugestão pronta/);

    quantityInput(2).focus();
    await userEvent.keyboard("{Control>}{Enter}{/Control}");
    await waitFor(() => expect(post.bodies).toHaveLength(1));
  });

  it("does not register with Ctrl+Enter while the sum passes the ticket", async () => {
    servePurchaseSplit(example);
    const post = serveRegisterSplit(() => example());
    renderPage(<PurchaseSplitPage ticketId={TICKET_ID} />);
    await screen.findByText(/Sugestão pronta/);

    await typeQuantity(2, "18001");
    await waitFor(() => expect(summary()).toContain("A soma passa do peso do ticket em 1 kg."));
    await userEvent.keyboard("{Control>}{Enter}{/Control}");
    expect(post.bodies).toHaveLength(0);
  });

  it("keeps the lines and shows a toast on a 500", async () => {
    servePurchaseSplit(example);
    serveRegisterSplit(() => ({ status: 500, code: "internal", message: "Erro interno." }));
    renderPage(<PurchaseSplitPage ticketId={TICKET_ID} />);
    await screen.findByText(/Sugestão pronta/);

    await typeQuantity(2, "17000");
    await userEvent.click(screen.getByRole("button", { name: "Confirmar compras" }));
    await waitFor(() => expect(notify.error).toHaveBeenCalled());
    expect(quantityInput(2)).toHaveValue("17000");
    expect(router.push).not.toHaveBeenCalled();
  });

  it("keeps the lines and shows a toast on a network failure", async () => {
    servePurchaseSplit(example);
    server.use(http.post(`${API_URL}/purchase-splits`, () => HttpResponse.error()));
    renderPage(<PurchaseSplitPage ticketId={TICKET_ID} />);
    await screen.findByText(/Sugestão pronta/);

    await userEvent.click(screen.getByRole("button", { name: "Confirmar compras" }));
    await waitFor(() => expect(notify.error).toHaveBeenCalled());
    expect(quantityInput(1)).toHaveValue("6000");
  });

  it("has no serious axe violation on the editor and the over-contract dialog, and moves the focus into it", async () => {
    servePurchaseSplit(example);
    serveRegisterSplit(() => example());
    renderPage(<PurchaseSplitPage ticketId={TICKET_ID} />);
    await screen.findByText(/Sugestão pronta/);
    expect(await seriousAxeViolations(document.body)).toEqual([]);

    await typeQuantity(1, "7000");
    await typeQuantity(2, "17000");
    await userEvent.click(screen.getByRole("button", { name: "Confirmar compras" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Registrar acima do contrato?" });
    expect(dialog).toContainElement(document.activeElement as HTMLElement);
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
  });

  it("has no serious axe violation on the editor with the sale-side empty state and the reversed-ticket alert", async () => {
    servePurchaseSplit(() => {
      const view = example();
      return { ...view, ticket: { ...view.ticket, ticket_alert: "ticket_reverted" } };
    });
    renderPage(<PurchaseSplitPage ticketId={TICKET_ID} />);
    await screen.findByText("Ticket estornado na balança: confira as compras deste ticket.");
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });
});

describe("QA: fixação dialog and ticket panel", () => {
  beforeEach(() => {
    vi.spyOn(notify, "success").mockImplementation(() => "");
    vi.spyOn(notify, "error").mockImplementation(() => "");
  });

  const toFix = aSplitPurchase({
    status: "pending",
    value: null,
    awaiting_fixation: true,
    contract_number: "004/2026",
    contract_pricing: "to_be_fixed",
    contract_price_per_sack: null,
    contract_premium: 100,
    ticket_id: TICKET_ID,
    ticket_scale_code: "48213",
    quantity: sc(300),
    purchased_on: "2026-03-10",
    title_id: null,
  });

  it("is accessible, focuses the date, submits with Enter and shows a network failure keeping the values", async () => {
    serveBoardPrices(() => [aBoardPrice({ price_per_sack: 12_500, effective_at: `${todayInBrasilia()}T11:00:00Z` })]);
    serveContract(() => null);
    server.use(http.post(`${API_URL}/purchases/:id/fixation`, () => HttpResponse.error()));
    renderPage(<PurchaseFixationDialog open onOpenChange={() => undefined} purchase={toFix} />);

    const dialog = await screen.findByRole("dialog", { name: "Registrar fixação" });
    await waitFor(() => expect(within(dialog).getByRole("textbox", { name: "Data da fixação" })).toHaveFocus());
    expect(await within(dialog).findByText(/Preço R\$\s126,00 \/ sc/)).toBeVisible();
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
    await userEvent.keyboard("{Enter}");
    expect(await within(dialog).findByText("Sem conexão com o servidor. Confira a internet e tente de novo.")).toBeVisible();
    expect(within(dialog).getByRole("textbox", { name: "Data da fixação" })).toHaveValue(
      new Intl.DateTimeFormat("pt-BR", { timeZone: "America/Sao_Paulo" }).format(new Date()),
    );
  });

  it("registers the fixação of a part a fixar once, never with a quantity", async () => {
    serveBoardPrices(() => [aBoardPrice({ price_per_sack: 12_500, effective_at: `${todayInBrasilia()}T11:00:00Z` })]);
    serveContract(() => null);
    const fix = serveFixPurchase(() => aSplitPurchase());
    renderPage(<PurchaseFixationDialog open onOpenChange={() => undefined} purchase={toFix} />);
    const dialog = await screen.findByRole("dialog", { name: "Registrar fixação" });
    await within(dialog).findByText(/Preço R\$\s126,00/);
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar fixação" }));
    await waitFor(() => expect(fix.bodies).toHaveLength(1));
    expect(fix.bodies[0]).not.toHaveProperty("quantity");
    expect(fix.bodies[0]).toMatchObject({ board_price_id: BOARD_PRICE_ID });
  });

  it("has no serious axe violation on the ticket panel with a part a fixar and the deposit row", async () => {
    servePurchaseSplit(() =>
      aPurchaseSplitView({
        purchases: [
          aTicketPurchase(),
          aTicketPurchase({ id: "p2", contract_number: "004/2026", quantity: sc(250), price_per_sack: null, awaiting_fixation: true, status: "pending" }),
        ],
        purchased_quantity: sc(350),
        in_deposit_quantity: sc(50),
      }),
    );
    renderPage(
      <TicketPartsPanel
        ticket={{
          id: TICKET_ID,
          direction: "inbound",
          stock_status: "posted",
          participants: [{ partner_type: "producer", partner_id: "p", partner_name: "Ana" }],
        }}
      />,
    );
    const table = await screen.findByRole("table", { name: "Compras do ticket" });
    expect(within(table).getAllByRole("row").length).toBeGreaterThan(2);
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });
});

describe("QA: known defects (it.fails: the test passes while the defect exists and fails once it is fixed)", () => {
  it.fails("asks for more than one sale of an outbound ticket, so a canceled first row doesn't hide the live sale (ticket.md, Venda deste ticket)", async () => {
    const read = serveSales(() => [aSplitSale({ status: "canceled" }), aSplitSale({ id: "s2", status: "pending" })]);
    renderPage(
      <TicketPartsPanel ticket={{ id: TICKET_ID, direction: "outbound", stock_status: "posted", participants: [] }} />,
    );
    expect(await screen.findByRole("heading", { name: "Venda deste ticket" })).toBeVisible();
    expect(Number(read.queries[0]?.get("per_page"))).toBeGreaterThan(1);
  });
});
