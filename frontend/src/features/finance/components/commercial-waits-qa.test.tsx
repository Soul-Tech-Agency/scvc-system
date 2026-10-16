import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";

import { aProduct } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import { PURCHASE_ID, SALE_ID, aPurchase, aSale, sacks } from "../test/factories";
import { renderPage, serveBoardPrices, serveNoInvoices, serveProducts } from "../test/helpers";
import { PurchasePage } from "./purchase-page";
import { SalePage } from "./sale-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 90_000 });
configure({ asyncUtilTimeout: 5_000 });

afterEach(() => {
  vi.useRealTimers();
});

const noContract = {
  contract_id: null,
  contract_kind: null,
  contract_partner_name: null,
  contract_pricing: null,
  contract_price_per_sack: null,
  contract_premium: null,
  contract_quantity: null,
  contract_payment_modality: null,
};

const unpriced = {
  quantity: sacks(100),
  price_per_sack: null,
  value: null,
  board_price: null,
  board_price_effective_at: null,
  board_price_id: null,
  fixation_id: null,
  fixation_fixed_on: null,
  fixation_receivable_id: null,
  fixation_receivable_amount: null,
  fixation_receivable_status: null,
};

const waitingPurchase = aPurchase({
  ...noContract,
  status: "pending",
  value: null,
  stock_movement_id: null,
  items: [
    { quantity: sacks(200), price_per_sack: null, value: null, board_price: null, board_price_effective_at: null, board_price_id: null },
  ],
});

const noLousa = aSale({
  ...noContract,
  status: "pending",
  movement_kind: "transfer",
  buyer_name: "João da Silva",
  quantity: sacks(100),
  price_per_sack: null,
  value: null,
  unpriced_quantity: sacks(100),
  items: [unpriced],
  ticket_id: null,
  ticket_scale_code: null,
});

