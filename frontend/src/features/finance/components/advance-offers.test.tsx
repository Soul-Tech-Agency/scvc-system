import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { Purchase } from "../api/purchases";
import type { Sale } from "../api/sales";
import { arrivalOffer, forgetArrivalOffer, offerOnArrival } from "../lib/advance-offers";
import { aBillAdvance, aLoadBill } from "../test/contract-advances";
import {
  PURCHASE_ID,
  SALE_ID,
  SPLIT_CONTRACT_A,
  SPLIT_CONTRACT_B,
  TITLE_ID,
  aBoardPrice,
  aPurchase,
  aSale,
  aSaleAllocation,
} from "../test/factories";
import { renderPage, serveBoardPrices, serveNoInvoices, servePurchase, serveSale } from "../test/helpers";
import { PurchasePage } from "./purchase-page";
import { SalePage } from "./sale-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const offered = vi.hoisted(() => ({ value: true }));
vi.mock("../lib/contract-advances", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../lib/contract-advances")>()),
  get CONTRACT_ADVANCES_OFFERED() {
    return offered.value;
  },
}));

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const DEDUCT = "Abater adiantamento";
const OTHER_TITLE = "01960000-0000-7000-8000-0000000000e9";

const billed = aPurchase({
  title_id: TITLE_ID,
  title_description: "Compra de Soja em 12/03/2026",
  title_amount: 1_200_000,
  title_status: "open",
  title_settled_amount: 0,
  title_open_amount: 1_200_000,
  title_advance_available: 1_200_000,
  stock_movement_id: "01960000-0000-7000-8000-0000000004a1",
});
const waiting = aPurchase({ stock_movement_id: null });
const pending = aPurchase({
  status: "pending",
  contract_id: null,
  contract_kind: null,
  contract_partner_name: null,
  contract_pricing: null,
  contract_price_per_sack: null,
  contract_quantity: null,
  contract_payment_modality: null,
  value: null,
  items: [{ ...billed.items[0], price_per_sack: null, value: null }],
  stock_movement_id: billed.stock_movement_id,
});

const split = aSale({
  contract_id: null,
  allocations: [
    aSaleAllocation({
      id: "p1",
      contract_id: SPLIT_CONTRACT_A,
      title_id: TITLE_ID,
      title_description: "Venda de Soja, contrato 037/2026",
      title_advance_available: 500_000,
    }),
    aSaleAllocation({
      id: "p2",
      position: 2,
      contract_id: SPLIT_CONTRACT_B,
      contract_number: "038/2026",
      title_id: OTHER_TITLE,
      title_description: "Venda de Soja, contrato 038/2026",
      title_advance_available: 700_000,
    }),
  ],
});

function serveBills() {
  const sent: string[] = [];
  serveNoInvoices();
  server.use(
    http.get("/titles/{id}", ({ params, response }) => {
      const id = String(params.id);
      const number = id === TITLE_ID ? "037/2026" : "038/2026";
      return response(200).json({
        data: aLoadBill({ id, description: "Conta da carga", contract_advance: aBillAdvance({ contract_number: number }) }),
      });
    }),
    http.post("/titles/{id}/advance-deductions", ({ params, response }) => {
      sent.push(String(params.id));
      return response(201).json({ data: { title_id: String(params.id), title_open_amount: 0, balance: 0 } });
    }),
  );
  return sent;
}

const dialog = () => screen.findByRole("dialog", { name: DEDUCT });
const noDialog = () => expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

function showPurchase(read: () => Purchase, options?: Parameters<typeof renderPage>[1]) {
  servePurchase(read);
  return renderPage(<PurchasePage id={PURCHASE_ID} />, options);
}

function showSale(sale: Sale) {
  serveSale(() => sale);
  return renderPage(<SalePage id={SALE_ID} />);
}

const purchaseHeading = () => screen.findByRole("heading", { level: 1, name: "Compra de Soja" });

beforeEach(() => {
  resetNavigation();
  window.sessionStorage.clear();
  forgetArrivalOffer();
  offered.value = true;
});

