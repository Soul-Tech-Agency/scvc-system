import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { periodDateParams, todayInBrasilia } from "@/lib/period";
import { aMovement, aMovementLine } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import {
  INPUT_PURCHASE_ID,
  REQUEST_EXPENSE,
  TITLE_ID,
  anInputPurchase,
  anInputPurchaseItem,
} from "../test/factories";
import { lastQuery, renderPage, serveInputPurchases, serveMovements } from "../test/helpers";
import { InputPurchasesPage } from "./input-purchases-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const diesel = anInputPurchase();
const fertilizer = anInputPurchase({
  id: "01960000-0000-7000-8000-0000000001d2",
  supplier_name: "Agro Sul",
  invoice_number: null,
  purchased_on: "2026-10-12",
  total: 2_200_000,
  items: [
    anInputPurchaseItem({ product_name: "Ureia 46%", product_unit: "kilogram" }),
    anInputPurchaseItem({ product_name: "Cloreto de potássio", product_unit: "kilogram" }),
  ],
});

const entry = aMovement({
  id: "01960000-0000-7000-8000-000000000301",
  kind: "entry",
  origin: "input_purchase",
  origin_id: INPUT_PURCHASE_ID,
  transfer_purpose: null,
  lines: [aMovementLine({ product_name: "Diesel S10", quantity: 2_000_000 })],
});

describe("InputPurchasesPage", () => {
  it("lists the purchases of the last 30 days with the nota and the items in short", async () => {
    const purchases = serveInputPurchases(() => [diesel, fertilizer]);
    renderPage(<InputPurchasesPage />);

    const table = await screen.findByRole("table", { name: "Lista de compras de insumos" });
    expect(within(table).getByRole("link", { name: "Posto Boa Estrada" })).toHaveAttribute(
      "href",
      `/financeiro/compras-de-insumos/${INPUT_PURCHASE_ID}`,
    );
    expect(within(table).getAllByText(/NF 123456/).length).toBeGreaterThan(0);
    expect(within(table).getAllByText(/sem nota/).length).toBeGreaterThan(0);
    expect(within(table).getAllByText("Ureia 46% e mais 1 item").length).toBeGreaterThan(0);
    expect(within(table).getAllByText("Registrada").length).toBe(2);
    expect(screen.getByText("2 compras")).toBeInTheDocument();
    const range = periodDateParams({ preset: "30d", from: null, to: null }, todayInBrasilia());
    expect(lastQuery(purchases).get("from")).toBe(range.from);
    expect(lastQuery(purchases).get("to")).toBe(range.to);
  });

  it("filters by situation and offers to clear when nothing matches", async () => {
    const purchases = serveInputPurchases((query) => (query.get("status") === "canceled" ? [] : [diesel]));
    renderPage(<InputPurchasesPage />);
    await userEvent.click(await screen.findByRole("combobox", { name: "Situação: Todas" }));
    await userEvent.click(await screen.findByRole("option", { name: "Canceladas" }));
    await waitFor(() => expect(lastQuery(purchases).get("status")).toBe("canceled"));
    expect(await screen.findByRole("heading", { name: "Nada encontrado" })).toBeInTheDocument();
  });

  it("estorna a purchase from its row through the stock", async () => {
    const success = vi.spyOn(notify, "success");
    serveInputPurchases(() => [diesel]);
    serveMovements(() => [entry]);
    const reversed: string[] = [];
    server.use(
      http.post("/movements/{id}/reverse", ({ params, response }) => {
        reversed.push(String(params.id));
        return response(200).json({ negative_balances: [], data: entry });
      }),
    );
    renderPage(<InputPurchasesPage />);

    await userEvent.click(
      await screen.findByRole("button", { name: "Ações da compra de insumos de Posto Boa Estrada" }),
    );
    const menu = await screen.findByRole("menu");
    expect(within(menu).getByRole("menuitem", { name: "Ver conta a pagar" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar/${TITLE_ID}`,
    );
    expect(within(menu).getByRole("menuitem", { name: "Ver movimentos" })).toHaveAttribute(
      "href",
      `/estoque/movimentos?origem=input_purchase&origem_id=${INPUT_PURCHASE_ID}`,
    );
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Estornar compra" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Estornar a compra de insumos?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Compra de insumos estornada."));
    expect(reversed).toEqual([entry.id]);
  });

  it("leads to the purchase request of the row, and says in the estorno that it waits for an expense again", async () => {
    serveInputPurchases(() => [anInputPurchase(REQUEST_EXPENSE)]);
    serveMovements(() => [entry]);
    renderPage(<InputPurchasesPage />);
    await userEvent.click(
      await screen.findByRole("button", { name: "Ações da compra de insumos de Posto Boa Estrada" }),
    );
    const menu = await screen.findByRole("menu");
    expect(within(menu).getByRole("menuitem", { name: "Ver pedido" })).toHaveAttribute(
      "href",
      `/comercial/compras/pedidos/${REQUEST_EXPENSE.purchase_request_id}`,
    );
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Estornar compra" }));
    expect(await screen.findByRole("alertdialog", { name: "Estornar a compra de insumos?" })).toHaveTextContent(
      "O pedido 012/2026 volta para “Falta lançar”.",
    );
  });

  it("shows the empty state of the period with its two ways out", async () => {
    serveInputPurchases(() => []);
    renderPage(<InputPurchasesPage />);
    expect(await screen.findByRole("heading", { name: "Nenhuma compra de insumos neste período" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Mudar o período" })).toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: /Registrar compra de insumos/ }).length).toBeGreaterThan(0);
  });

  it("hides the actions the member may not do", async () => {
    serveInputPurchases(() => [anInputPurchase(REQUEST_EXPENSE)]);
    renderPage(<InputPurchasesPage />, { membership: restrictedTo("input_purchase:read") });
    await userEvent.click(
      await screen.findByRole("button", { name: "Ações da compra de insumos de Posto Boa Estrada" }),
    );
    const menu = await screen.findByRole("menu");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual(["Ver compra"]);
    expect(screen.queryByRole("link", { name: /Registrar compra de insumos/ })).not.toBeInTheDocument();
  });
});
