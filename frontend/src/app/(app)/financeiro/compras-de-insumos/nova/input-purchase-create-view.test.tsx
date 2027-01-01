import { act, configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http as mswHttp, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { DIESEL_ID, EXPENSE_ID, PARTNER_ID, aCategory, anAccount, anInputPurchase } from "@/features/finance/test/factories";
import { serveAccounts, serveCategories, servePartners, serveProducts } from "@/features/finance/test/helpers";
import { purchaseRequestKeys } from "@/features/procurement/api/keys";
import type { PurchaseRequest } from "@/features/procurement/api/purchase-requests";
import { aChoice, aRequest } from "@/features/procurement/test/factories";
import { errorJson, renderPage, serveRequest, serveSettings } from "@/features/procurement/test/helpers";
import { aPartner, aProduct } from "@/test/factories";
import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";

import { InputPurchaseCreateView } from "./input-purchase-create-view";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

function bought(request: Partial<PurchaseRequest>) {
  return aRequest({
    status: "bought",
    pending_expense: true,
    item: "Diesel",
    product_id: DIESEL_ID,
    product_name: "Diesel S10",
    choice: aChoice({ quote_id: null, store_name: "Posto Um", amount: 41000 }),
    bought: { bought_on: "2026-10-14", bought_by: "Ana" },
    ...request,
  });
}

function setup(request: Partial<PurchaseRequest>) {
  serveRequest(bought(request));
  serveSettings();
  servePartners([aPartner({ id: PARTNER_ID, name: "Posto Um", types: ["supplier"] })]);
  serveProducts([aProduct({ id: DIESEL_ID, name: "Diesel S10", category: "fuel", subcategory: "diesel_s10", unit: "liter" })]);
  serveCategories([aCategory({ name: "Combustível" })]);
  serveAccounts([anAccount()]);
  const bodies: unknown[] = [];
  server.use(
    mswHttp.post(`${API_URL}/input-purchases`, async ({ request: sent }) => {
      bodies.push(await sent.json());
      return HttpResponse.json({ data: anInputPurchase() }, { status: 201 });
    }),
  );
  const { queryClient } = renderPage(<InputPurchaseCreateView />, { searchParams: "?pedido=request-12" });
  return { bodies, queryClient };
}

describe("InputPurchaseCreateView", () => {
  beforeEach(() => resetNavigation());

  it("opens by the note, and doesn't read a pedido in the same address (#184)", async () => {
    let requests = 0;
    server.use(
      mswHttp.get(`${API_URL}/purchase-requests/:id`, () => {
        requests += 1;
        return HttpResponse.json(errorJson("not_found", "Registro não encontrado."), { status: 404 });
      }),
      mswHttp.get(`${API_URL}/invoices/:id/input-purchase-draft`, () =>
        HttpResponse.json(errorJson("invoice_linked_to_title", "Esta nota já está ligada a uma conta."), { status: 422 }),
      ),
    );
    renderPage(<InputPurchaseCreateView />, { searchParams: "?pedido=request-12&nota=note-1" });
    expect(await screen.findByText("Esta nota já está ligada a uma conta.")).toBeInTheDocument();
    expect(requests).toBe(0);
  });

  it("fills the product, the cost and the date, and asks the quantity in the stock's unit (AC-21)", async () => {
    const { bodies } = setup({ quantity: "2", unit: "gallon" });
    expect(await screen.findByText(/^O pedido foi de 2 galões\. Digite a quantidade na unidade do estoque: litros\.$/)).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Produto do item 1" })).toHaveTextContent("Diesel S10"));
    expect(screen.getByRole("textbox", { name: "Custo total do item 1" })).toHaveValue("410,00");
    expect(screen.getByRole("textbox", { name: "Data da compra" })).toHaveValue("14/10/2026");
    await userEvent.type(screen.getByRole("textbox", { name: "Quantidade do item 1" }), "7");
    await userEvent.click(screen.getByRole("combobox", { name: "Fornecedor" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Posto Um/ }));
    await userEvent.click(screen.getByRole("combobox", { name: "Categoria" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Combustível/ }));
    await userEvent.click(screen.getByRole("button", { name: "Registrar compra de insumos" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/comercial/compras/pedidos/request-12?despesa=lancada"));
    expect(bodies).toEqual([
      expect.objectContaining({
        supplier_id: PARTNER_ID,
        category_id: EXPENSE_ID,
        purchased_on: "2026-10-14",
        purchase_request_id: "request-12",
        purchase_request_version: bought({}).version,
        installments: [{ due_on: "2026-10-14", amount: 41000 }],
      }),
    ]);
  });

  it("warns when a purchase bought without approval reaches the limit", async () => {
    setup({ quantity: "2.5", unit: "liter" });
    serveSettings(true, 30_000);

    expect(await screen.findByText(/^Comprado sem aprovação: a despesa de/)).toBeInTheDocument();
  });

  it("fills the quantity when the units are the same", async () => {
    setup({ quantity: "2.5", unit: "liter" });
    expect(await screen.findByRole("textbox", { name: "Quantidade do item 1" })).toHaveValue("2,5");
    expect(screen.queryByText(/^O pedido foi de/)).not.toBeInTheDocument();
  });

  it("fills the packages of a seed from the kilos of the request", async () => {
    setup({ quantity: "800", unit: "kilogram", item: "Semente" });
    serveProducts([aProduct({ id: DIESEL_ID, name: "Semente Exemplo", category: "seed", subcategory: "soybean", package_grams: 20_000 })]);
    expect(await screen.findByRole("textbox", { name: "Quantidade do item 1" })).toHaveValue("800");
    expect(screen.getByRole("textbox", { name: /^Embalagens de 20\skg do item 1/ })).toHaveValue("40");
  });

  it.each([
    ["the expense recorded by someone else", () => HttpResponse.json({ data: bought({ version: 9, pending_expense: false }) }), "Este pedido já tem despesa lançada"],
    ["no permission any more", () => HttpResponse.json(errorJson("forbidden", "Você não tem permissão para esta ação."), { status: 403 }), null],
  ])("keeps what was typed and the link to the request when a new read brings %s", async (_name, answer, warning) => {
    const { bodies, queryClient } = setup({ quantity: "2.5", unit: "liter" });
    const cost = await screen.findByRole("textbox", { name: "Custo total do item 1" });
    await userEvent.clear(cost);
    await userEvent.type(cost, "39900");
    server.use(mswHttp.get(`${API_URL}/purchase-requests/request-12`, answer));
    await act(async () => {
      await queryClient.refetchQueries({ queryKey: purchaseRequestKeys.detail("request-12") });
      await new Promise((resolve) => setTimeout(resolve, 50));
    });

    if (warning) expect(await screen.findByText(warning)).toBeInTheDocument();
    expect(cost).toBeInTheDocument();
    expect(cost).toHaveValue("399,00");
    await userEvent.click(screen.getByRole("combobox", { name: "Fornecedor" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Posto Um/ }));
    await userEvent.click(screen.getByRole("combobox", { name: "Categoria" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Combustível/ }));
    await userEvent.click(screen.getByRole("button", { name: "Registrar compra de insumos" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ purchase_request_id: "request-12", installments: [{ amount: 39900 }] });
  });

  it.each([
    ["quantity", { quantity: "3" }, "3", "Diesel S10"],
    ["product", { product_id: null, product_name: null, item: "Óleo" }, null, "Escolha"],
  ])("warns when the purchase was redone with another %s, and takes the new values", async (_name, next, quantity, product) => {
    const { bodies, queryClient } = setup({ quantity: "2.5", unit: "liter" });
    expect(await screen.findByRole("textbox", { name: "Quantidade do item 1" })).toHaveValue("2,5");
    serveRequest(
      bought({
        version: 9,
        unit: "liter",
        quantity: "2.5",
        choice: aChoice({ quote_id: null, store_name: "Posto Um", amount: 52000 }),
        bought: { bought_on: "2026-10-20", bought_by: "Ana" },
        ...next,
      }),
    );
    await act(async () => {
      await queryClient.refetchQueries({ queryKey: purchaseRequestKeys.detail("request-12") });
      await new Promise((resolve) => setTimeout(resolve, 50));
    });
    expect(screen.getByRole("button", { name: "Registrar compra de insumos" })).toBeDisabled();
    await userEvent.click(await screen.findByRole("button", { name: "Usar os valores novos" }));
    expect(screen.getByRole("textbox", { name: "Custo total do item 1" })).toHaveValue("520,00");
    expect(screen.getByRole("textbox", { name: "Data da compra" })).toHaveValue("20/10/2026");
    expect(screen.getByRole("combobox", { name: "Produto do item 1" })).toHaveTextContent(product);
    if (quantity) expect(screen.getByRole("textbox", { name: "Quantidade do item 1" })).toHaveValue(quantity);
    expect(screen.getByRole("button", { name: "Registrar compra de insumos" })).toBeEnabled();
    expect(bodies).toEqual([]);
  });

  const redone = async (queryClient: ReturnType<typeof setup>["queryClient"]) => {
    serveRequest(
      bought({
        version: 9,
        unit: "liter",
        quantity: "2.5",
        choice: aChoice({ quote_id: null, store_name: "Posto Um", amount: 52000 }),
        bought: { bought_on: "2026-10-20", bought_by: "Ana" },
      }),
    );
    await act(async () => {
      await queryClient.refetchQueries({ queryKey: purchaseRequestKeys.detail("request-12") });
    });
  };

  it("takes the request's new kilos as kilos, even over typed packages", async () => {
    const { queryClient } = setup({ quantity: "800", unit: "kilogram", item: "Semente" });
    serveProducts([
      aProduct({ id: DIESEL_ID, name: "Semente Exemplo", category: "seed", subcategory: "soybean", package_grams: 20_000 }),
      aProduct({ id: "bigger", name: "Semente Maior", category: "seed", subcategory: "soybean", package_grams: 25_000 }),
    ]);
    const kilos = await screen.findByRole("textbox", { name: "Quantidade do item 1" });
    const packages = screen.getByRole("textbox", { name: /^Embalagens de 20\skg do item 1/ });
    await userEvent.clear(packages);
    await userEvent.type(packages, "30");
    expect(kilos).toHaveValue("600");
    serveRequest(
      bought({
        version: 9,
        quantity: "900",
        unit: "kilogram",
        item: "Semente",
        choice: aChoice({ quote_id: null, store_name: "Posto Um", amount: 52000 }),
      }),
    );
    await act(async () => {
      await queryClient.refetchQueries({ queryKey: purchaseRequestKeys.detail("request-12") });
    });
    await userEvent.click(await screen.findByRole("button", { name: "Usar os valores novos" }));
    expect(kilos).toHaveValue("900");
    await userEvent.click(screen.getByRole("combobox", { name: "Produto do item 1" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Semente Maior/ }));
    expect(kilos).toHaveValue("900");
    expect(screen.getByRole("textbox", { name: /^Embalagens de 25\skg do item 1/ })).toHaveValue("36");
  });

  it("keeps the due date the clerk typed when he takes the new values", async () => {
    const { queryClient } = setup({ quantity: "2.5", unit: "liter" });
    const due = await screen.findByRole("textbox", { name: "Vencimento da parcela 1" });
    await userEvent.clear(due);
    await userEvent.type(due, "25/11/2026");
    await redone(queryClient);
    await userEvent.click(await screen.findByRole("button", { name: "Usar os valores novos" }));
    expect(due).toHaveValue("25/11/2026");
    expect(screen.getByRole("textbox", { name: "Valor da parcela 1" })).toHaveValue("520,00");
  });

  it("writes the new cost only on the line that came from the request", async () => {
    const { queryClient } = setup({ quantity: "2.5", unit: "liter" });
    await screen.findByRole("textbox", { name: "Custo total do item 1" });
    await userEvent.click(screen.getByRole("button", { name: "Adicionar item" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Custo total do item 2" }), "7700");
    await userEvent.click(screen.getByRole("button", { name: "Remover o item 1" }));
    await redone(queryClient);
    await userEvent.click(await screen.findByRole("button", { name: "Usar os valores novos" }));
    expect(screen.getByRole("textbox", { name: "Custo total do item 1" })).toHaveValue("77,00");
    expect(screen.getByRole("textbox", { name: "Data da compra" })).toHaveValue("20/10/2026");
  });

  it("rereads the request when the API says it changed, and shows the purchase redone", async () => {
    setup({ quantity: "2.5", unit: "liter" });
    server.use(
      mswHttp.post(`${API_URL}/input-purchases`, () => {
        serveRequest(bought({ version: 9, unit: "liter", quantity: "2.5", choice: aChoice({ quote_id: null, store_name: "Posto Um", amount: 52000 }) }));
        return HttpResponse.json(errorJson("purchase_request_changed", "Atualize o pedido e tente de novo."), { status: 422 });
      }),
    );
    await userEvent.click(await screen.findByRole("combobox", { name: "Fornecedor" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Posto Um/ }));
    await userEvent.click(screen.getByRole("combobox", { name: "Categoria" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Combustível/ }));
    await userEvent.click(screen.getByRole("button", { name: "Registrar compra de insumos" }));
    expect(await screen.findByText("O pedido mudou enquanto você preenchia")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Registrar compra de insumos" })).toBeDisabled();
  });

  it("asks for another product when the request's is gone", async () => {
    setup({ quantity: "2", unit: "gallon" });
    server.use(mswHttp.get(`${API_URL}/products/${DIESEL_ID}`, () => HttpResponse.json(errorJson("not_found", "Registro não encontrado."), { status: 404 })));
    expect(await screen.findByText("O produto do pedido não existe mais. Escolha o produto.")).toBeInTheDocument();
  });
});
