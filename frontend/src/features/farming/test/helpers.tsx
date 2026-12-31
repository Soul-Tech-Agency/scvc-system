import { focusManager, type QueryClient } from "@tanstack/react-query";
import { act, waitFor } from "@testing-library/react";
import { NuqsTestingAdapter, type OnUrlUpdateFunction } from "nuqs/adapters/testing";
import type { ReactElement } from "react";
import { expect } from "vitest";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import type { components } from "@/lib/api/schema";
import { aCompany, aHarvest, aPartner, aPartnerDetail, aPartnerListItem, aProduct, aStockBalance } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany } from "@/test/render";

type ApplicationData = components["schemas"]["ApplicationData"];
type ApplicationItemData = components["schemas"]["ApplicationItemData"];
type PlantingData = components["schemas"]["PlantingData"];
type PlantingCostsData = components["schemas"]["PlantingCostsData"];
type HarvestData = components["schemas"]["HarvestData"];
type PlantingFiguresData = components["schemas"]["PlantingFiguresData"];
type HarvestRecordData = components["schemas"]["HarvestRecordData"];
type HarvestComparisonData = components["schemas"]["HarvestComparisonData"];
type MachineData = components["schemas"]["MachineData"];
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
    machine_id: null,
    machine_name: null,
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
    interest_total: 0,
    payroll_hidden: false,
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

export const HARVEST_RECORD_ID = "01960000-0000-7000-8000-000000000f01";

export function aHarvestRecord(overrides: Partial<HarvestRecordData> = {}): HarvestRecordData {
  return {
    id: HARVEST_RECORD_ID,
    planting_id: PLANTING_ID,
    field_id: FIELD_ID,
    field_name: "Talhão A",
    property_name: "Paraúna",
    harvest_id: HARVEST_ID,
    harvest_name: "Soja 2025/26",
    harvested_on: "2026-04-02",
    net_grams: 18_000_000,
    final_grams: 17_460_000,
    destination_id: "01960000-0000-7000-8000-000000000f11",
    destination_name: "Cerealista Boa Safra",
    ticket_code: "48213",
    ticket: null,
    notes: null,
    created_at: "2026-04-02T21:42:00Z",
    deleted_at: null,
    ...overrides,
  };
}

export function harvestedCosts(overrides: Partial<PlantingCostsData> = {}): PlantingCostsData {
  return somePlantingCosts({
    total: 65_340_000,
    cost_per_hectare: 270_000,
    cost_per_alqueire_paulista: 653_400,
    cost_per_alqueire_mineiro: 1_306_800,
    final_grams: 871_200_000,
    net_grams: 880_000_000,
    planted_area_m2: 2_420_000,
    sacks: 1_452_000,
    sacks_per_hectare: 6_000,
    sacks_per_alqueire_paulista: 14_520,
    sacks_per_alqueire_mineiro: 29_040,
    cost_per_sack: 4_500,
    ...overrides,
  });
}

export function aComparison(overrides: Partial<HarvestComparisonData> = {}): HarvestComparisonData {
  const harvested = harvestedCosts();
  const figures: PlantingFiguresData = {
    total: harvested.total,
    cost_per_hectare: harvested.cost_per_hectare,
    cost_per_alqueire_paulista: harvested.cost_per_alqueire_paulista,
    cost_per_alqueire_mineiro: harvested.cost_per_alqueire_mineiro,
    cost_per_sack: harvested.cost_per_sack,
    final_grams: harvested.final_grams,
    net_grams: harvested.net_grams,
    planted_area_m2: harvested.planted_area_m2,
    sacks: harvested.sacks,
    sacks_per_hectare: harvested.sacks_per_hectare,
    sacks_per_alqueire_paulista: harvested.sacks_per_alqueire_paulista,
    sacks_per_alqueire_mineiro: harvested.sacks_per_alqueire_mineiro,
  };
  return {
    harvest_id: HARVEST_ID,
    harvest_name: "Soja 2025/26",
    crop: "soybean",
    season: null,
    rows: [
      {
        ...figures,
        planting_id: PLANTING_ID,
        field_id: FIELD_ID,
        field_name: "Talhão A",
        property_name: "Paraúna",
      },
      {
        ...figures,
        planting_id: "01960000-0000-7000-8000-000000000b02",
        field_id: "01960000-0000-7000-8000-000000000b12",
        field_name: "Baixada",
        property_name: null,
        planted_area_m2: 96_800,
        total: 2_500_000,
        cost_per_hectare: 258_264,
        cost_per_alqueire_paulista: 625_000,
        cost_per_alqueire_mineiro: 1_250_000,
        final_grams: 0,
        net_grams: 0,
        sacks: null,
        sacks_per_hectare: null,
        sacks_per_alqueire_paulista: null,
        sacks_per_alqueire_mineiro: null,
        cost_per_sack: null,
      },
    ],
    totals: {
      ...figures,
      planted_area_m2: 2_516_800,
      total: 67_840_000,
      cost_per_hectare: 269_537,
      cost_per_alqueire_paulista: 652_314,
      cost_per_alqueire_mineiro: 1_304_628,
    },
    applications_total: 50_000,
    used_outside_fields: 7_000,
    general_expenses: 23_000,
    interest_total: 9_000,
    payroll_hidden: false,
    ...overrides,
  };
}

