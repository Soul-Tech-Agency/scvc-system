import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { vi } from "vitest";

import { accountKeys } from "@/lib/account/keys";
import type { components } from "@/lib/api/schema";
import {
  aCompany,
  aHarvest,
  aMovement,
  aPartner,
  aProduct,
  aStockBalance,
  aUser,
  errorBody,
  pageOf,
} from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { createTestQueryClient } from "@/test/render";

import { serveBoardPrice } from "./grain-debts";
import { serveBalances, serveFinanceWithoutSettlements, servePartners } from "./helpers";

type CompanyData = components["schemas"]["CompanyData"];
type ProductData = components["schemas"]["ProductData"];
type HarvestData = components["schemas"]["HarvestData"];
type PartnerData = components["schemas"]["PartnerData"];
type StockBalanceData = components["schemas"]["StockBalanceData"];

export const diesel = aProduct({
  id: "d1",
  name: "Diesel S10",
  category: "fuel",
  subcategory: "diesel_s10",
  unit: "liter",
});
export const soja = aProduct({ id: "p1" });
export const seed = aProduct({
  id: "s1",
  name: "Semente de milho",
  category: "seed",
  subcategory: "corn",
  unit: "unit",
});
export const oldHarvest = aHarvest({ id: "h1" });
export const newHarvest = aHarvest({
  id: "h2",
  name: "Soja 2026/27",
  starts_on: "2026-09-01",
  ends_on: "2099-04-30",
});
export const joao = aPartner({ id: "pj" });
export const dieselBalance = aStockBalance({
  product_id: "d1",
  product_name: "Diesel S10",
  category: "fuel",
  subcategory: "diesel_s10",
  unit: "liter",
  harvest_id: null,
  harvest_name: null,
  quantity: 3_000_000,
  value: 1_830_000,
  average_cost: 610,
});
export const grainBalances = [
  aStockBalance({ harvest_id: "h1", harvest_name: "Soja 2025/26", quantity: 8_000_000 }),
  aStockBalance({ harvest_id: "h2", harvest_name: "Soja 2026/27", quantity: 2_000_000 }),
  aStockBalance({ harvest_id: null, harvest_name: null, quantity: 500_000 }),
];

export const sister = aCompany({
  id: "c2",
  name: "Cerealista Filial",
  document: "11222333000262",
});

export type FormHarness = {
  sent: unknown[];
  balanceQueries: URLSearchParams[];
};

export function serveMovementForm({
  products = [diesel, soja, seed],
  harvests = [newHarvest, oldHarvest],
  partners = [joao],
  companies = [aCompany()],
  balances = (query: URLSearchParams): StockBalanceData[] =>
    query.get("product_id") === "d1" ? [dieselBalance] : grainBalances,
}: {
  products?: ProductData[];
  harvests?: HarvestData[];
  partners?: PartnerData[];
  companies?: CompanyData[];
  balances?: (query: URLSearchParams) => StockBalanceData[];
} = {}): FormHarness {
  const harness: FormHarness = { sent: [], balanceQueries: [] };
  server.use(
    http.get("/products", ({ response }) => response(200).json(pageOf(products, 20))),
    http.get("/products/{id}", ({ params, response }) => {
      const product = products.find((each) => each.id === params.id);
      return product
        ? response(200).json({ data: product })
        : response(404).json(errorBody("not_found", "Registro não encontrado."));
    }),
    http.get("/harvests", ({ request, response }) => {
      const crop = new URL(request.url).searchParams.get("crop");
      const rows = harvests.filter((harvest) => !crop || harvest.crop === crop);
      return response(200).json(pageOf(rows));
    }),
    http.get("/harvests/{id}", ({ params, response }) => {
      const harvest = harvests.find((each) => each.id === params.id);
      return harvest
        ? response(200).json({ data: harvest })
        : response(404).json(errorBody("not_found", "Registro não encontrado."));
    }),
    http.get("/companies", ({ response }) => response(200).json(pageOf(companies))),
    http.post("/movements", async ({ request, response }) => {
      harness.sent.push(await request.json());
      return response(201).json({ negative_balances: [], data: aMovement() });
    }),
  );
  servePartners(partners);
  serveFinanceWithoutSettlements();
  serveBoardPrice(null);
  const served = serveBalances((query) => balances(query));
  harness.balanceQueries = served.queries;
  return harness;
}

export function freezeClock(iso = "2026-10-15T15:00:00Z") {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(iso));
}

export async function chooseKind(name: string) {
  await userEvent.click(await screen.findByRole("radio", { name }));
}

export async function chooseProduct(name: RegExp) {
  await userEvent.click(await screen.findByRole("combobox", { name: "Produto" }));
  await userEvent.click(await screen.findByRole("option", { name }));
}

export function quantityBox() {
  return screen.getByRole("textbox", { name: "Quantidade" });
}

export function stepHeading(name: string) {
  return screen.findByRole("heading", { level: 2, name });
}

export async function continueStep(next: string) {
  await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
  await stepHeading(next);
}

export function meQueryClient() {
  const queryClient = createTestQueryClient();
  queryClient.setQueryData(accountKeys.me(), aUser());
  return queryClient;
}
