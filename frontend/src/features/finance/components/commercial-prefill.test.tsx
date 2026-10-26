import { configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { todayInBrasilia } from "@/lib/period";
import { aHarvest, aPartner, aProduct, aStockBalance, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import {
  HARVEST_ID,
  PRODUCER_ID,
  PURCHASE_ID,
  SOY_ID,
  aBoardPrice,
  aPurchase,
  sacks,
} from "../test/factories";
import {
  lastQuery,
  renderPage,
  serveBoardPrices,
  serveContracts,
  serveHarvests,
  serveNextNumbers,
  serveNoInvoices,
  servePartners,
  serveProducts,
  servePurchase,
  servePurchases,
} from "../test/helpers";
import { ContractCreatePage } from "./contract-form";
import { PurchaseFormPage } from "./purchase-form";
import { PurchasePage } from "./purchase-page";
import { PurchasesPage } from "./purchases-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

beforeEach(() => resetNavigation());

function serveForm(balances: ReturnType<typeof aStockBalance>[]) {
  servePartners([aPartner({ id: PRODUCER_ID, name: "João da Silva" })]);
  serveProducts([aProduct({ id: SOY_ID })]);
  serveHarvests([aHarvest({ id: HARVEST_ID })]);
  serveContracts(() => []);
  serveBoardPrices(() => [aBoardPrice({ effective_at: `${todayInBrasilia()}T11:00:00Z` })]);
  server.use(
    http.get("/stock-balances", ({ response }) =>
      response(200).json({ data: balances, meta: { page: 1, per_page: 100, total: balances.length } }),
    ),
  );
}

describe("Registrar compra and the safra", () => {
  it("opens on Sem safra from a refused purchase that had none", async () => {
    serveNoInvoices();
    servePurchase(() =>
      aPurchase({ status: "canceled", rejection_code: "insufficient_stock", harvest_id: null, harvest_name: null }),
    );
    const first = renderPage(<PurchasePage id={PURCHASE_ID} />);
    const link = (await screen.findAllByRole("link", { name: "Registrar compra" }))[0];
    expect(link).toHaveAttribute("href", `/comercial/compras/nova?produtor=${PRODUCER_ID}&produto=${SOY_ID}&safra=sem`);
    first.unmount();

    serveForm([]);
    renderPage(<PurchaseFormPage />, { searchParams: `?produtor=${PRODUCER_ID}&produto=${SOY_ID}&safra=sem` });
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Sem safra"));
    expect(screen.getByRole("radio", { name: "Por um contrato" })).toBeDisabled();
  });

  it("never suggests Sem safra, even when the producer has grain only without a safra", async () => {
    serveForm([aStockBalance({ owner_id: PRODUCER_ID, harvest_id: null, harvest_name: null, quantity: sacks(500) })]);
    renderPage(<PurchaseFormPage />, { searchParams: `?produtor=${PRODUCER_ID}&produto=${SOY_ID}` });
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toBeEnabled());
    await new Promise((resolve) => setTimeout(resolve, 300));
    expect(screen.getByRole("combobox", { name: "Safra" })).not.toHaveTextContent("Sem safra");
    expect(screen.queryByText("Sugerida")).not.toBeInTheDocument();
  });

  it("clears a product of the URL that no longer exists", async () => {
    serveForm([]);
    server.use(
      http.get("/products/{id}", ({ response }) =>
        response.untyped(Response.json(errorBody("not_found", "Registro não encontrado."), { status: 404 })),
      ),
    );
    renderPage(<PurchaseFormPage />, { searchParams: "?produto=gone" });
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toBeDisabled());
    await userEvent.click(screen.getByRole("button", { name: "Registrar compra" }));
    expect(await screen.findByText("Escolha o produto.")).toBeInTheDocument();
  });
});

describe("the lists opened with ids that no longer exist", () => {
  it("drops an unknown safra and names an unknown product instead of saying Todos", async () => {
    servePartners([]);
    serveProducts([]);
    serveHarvests([]);
    const purchases = servePurchases(() => []);
    server.use(
      http.get("/products/{id}", ({ response }) =>
        response.untyped(Response.json(errorBody("not_found", "Registro não encontrado."), { status: 404 })),
      ),
      http.get("/harvests/{id}", ({ response }) =>
        response.untyped(Response.json(errorBody("not_found", "Registro não encontrado."), { status: 404 })),
      ),
    );
    renderPage(<PurchasesPage />, { searchParams: "?safra=gone&produto=gone" });
    await waitFor(() => expect(lastQuery(purchases).has("harvest_id")).toBe(false));
    expect(await screen.findByText("Produto: Produto não encontrado")).toBeInTheDocument();
  });
});

describe("Cadastrar contrato: the days", () => {
  it("keeps what was typed and says a negative or broken number is not a whole number", async () => {
    servePartners([aPartner({ id: PRODUCER_ID, name: "Produtor A" })]);
    serveProducts([aProduct({ id: SOY_ID })]);
    serveHarvests([aHarvest({ id: HARVEST_ID })]);
    serveNextNumbers({ purchase: "012/2026" });
    renderPage(<ContractCreatePage />, {
      searchParams: `?tipo=purchase&parceiro=${PRODUCER_ID}&produto=${SOY_ID}&safra=${HARVEST_ID}`,
    });
    await screen.findByRole("heading", { level: 2, name: "Quantidade e preço" });
    await userEvent.type(screen.getByRole("textbox", { name: "Quantidade" }), "100");
    await userEvent.type(screen.getByRole("textbox", { name: "Preço por saca" }), "6000");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    await userEvent.click(await screen.findByRole("radio", { name: "A prazo" }));
    const days = screen.getByRole("textbox", { name: "Dias" });
    await userEvent.type(days, "-1");
    expect(days).toHaveValue("-1");
    await userEvent.tab();
    expect(await screen.findByText("Use um número inteiro, de 0 em diante.")).toBeInTheDocument();
    await userEvent.clear(days);
    await userEvent.type(days, "1,5");
    expect(days).toHaveValue("1,5");
    expect(screen.getByText("Use um número inteiro, de 0 em diante.")).toBeInTheDocument();
  });
});
