import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { components } from "@/lib/api/schema";
import { notify } from "@/lib/notify";
import { aMovement, aMovementLine, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { INPUT_PURCHASE_ID, TITLE_ID, anInputPurchase, anInputPurchaseItem } from "../test/factories";
import { renderPage } from "../test/helpers";
import { InputPurchasePage } from "./input-purchase-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const entry = aMovement({
  id: "01960000-0000-7000-8000-000000000301",
  kind: "entry",
  origin: "input_purchase",
  origin_id: INPUT_PURCHASE_ID,
  transfer_purpose: null,
  lines: [aMovementLine({ product_name: "Diesel S10", quantity: 2_000_000 })],
});

type Purchase = components["schemas"]["InputPurchaseData"];

function serve({ entries, purchase = anInputPurchase() }: { entries: () => boolean; purchase?: Purchase }) {
  const reads = { purchase: 0, movements: 0 };
  server.use(
    http.get("/invoices", ({ response }) =>
      response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } }),
    ),
    http.get("/input-purchases/{id}", ({ response }) => {
      reads.purchase += 1;
      return response(200).json({ data: purchase });
    }),
    http.get("/movements", ({ response }) => {
      reads.movements += 1;
      return response(200).json({
        data: entries() ? [entry] : [],
        meta: { page: 1, per_page: 20, total: entries() ? 1 : 0 },
      });
    }),
  );
  return reads;
}

afterEach(() => {
  vi.useRealTimers();
});

describe("InputPurchasePage: waiting for the stock", () => {
  it("says the stock has not answered after 40 tries and lets the person ask again", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const reads = serve({ entries: () => false });
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);

    await screen.findByText(/Aguardando o estoque/);
    expect(screen.queryByText(/ainda não respondeu/)).not.toBeInTheDocument();
    for (let step = 1; step <= 42; step += 1) {
      await vi.advanceTimersByTimeAsync(3_000);
      await waitFor(() => expect(reads.movements).toBeGreaterThanOrEqual(Math.min(step + 1, 41)));
    }

    expect(await screen.findByText("O estoque ainda não respondeu. Isso pode levar alguns minutos.")).toBeInTheDocument();
    const settled = reads.movements;
    await vi.advanceTimersByTimeAsync(9_000);
    expect(reads.movements).toBe(settled);

    await userEvent.click(screen.getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(reads.movements).toBeGreaterThan(settled));
  });

  it("announces politely that the stock registered the entries when they appear", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    let entries = false;
    const reads = serve({ entries: () => entries });
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);

    await screen.findByText(/Aguardando o estoque/);
    entries = true;
    await vi.advanceTimersByTimeAsync(3_000);
    await waitFor(() => expect(reads.movements).toBeGreaterThan(1));

    const links = await screen.findAllByRole("link", { name: "Ver os movimentos" });
    expect(links.length).toBeGreaterThan(0);
    expect(screen.queryByText(/Aguardando o estoque/)).not.toBeInTheDocument();
    const announcements = screen
      .getAllByRole("status")
      .filter((node) => node.textContent === "O estoque registrou as entradas.");
    expect(announcements.length).toBeGreaterThan(0);
    expect(screen.getByRole("button", { name: "Estornar compra" })).toBeInTheDocument();
  });

  it("does not poll again once the entries exist", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const reads = serve({ entries: () => true });
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);

    await screen.findAllByRole("link", { name: "Ver os movimentos" });
    const settled = { ...reads };
    await vi.advanceTimersByTimeAsync(12_000);
    expect(reads.movements).toBe(settled.movements);
    expect(reads.purchase).toBe(settled.purchase);
  });

  it("does not poll for goods that are still to come, however long they take", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const items = [anInputPurchaseItem({ line: 1, missing_quantity: 2_000_000 })];
    const purchase = anInputPurchase({ awaits_delivery: true, delivery: "awaiting", items });
    const reads = serve({ entries: () => false, purchase });
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);

    await screen.findAllByText(/^Falta receber:/);
    const settled = { ...reads };
    await vi.advanceTimersByTimeAsync(12_000);
    expect(reads).toEqual(settled);
  });

  it("does not ask the stock at all when the member may not read the movements", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const reads = serve({ entries: () => false });
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />, {
      membership: restrictedTo("input_purchase:read", "title:read"),
    });

    await screen.findByRole("heading", { level: 2, name: "Situação: Registrada" });
    await vi.advanceTimersByTimeAsync(9_000);
    expect(reads.movements).toBe(0);
    expect(screen.getAllByRole("link", { name: "Ver a conta a pagar" })[0]).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar/${TITLE_ID}`,
    );
  });
});

describe("InputPurchasePage: the estorno", () => {
  it("reverses the entries, says so and moves the focus to the status block", async () => {
    let reversed = false;
    server.use(
      http.get("/invoices", ({ response }) =>
        response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } }),
      ),
      http.get("/input-purchases/{id}", ({ response }) =>
        response(200).json({ data: anInputPurchase({ status: reversed ? "canceled" : "registered" }) }),
      ),
      http.get("/movements", ({ response }) =>
        response(200).json({
          data: [{ ...entry, ...(reversed ? { reversed_by_id: "r1" } : {}) }],
          meta: { page: 1, per_page: 20, total: 1 },
        }),
      ),
      http.post("/movements/{id}/reverse", ({ response }) => {
        reversed = true;
        return response(200).json({ negative_balances: [], data: aMovement({ kind: "exit", origin: "reversal" }) });
      }),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);

    await userEvent.click(await screen.findByRole("button", { name: "Estornar compra" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Estornar a compra de insumos?" });
    await userEvent.click(within(dialog).getByRole("button", { name: /^Estornar/ }));

    await waitFor(() => expect(success).toHaveBeenCalled());
    expect(String(success.mock.calls.at(-1)?.[0])).toBe("Compra de insumos estornada.");
    expect(await screen.findByRole("heading", { level: 2, name: "Situação: Cancelada" })).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { level: 2, name: "Situação: Cancelada" })).toHaveFocus());
  });

  it("shows a 500 of the estorno in a toast and keeps the dialog open", async () => {
    server.use(
      http.get("/invoices", ({ response }) =>
        response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } }),
      ),
      http.get("/input-purchases/{id}", ({ response }) => response(200).json({ data: anInputPurchase() })),
      http.get("/movements", ({ response }) =>
        response(200).json({ data: [entry], meta: { page: 1, per_page: 20, total: 1 } }),
      ),
      http.post("/movements/{id}/reverse", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno. Tente novamente.")),
      ),
    );
    const error = vi.spyOn(notify, "error");
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);

    await userEvent.click(await screen.findByRole("button", { name: "Estornar compra" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: /^Estornar/ }));

    await waitFor(() => expect(error).toHaveBeenCalledWith("Erro interno. Tente novamente."));
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
  });
});
