import type { QueryClient } from "@tanstack/react-query";
import { NuqsTestingAdapter, type OnUrlUpdateFunction } from "nuqs/adapters/testing";
import type { ReactElement } from "react";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import type { components } from "@/lib/api/schema";
import { aCompany, aHarvest, aProduct, aStockBalance } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany } from "@/test/render";

type ApplicationData = components["schemas"]["ApplicationData"];
type ApplicationItemData = components["schemas"]["ApplicationItemData"];
type PlantingData = components["schemas"]["PlantingData"];
type PlantingCostsData = components["schemas"]["PlantingCostsData"];
type HarvestData = components["schemas"]["HarvestData"];
type ProductData = components["schemas"]["ProductData"];
type StockBalanceData = components["schemas"]["StockBalanceData"];

export const APPLICATION_ID = "01960000-0000-7000-8000-000000000a01";
export const PLANTING_ID = "01960000-0000-7000-8000-000000000b01";
export const FIELD_ID = "01960000-0000-7000-8000-000000000b11";
export const HARVEST_ID = "01960000-0000-7000-8000-0000000000f1";
export const DISPERSE_ID = "01960000-0000-7000-8000-000000000d21";
export const MOVEMENT_ID = "01960000-0000-7000-8000-000000000e01";

export const farm = aCompany({ kind: "farm", name: "Fazenda Paraúna" });

export const soy = aHarvest({ id: HARVEST_ID, name: "Soja 2025/26" });

export const disperse = aProduct({
  id: DISPERSE_ID,
  name: "Disperse",
  category: "agrochemical",
  subcategory: "herbicide",
  unit: "liter",
});

export function aPlanting(overrides: Partial<PlantingData> = {}): PlantingData {
  return {
    id: PLANTING_ID,
    field_id: FIELD_ID,
    field_name: "Talhão A",
    property_name: "Paraúna",
    harvest_id: HARVEST_ID,
    harvest_name: "Soja 2025/26",
    crop: "soybean",
    season: null,
    starts_on: "2025-09-01",
    ends_on: "2026-04-30",
    planted_area_m2: 2_420_000,
    planted_on: "2025-09-20",
    cultivar: "BMX Desafio",
    created_at: "2025-09-20T12:00:00Z",
    deleted_at: null,
    ...overrides,
  };
}

export function anItem(overrides: Partial<ApplicationItemData> = {}): ApplicationItemData {
  return {
    product_id: DISPERSE_ID,
    product_name: "Disperse",
    product_unit: "liter",
    product_category: "agrochemical",
    product_subcategory: "herbicide",
    dose_per_area: 100,
    dose_area_unit: "alqueire_paulista",
    dose_per_pump: 1_000,
    quantity: 10_000,
    cost: 50_000,
    movement_id: MOVEMENT_ID,
    ...overrides,
  };
}

export function anApplication(overrides: Partial<ApplicationData> = {}): ApplicationData {
  return {
    id: APPLICATION_ID,
    planting_id: PLANTING_ID,
    field_id: FIELD_ID,
    field_name: "Talhão A",
    property_name: "Paraúna",
    harvest_id: HARVEST_ID,
    harvest_name: "Soja 2025/26",
    started_on: "2025-11-10",
    ended_on: "2025-11-11",
    applied_area_m2: 2_420_000,
    area_per_pump_m2: 242_000,
    pumps: 1_000,
    operation: "spraying",
    notes: null,
    stock_status: "posted",
    stock_rejection: null,
    rejected_product_id: null,
    rejected_product_name: null,
    cost: 50_000,
    items: [anItem()],
    created_at: "2025-11-10T21:42:00Z",
    ...overrides,
  };
}

export function withStatus(application: ApplicationData, status: string): ApplicationData {
  return { ...application, stock_status: status as ApplicationData["stock_status"] };
}

export function somePlantingCosts(overrides: Partial<PlantingCostsData> = {}): PlantingCostsData {
  return {
    planting: aPlanting(),
    applications: [anApplication()],
    applications_total: 50_000,
    expenses: [
      {
        kind: "title",
        id: "01960000-0000-7000-8000-000000000c51",
        description: "Pulverização aérea",
        category_name: "Serviços",
        date: "2025-11-15",
        amount: 1_200_000,
      },
    ],
    expenses_total: 1_200_000,
    total: 1_250_000,
    cost_per_hectare: 5_165,
    cost_per_alqueire_paulista: 12_500,
    cost_per_alqueire_mineiro: 25_000,
    final_grams: 0,
    net_grams: 0,
    planted_area_m2: 2_420_000,
    sacks: null,
    cost_per_sack: null,
    sacks_per_hectare: null,
    sacks_per_alqueire_paulista: null,
    sacks_per_alqueire_mineiro: null,
    ...overrides,
  };
}

export type Served = { queries: URLSearchParams[]; bodies: unknown[] };

function meta(query: URLSearchParams, total: number) {
  return { page: Number(query.get("page") ?? 1), per_page: Number(query.get("per_page") ?? 20), total };
}

const NOT_FOUND = { error: { code: "not_found", message: "Registro não encontrado.", field: null } };

