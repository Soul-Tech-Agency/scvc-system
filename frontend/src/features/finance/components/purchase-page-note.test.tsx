import { configure, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { anInvoice, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import type { Purchase } from "../api/purchases";
import { PURCHASE_ID, TITLE_ID, aPurchase, aTitle } from "../test/factories";
import { renderPage, serveNoInvoices, servePurchase, serveTitle } from "../test/helpers";
import { NOTE_ID } from "../test/purchase-draft";
import { PurchasePage } from "./purchase-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const NONE = "Nenhuma nota anexada a esta compra.";
const ON_BILL = "A nota está na conta a pagar desta compra.";
const TO_COME = "A nota ainda vai chegar";
const ARRIVED = "A nota já chegou";

const billed = aPurchase({
  producer_name: "Ana",
  producer_note: "note_to_come",
  stock_movement_id: "01960000-0000-7000-8000-0000000004c1",
  title_id: TITLE_ID,
  title_description: "Compra de Soja em 12/03/2026",
  title_amount: 1_000_000,
  title_status: "open",
  title_overdue: false,
  title_next_due_on: "2026-03-12",
  title_installments_count: 1,
  title_has_settlements: false,
});

const lateNote: NonNullable<Purchase["late_note"]> = {
  case: "offer",
  taxes: [{ name: "Funrural", rate: "1.63" }],
  withheld_total: 16_300,
  current_net_value: 1_000_000,
  new_net_value: 983_700,
  closed_month: null,
};

function serveBill(missingInvoice: boolean) {
  return serveTitle(() =>
    aTitle({ indicators: { missing_invoice: missingInvoice, missing_receipt: false, receipt_mismatch: false } }),
  );
}

function notes(): HTMLElement {
  return screen.getByRole("region", { name: "Notas fiscais" });
}

describe("PurchasePage: where the note is", () => {
  it("says that the note is on the producer's bill, and leads to it", async () => {
    servePurchase(() => billed);
    serveNoInvoices();
    serveBill(false);
    renderPage(<PurchasePage id={PURCHASE_ID} />);

    expect(await screen.findByText(ON_BILL)).toBeInTheDocument();
    expect(within(notes()).getByRole("link", { name: "Ver a conta a pagar" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar/${TITLE_ID}`,
    );
    expect(within(notes()).getByRole("link", { name: "Anexar nota" })).toBeInTheDocument();
    expect(screen.queryByText(NONE)).not.toBeInTheDocument();
    expect(screen.getByText(ARRIVED)).toBeInTheDocument();
    expect(screen.queryByText(TO_COME)).not.toBeInTheDocument();
    expect(await seriousAxeViolations(notes())).toEqual([]);
  });

  it("keeps the old sentence and the answer when there is no note in either place", async () => {
    servePurchase(() => billed);
    serveNoInvoices();
    renderPage(<PurchasePage id={PURCHASE_ID} />);

    expect(await screen.findByText(NONE)).toBeInTheDocument();
    expect(screen.getByText(TO_COME)).toBeInTheDocument();
    expect(screen.queryByText(ON_BILL)).not.toBeInTheDocument();
  });

  const fromNote: Purchase = {
    ...billed,
    producer_note: "with_note",
    fiscal_note: { invoice_id: NOTE_ID, number: "4821" },
  };

  it("waits for the note it was registered from instead of saying that there is none", async () => {
    servePurchase(() => fromNote);
    serveNoInvoices();
    serveBill(true);
    renderPage(<PurchasePage id={PURCHASE_ID} />);

    expect(await screen.findByText("Ligando a nota 4821…")).toBeInTheDocument();
    expect(screen.queryByText(NONE)).not.toBeInTheDocument();
  });

  it("no longer waits for the note of a reversed purchase, which is free again", async () => {
    servePurchase(() => ({ ...fromNote, status: "canceled", title_status: "reversed", title_next_due_on: null }));
    serveNoInvoices();
    renderPage(<PurchasePage id={PURCHASE_ID} />);

    expect(await screen.findByText(NONE)).toBeInTheDocument();
    expect(screen.queryByText(/^Ligando a nota/)).not.toBeInTheDocument();
  });

  it("doesn't take a reversed bill, which never misses a note, for one with the note", async () => {
    servePurchase(() => ({ ...billed, status: "canceled", title_status: "reversed", title_next_due_on: null }));
    serveNoInvoices();
    const bill = serveBill(false);
    renderPage(<PurchasePage id={PURCHASE_ID} />);

    expect(await screen.findByText(NONE)).toBeInTheDocument();
    expect(screen.getByText(TO_COME)).toBeInTheDocument();
    expect(bill.queries).toEqual([]);
  });

  it("knows it from the late note without reading the bill, and offers no link to who can't open it", async () => {
    servePurchase(() => ({ ...billed, producer_note: "without_note", late_note: lateNote }));
    serveNoInvoices();
    const bill = serveBill(false);
    renderPage(<PurchasePage id={PURCHASE_ID} />, { membership: restrictedTo("purchase:read", "invoice:read") });

    expect(await screen.findByText(ON_BILL)).toBeInTheDocument();
    expect(within(notes()).queryByRole("link", { name: "Ver a conta a pagar" })).not.toBeInTheDocument();
    expect(screen.getByText("Não tem nota")).toBeInTheDocument();
    expect(bill.queries).toEqual([]);
  });

  it.each([
    ["note_to_come", ARRIVED],
    ["with_note", "Tem nota"],
    ["without_note", "Não tem nota"],
    [null, "Não informado"],
  ] as const)("with a note linked, shows the answer %s as «%s»", async (answer, label) => {
    servePurchase(() => ({ ...billed, producer_note: answer }));
    const bill = serveBill(false);
    server.use(
      http.get("/invoices", ({ response }) =>
        response(200).json(
          pageOf([anInvoice({ direction: "received", issue: null, operation: "purchase", operation_id: PURCHASE_ID })]),
        ),
      ),
    );
    const { queryClient } = renderPage(<PurchasePage id={PURCHASE_ID} />);

    expect(await screen.findByRole("table", { name: "Notas fiscais desta compra" })).toBeInTheDocument();
    await waitFor(() => expect(queryClient.isFetching()).toBe(0));
    expect(screen.getByText(label)).toBeInTheDocument();
    expect(screen.queryByText(TO_COME)).not.toBeInTheDocument();
    expect(screen.queryByText(ON_BILL)).not.toBeInTheDocument();
    expect(bill.queries).toEqual([]);
  });
});