describe("offering the advance after the load is saved", () => {
  it("asks once on the page of the purchase just registered, and Agora não sends nothing", async () => {
    const sent = serveBills();
    offerOnArrival(billed);
    const page = showPurchase(() => billed);
    await userEvent.click(within(await dialog()).getByRole("button", { name: "Agora não" }));
    await waitFor(noDialog);
    expect(sent).toEqual([]);
    expect(screen.getByRole("button", { name: `${DEDUCT}: Compra de Soja em 12/03/2026` })).toBeInTheDocument();
    page.unmount();

    showPurchase(() => billed);
    await purchaseHeading();
    noDialog();
  });

  it("keeps the focus on the title when it opens by itself, so Enter deducts nothing", async () => {
    const sent = serveBills();
    offerOnArrival(billed);
    showPurchase(() => billed);
    await screen.findByRole("textbox", { name: "Valor a abater" });
    const title = screen.getByRole("heading", { name: DEDUCT });
    await waitFor(() => expect(title).toHaveFocus());
    await userEvent.keyboard("{Enter}");
    expect(sent).toEqual([]);
    expect(screen.getByRole("dialog", { name: DEDUCT })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Agora não" }));
    await waitFor(noDialog);

    await userEvent.click(screen.getByRole("button", { name: `${DEDUCT}: Compra de Soja em 12/03/2026` }));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Valor a abater" })).toHaveFocus());
  });

  it("waits for the bill of a purchase the stock hasn't answered yet", async () => {
    serveBills();
    let purchase = waiting;
    offerOnArrival(waiting);
    const { queryClient } = showPurchase(() => purchase);
    await purchaseHeading();
    noDialog();
    purchase = billed;
    await act(() => queryClient.invalidateQueries());
    expect(await dialog()).toBeInTheDocument();
  });

  it("asks after the person defines the price", async () => {
    serveBills();
    serveBoardPrices(() => [aBoardPrice({ effective_at: "2026-03-12T11:00:00Z", price_per_sack: 12_000 })]);
    let purchase = pending;
    server.use(
      http.patch("/purchases/{id}", ({ response }) => {
        purchase = billed;
        return response(200).json({ data: billed });
      }),
    );
    showPurchase(() => purchase);
    await userEvent.click((await screen.findAllByRole("button", { name: "Definir preço" }))[0]);
    const price = await screen.findByRole("dialog");
    await within(price).findByText(/^Lousa usada: R\$/);
    await userEvent.click(within(price).getByRole("button", { name: "Definir preço" }));
    expect(await dialog()).toBeInTheDocument();
  });

  it("opens nothing for a price that came by itself: only the button", async () => {
    serveBills();
    let purchase = pending;
    const { queryClient } = showPurchase(() => purchase);
    await purchaseHeading();
    purchase = billed;
    await act(() => queryClient.invalidateQueries());
    const button = await screen.findByRole("button", { name: `${DEDUCT}: Compra de Soja em 12/03/2026` });
    noDialog();
    await userEvent.click(button);
    expect(await dialog()).toBeInTheDocument();
  });

  it("asks for each bill of a divided sale, one after the other", async () => {
    const sent = serveBills();
    offerOnArrival(split);
    showSale(split);
    const first = await dialog();
    await waitFor(() => expect(first).toHaveAccessibleDescription("Conta da carga · contrato 037/2026"));
    await userEvent.click(await within(first).findByRole("button", { name: "Abater" }));
    await waitFor(() =>
      expect(screen.getByRole("dialog")).toHaveAccessibleDescription("Conta da carga · contrato 038/2026"),
    );
    await waitFor(() =>
      expect(within(screen.getByRole("dialog")).getByRole("heading", { name: "Abater adiantamento" })).toHaveFocus(),
    );
    await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Agora não" }));
    await waitFor(noDialog);
    expect(sent).toEqual([TITLE_ID]);
  });

  it.each(["switch", "permission"])("does nothing without the %s", async (missing) => {
    serveBills();
    offered.value = missing !== "switch";
    offerOnArrival(billed);
    const membership = missing === "permission" ? restrictedTo("purchase:read", "title:read", "contract:read") : undefined;
    showPurchase(() => billed, { membership });
    await purchaseHeading();
    noDialog();
    expect(screen.queryByRole("button", { name: /^Abater/ })).not.toBeInTheDocument();
    expect(arrivalOffer(PURCHASE_ID).bills).toEqual([]);
  });
});