export function serveApplications(rows: (query: URLSearchParams) => ApplicationData[], rejected = 0): Served {
  const record: Served = { queries: [], bodies: [] };
  server.use(
    http.get("/field-applications", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      if (query.get("stock_status") === "rejected" && query.get("per_page") === "1") {
        return response(200).json({ data: [], meta: meta(query, rejected) });
      }
      record.queries.push(query);
      const data = rows(query);
      return response(200).json({ data, meta: meta(query, data.length) });
    }),
  );
  return record;
}

export function serveApplication(next: () => ApplicationData): Served {
  const record: Served = { queries: [], bodies: [] };
  server.use(
    http.get("/field-applications/{id}", ({ request, response }) => {
      record.queries.push(new URL(request.url).searchParams);
      return response(200).json({ data: next() });
    }),
  );
  return record;
}

export function serveHarvests(rows: HarvestData[] = [soy]) {
  server.use(
    http.get("/harvests", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      return response(200).json({ data: rows, meta: meta(query, rows.length) });
    }),
    http.get("/harvests/{id}", ({ params, response }) => {
      const harvest = rows.find((row) => row.id === params.id);
      return harvest ? response(200).json({ data: harvest }) : response(404).json(NOT_FOUND);
    }),
  );
}

export function servePlantings(rows: PlantingData[] = [aPlanting()]) {
  server.use(
    http.get("/plantings", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      const harvest = query.get("harvest_id");
      const data = harvest ? rows.filter((row) => row.harvest_id === harvest) : rows;
      return response(200).json({ data, meta: meta(query, data.length) });
    }),
    http.get("/plantings/{id}", ({ params, response }) => {
      const planting = rows.find((row) => row.id === params.id);
      return planting ? response(200).json({ data: planting }) : response(404).json(NOT_FOUND);
    }),
  );
}

type FieldData = components["schemas"]["FieldData"];
type PropertyData = components["schemas"]["PropertyData"];

export const PROPERTY_ID = "01960000-0000-7000-8000-000000000b21";

export const parauna: PropertyData = {
  id: PROPERTY_ID,
  name: "Paraúna",
  created_at: "2025-09-01T12:00:00Z",
  deleted_at: null,
};

export function aField(overrides: Partial<FieldData> = {}): FieldData {
  return {
    id: FIELD_ID,
    name: "Talhão A",
    property_id: PROPERTY_ID,
    property_name: "Paraúna",
    area_m2: 2_420_000,
    created_at: "2025-09-01T12:00:00Z",
    deleted_at: null,
    ...overrides,
  };
}

export function serveFields(rows: FieldData[] = [aField()], properties: PropertyData[] = [parauna]): Served {
  const record: Served = { queries: [], bodies: [] };
  server.use(
    http.get("/fields", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      return response(200).json({ data: rows, meta: meta(query, rows.length) });
    }),
    http.get("/fields/{id}", ({ params, response }) => {
      const field = rows.find((row) => row.id === params.id);
      return field ? response(200).json({ data: field }) : response(404).json(NOT_FOUND);
    }),
    http.get("/properties", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      return response(200).json({ data: properties, meta: meta(query, properties.length) });
    }),
  );
  return record;
}

export function serveFarmFilters() {
  server.use(
    http.get("/fields", ({ request, response }) =>
      response(200).json({ data: [], meta: meta(new URL(request.url).searchParams, 0) }),
    ),
    http.get("/properties", ({ request, response }) =>
      response(200).json({ data: [], meta: meta(new URL(request.url).searchParams, 0) }),
    ),
  );
}

export function serveProducts(rows: ProductData[] = [disperse]) {
  server.use(
    http.get("/products", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      return response(200).json({ data: rows, meta: meta(query, rows.length) });
    }),
    http.get("/products/{id}", ({ params, response }) => {
      const product = rows.find((row) => row.id === params.id);
      return product ? response(200).json({ data: product }) : response(404).json(NOT_FOUND);
    }),
  );
}

export function serveBalances(rows: StockBalanceData[]) {
  server.use(
    http.get("/stock-balances", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      const data = rows.filter((row) => row.product_id === query.get("product_id"));
      return response(200).json({ data, meta: meta(query, data.length) });
    }),
  );
}

export const disperseBalance = aStockBalance({
  product_id: DISPERSE_ID,
  product_name: "Disperse",
  category: "agrochemical",
  subcategory: "herbicide",
  unit: "liter",
  harvest_id: null,
  harvest_name: null,
  quantity: 30_000,
  value: 150_000,
  average_cost: 5,
});

export function lastQuery(record: Served): URLSearchParams {
  return record.queries.at(-1) ?? new URLSearchParams();
}

export function renderPage(
  ui: ReactElement,
  {
    membership,
    searchParams = "",
    onUrlUpdate,
    queryClient,
  }: {
    membership?: ActiveCompany["membership"];
    searchParams?: string;
    onUrlUpdate?: OnUrlUpdateFunction;
    queryClient?: QueryClient;
  } = {},
) {
  return renderInCompany(
    <NuqsTestingAdapter searchParams={searchParams} onUrlUpdate={onUrlUpdate} hasMemory>
      {ui}
    </NuqsTestingAdapter>,
    { company: farm, ...(membership ? { membership } : {}), ...(queryClient ? { queryClient } : {}) },
  );
}
