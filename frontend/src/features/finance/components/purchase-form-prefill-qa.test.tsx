import { configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { todayInBrasilia } from "@/lib/period";
import { aHarvest, aPartner, aProduct, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import { HARVEST_ID, PRODUCER_ID, SOY_ID, aBoardPrice, aPurchase } from "../test/factories";
import {
  answerNote,
  renderPage,
  serveBoardPrices,
  serveContracts,
  serveHarvests,
  serveNextNumbers,
  servePartners,
  serveProducts,
} from "../test/helpers";
import { PurchaseFormPage } from "./purchase-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

beforeEach(() => resetNavigation());

function setup() {
  servePartners([aPartner({ id: PRODUCER_ID, name: "João da Silva", types: ["producer"] })]);
  serveProducts([aProduct({ id: SOY_ID })]);
  serveHarvests([aHarvest({ id: HARVEST_ID })]);
  serveContracts(() => []);
  serveBoardPrices(() => [aBoardPrice({ effective_at: `${todayInBrasilia()}T11:00:00Z` })]);
  const bodies: unknown[] = [];
  server.use(
    http.get("/stock-balances", ({ response }) => response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } })),
    http.post("/purchases", async ({ request, response }) => {
      bodies.push(await request.json());
      return response(201).json({ negative_balances: [], data: aPurchase() });
    }),
  );
  return bodies;
}

describe("Registrar compra opened with the pickers of the URL", () => {
  it("prefills the producer, the product and the harvest and keeps them chosen", async () => {
    setup();
    renderPage(<PurchaseFormPage />, { searchParams: `?produtor=${PRODUCER_ID}&produto=${SOY_ID}&safra=${HARVEST_ID}` });
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Produtor" })).toHaveTextContent("João da Silva"));
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Produto" })).toHaveTextContent("Soja"));
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26"));
    expect(screen.queryByText("Sugerida")).not.toBeInTheDocument();
  });

  it("asks for the producer again instead of sending an id of the URL that no longer exists", async () => {
    const bodies = setup();
    server.use(
      http.get("/partners/{id}", ({ response }) =>
        response.untyped(Response.json(errorBody("not_found", "Registro não encontrado."), { status: 404 })),
      ),
    );
    renderPage(<PurchaseFormPage />, { searchParams: `?produtor=not-a-partner&produto=${SOY_ID}&safra=${HARVEST_ID}` });
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26"));
    await userEvent.type(screen.getByRole("textbox", { name: "Quantidade" }), "10");
    await screen.findByText(/^Lousa usada: R\$/);
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Produtor" })).not.toHaveAttribute("aria-busy", "true"));
    await answerNote();
    await userEvent.click(screen.getByRole("button", { name: "Registrar compra" }));
    await new Promise((resolve) => setTimeout(resolve, 600));
    expect(bodies).toEqual([]);
  });
});

describe("the pickers of the comercial opened with an id that does not exist", () => {
  it("does not say Todos in the producer filter while the list is filtered by an id of the URL that no longer exists", async () => {
    const { PurchasesPage } = await import("./purchases-page");
    const { servePurchases } = await import("../test/helpers");
    servePartners([aPartner({ id: PRODUCER_ID, name: "João da Silva" })]);
    serveProducts([aProduct({ id: SOY_ID })]);
    serveHarvests([aHarvest({ id: HARVEST_ID })]);
    const served = servePurchases(() => []);
    server.use(
      http.get("/partners/{id}", ({ response }) =>
        response.untyped(Response.json(errorBody("not_found", "Registro não encontrado."), { status: 404 })),
      ),
    );
    renderPage(<PurchasesPage />, { searchParams: "?produtor=not-a-partner&periodo=todos" });
    expect(await screen.findByRole("heading", { name: "Nada encontrado" })).toBeInTheDocument();
    expect(served.queries.filter((query) => query.get("per_page") !== "1").at(-1)?.get("producer_id")).toBe("not-a-partner");
    const trigger = screen.getByRole("combobox", { name: /Produtor/ });
    expect(trigger.textContent ?? "").not.toMatch(/Todos/);
  });
});

describe("Novo contrato opened with an id that does not exist", () => {
  it("asks for the partner again instead of sending an id of the URL that no longer exists", async () => {
    const { ContractCreatePage } = await import("./contract-form");
    const { addDays } = await import("@/lib/period");
    servePartners([aPartner({ id: PRODUCER_ID, name: "João da Silva" })]);
    serveProducts([aProduct({ id: SOY_ID })]);
    serveHarvests([aHarvest({ id: HARVEST_ID, name: "Soja 2026/27", starts_on: addDays(todayInBrasilia(), -30), ends_on: addDays(todayInBrasilia(), 120) })]);
    const bodies: unknown[] = [];
    server.use(
      http.get("/partners/{id}", ({ response }) =>
        response.untyped(Response.json(errorBody("not_found", "Registro não encontrado."), { status: 404 })),
      ),
      http.post("/contracts", async ({ request, response }) => {
        bodies.push(await request.json());
        return response.untyped(Response.json(errorBody("not_found", "Registro não encontrado."), { status: 404 }));
      }),
    );
    serveNextNumbers({ purchase: "012/2026" });
    renderPage(<ContractCreatePage />, { searchParams: `?tipo=purchase&parceiro=not-a-partner&produto=${SOY_ID}&safra=${HARVEST_ID}` });
    const opened = await screen.findByRole("heading", { level: 2, name: /^(O contrato|Quantidade e preço)$/ });
    if (opened.textContent === "Quantidade e preço") {
      await userEvent.type(screen.getByRole("textbox", { name: "Quantidade" }), "100");
      await userEvent.type(screen.getByRole("textbox", { name: "Preço por saca" }), "6000");
      await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
      await userEvent.click(await screen.findByRole("radio", { name: "Sobre rodas" }));
      await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
      const until = await screen.findByRole("textbox", { name: "Até" });
      await userEvent.clear(until);
      await userEvent.type(until, "30042099");
      await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
      await userEvent.click(await screen.findByRole("button", { name: "Cadastrar contrato" }));
      await screen.findByRole("heading", { level: 2, name: "O contrato" });
    }
    expect(await screen.findByRole("combobox", { name: "Produtor" })).not.toHaveTextContent("João da Silva");
    await new Promise((resolve) => setTimeout(resolve, 600));
    expect(bodies).toEqual([]);
  });
});