export function serveHarvestRecords(rows: (query: URLSearchParams) => HarvestRecordData[] = () => []): Served {
  const record: Served = { queries: [], bodies: [] };
  server.use(
    http.get("/harvest-records", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      const data = rows(query);
      return response(200).json({ data, meta: meta(query, data.length) });
    }),
  );
  return record;
}

export function serveComparison(next: (query: URLSearchParams) => HarvestComparisonData): Served {
  const record: Served = { queries: [], bodies: [] };
  server.use(
    http.get("/farming/reports/harvest", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      return response(200).json({ data: next(query) });
    }),
  );
  return record;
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

export type HeldAnswer = "found" | "missing" | "failed";

export const LOAD_ERROR = "Não foi possível ler agora.";

function failedLoad() {
  return Response.json({ error: { code: "internal", message: LOAD_ERROR, field: null } }, { status: 500 });
}

function heldAnswers() {
  const held: ((answer: HeldAnswer) => void)[] = [];
  return {
    next: () => new Promise<HeldAnswer>((resolve) => held.push(resolve)),
    answer: async (answer: HeldAnswer) => {
      await waitFor(() => expect(held.length).toBeGreaterThan(0));
      held.shift()?.(answer);
    },
    waiting: () => waitFor(() => expect(held.length).toBeGreaterThan(0)),
  };
}

export function holdPlanting() {
  const held = heldAnswers();
  server.use(
    http.get("/plantings/{id}", async ({ response }) => {
      const answer = await held.next();
      if (answer === "failed") return failedLoad();
      return answer === "found" ? response(200).json({ data: aPlanting() }) : response(404).json(NOT_FOUND);
    }),
  );
  return held;
}

export function holdField() {
  const held = heldAnswers();
  server.use(
    http.get("/fields/{id}", async ({ response }) => {
      const answer = await held.next();
      if (answer === "failed") return failedLoad();
      return answer === "found" ? response(200).json({ data: aField() }) : response(404).json(NOT_FOUND);
    }),
  );
  return held;
}

export function leaveWindowAndComeBack() {
  act(() => {
    focusManager.setFocused(false);
    focusManager.setFocused(true);
    focusManager.setFocused(undefined);
  });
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

export function aMachine(overrides: Partial<MachineData> = {}): MachineData {
  return {
    id: "01960000-0000-7000-8000-000000000b31",
    name: "Trator azul",
    kind: "tractor",
    identification: null,
    active: true,
    created_at: "2026-01-10T12:00:00Z",
    ...overrides,
  };
}

export function serveMachines(rows: MachineData[] = [aMachine()]): Served {
  const record: Served = { queries: [], bodies: [] };
  server.use(
    http.get("/machines", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      return response(200).json({ data: rows, meta: meta(query, rows.length) });
    }),
  );
  return record;
}

export const BOA_SAFRA_ID = "01960000-0000-7000-8000-000000000f11";

export const boaSafra = aPartner({ id: BOA_SAFRA_ID, name: "Cerealista Boa Safra", types: ["grain_merchant"] });

export function servePartners(rows = [boaSafra]) {
  server.use(
    http.get("/partners", ({ request, response }) =>
      response(200).json({ data: rows.map(aPartnerListItem), meta: meta(new URL(request.url).searchParams, rows.length) }),
    ),
    http.get("/partners/{id}", ({ params, response }) => {
      const partner = rows.find((row) => row.id === params.id);
      return partner ? response(200).json({ data: aPartnerDetail(partner) }) : response(404).json(NOT_FOUND);
    }),
  );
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