describe("PurchasePage: the wait for the stock", () => {
  it("asks every 3 seconds, stops after 40 tries, says so and asks again on request", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    serveNoInvoices();
    let reads = 0;
    server.use(
      http.get("/purchases/{id}", ({ response }) => {
        reads += 1;
        return response(200).json({ data: waitingPurchase });
      }),
    );
    renderPage(<PurchasePage id={PURCHASE_ID} />);

    expect(await screen.findAllByText(/^Aguardando o estoque: o grão ainda não passou para a companhia\./)).not.toHaveLength(0);
    expect(screen.queryByText("O estoque ainda não respondeu. Isso pode levar alguns minutos.")).not.toBeInTheDocument();
    for (let step = 1; step <= 42; step += 1) {
      await vi.advanceTimersByTimeAsync(3_000);
      await waitFor(() => expect(reads).toBeGreaterThanOrEqual(Math.min(step + 1, 41)));
    }
    expect(await screen.findByText("O estoque ainda não respondeu. Isso pode levar alguns minutos.")).toBeInTheDocument();
    const settled = reads;
    await vi.advanceTimersByTimeAsync(12_000);
    expect(reads).toBe(settled);

    await userEvent.click(screen.getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(reads).toBeGreaterThan(settled));
    await waitFor(() =>
      expect(screen.queryByText("O estoque ainda não respondeu. Isso pode levar alguns minutos.")).not.toBeInTheDocument(),
    );
  });

  it("says in the line of the conta that it is born when the price is defined while the stock has not answered", async () => {
    serveNoInvoices();
    server.use(http.get("/purchases/{id}", ({ response }) => response(200).json({ data: waitingPurchase })));
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    expect(await screen.findByText("Ainda não há: ela nasce quando o preço for definido.")).toBeInTheDocument();
    expect(screen.getAllByText("Aguardando o estoque").length).toBeGreaterThan(0);
    expect(screen.queryByRole("link", { name: "Ver o movimento" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Estornar compra" })).not.toBeInTheDocument();
  });
});

describe("SalePage: the wait after posting a lousa", () => {
  it("does not ask again by itself while nothing was posted", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    serveNoInvoices();
    let reads = 0;
    server.use(
      http.get("/sales/{id}", ({ response }) => {
        reads += 1;
        return response(200).json({ data: noLousa });
      }),
    );
    renderPage(<SalePage id={SALE_ID} />);
    await screen.findByText("O preço: não havia lousa de Soja em vigor naquele momento.");
    const first = reads;
    await vi.advanceTimersByTimeAsync(20_000);
    expect(reads).toBe(first);
  });

  it("asks every 5 seconds for 30 seconds after the lousa, then says the financeiro has not answered", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    serveNoInvoices();
    serveBoardPrices(() => []);
    serveProducts([aProduct()]);
    let reads = 0;
    server.use(
      http.get("/sales/{id}", ({ response }) => {
        reads += 1;
        return response(200).json({ data: noLousa });
      }),
      http.post("/board-prices", ({ response }) =>
        response(201).json({
          data: { id: "bp-new", product_id: noLousa.product_id, product_name: "Soja", price_per_sack: 12_000, effective_at: "2026-03-10T11:00:00Z", created_at: "2026-03-10T11:00:00Z" },
        }),
      ),
    );
    renderPage(<SalePage id={SALE_ID} />);
    await screen.findByText("O preço: não havia lousa de Soja em vigor naquele momento.");
    await userEvent.click(screen.getByRole("button", { name: "Lançar lousa" }));
    const dialog = await screen.findByRole("dialog", { name: "Lançar lousa" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Preço por saca" }), "12000");
    await userEvent.click(within(dialog).getByRole("button", { name: "Lançar lousa" }));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Lançar lousa" })).not.toBeInTheDocument());
    const afterPost = reads;

    for (let step = 1; step <= 6; step += 1) {
      await vi.advanceTimersByTimeAsync(5_000);
      await waitFor(() => expect(reads).toBeGreaterThanOrEqual(afterPost + step));
    }
    await vi.advanceTimersByTimeAsync(5_000);
    expect(await screen.findByText("O financeiro ainda não respondeu. Isso pode levar alguns minutos.")).toBeInTheDocument();
    const stopped = reads;
    await vi.advanceTimersByTimeAsync(20_000);
    expect(reads).toBe(stopped);
    expect(stopped - afterPost).toBeLessThanOrEqual(8);
  });

  it("says politely that the sale was priced when the lousa priced it", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    serveNoInvoices();
    serveBoardPrices(() => []);
    serveProducts([aProduct()]);
    let priced = false;
    server.use(
      http.get("/sales/{id}", ({ response }) =>
        response(200).json({
          data: priced
            ? aSale({ ...noLousa, status: "priced", value: 1_200_000, unpriced_quantity: 0, items: [{ ...unpriced, price_per_sack: 12_000, value: 1_200_000 }] })
            : noLousa,
        }),
      ),
      http.post("/board-prices", ({ response }) =>
        response(201).json({
          data: { id: "bp-new", product_id: noLousa.product_id, product_name: "Soja", price_per_sack: 12_000, effective_at: "2026-03-10T11:00:00Z", created_at: "2026-03-10T11:00:00Z" },
        }),
      ),
    );
    renderPage(<SalePage id={SALE_ID} />);
    await screen.findByText("O preço: não havia lousa de Soja em vigor naquele momento.");
    await userEvent.click(screen.getByRole("button", { name: "Lançar lousa" }));
    const dialog = await screen.findByRole("dialog", { name: "Lançar lousa" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Preço por saca" }), "12000");
    priced = true;
    await userEvent.click(within(dialog).getByRole("button", { name: "Lançar lousa" }));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Lançar lousa" })).not.toBeInTheDocument());
    await vi.advanceTimersByTimeAsync(5_000);
    expect(await screen.findByRole("heading", { level: 2, name: "Situação: Precificada" })).toBeInTheDocument();
    const statuses = screen.getAllByRole("status").map((node) => node.textContent);
    expect(statuses).toContain("Situação da venda: Precificada.");
  });
});
