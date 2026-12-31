import type { components } from "@/lib/api/schema";
import { aCompany, aHarvest, aProduct, aStockBalance, errorBody, pageOf } from "@/test/factories";

import { signedIn, type Handlers } from "./support/mock-api";

type PropertyData = components["schemas"]["PropertyData"];
type FieldData = components["schemas"]["FieldData"];
type MachineData = components["schemas"]["MachineData"];
type PlantingData = components["schemas"]["PlantingData"];
type ApplicationData = components["schemas"]["ApplicationData"];
type PlantingCostsData = components["schemas"]["PlantingCostsData"];
type HarvestComparisonData = components["schemas"]["HarvestComparisonData"];
type PlantingFiguresData = components["schemas"]["PlantingFiguresData"];

export const farmOwner = aCompany({ id: "f1", name: "Fazenda Paraúna", kind: "farm", document: "52998224725" });
export const merchantOwner = aCompany({ id: "g1", name: "Cerealista Dona", kind: "grain_merchant" });

export const PROPERTY_ID = "01960000-0000-7000-8000-000000000b21";
export const FIELD_ID = "01960000-0000-7000-8000-000000000b11";
export const PLANTING_ID = "01960000-0000-7000-8000-000000000b01";
export const HARVEST_ID = "01960000-0000-7000-8000-0000000000f1";
export const APPLICATION_ID = "01960000-0000-7000-8000-000000000a01";
const DISPERSE_ID = "01960000-0000-7000-8000-000000000d21";

export const parauna: PropertyData = {
  id: PROPERTY_ID,
  name: "Paraúna",
  created_at: "2025-09-01T12:00:00Z",
  deleted_at: null,
};

const truck: MachineData = {
  id: "01960000-0000-7000-8000-000000000b31",
  name: "Caminhão",
  kind: "truck",
  identification: "ABC1D23",
  active: true,
  created_at: "2026-01-10T12:00:00Z",
};

export const fieldA: FieldData = {
  id: FIELD_ID,
  name: "Talhão A",
  property_id: PROPERTY_ID,
  property_name: "Paraúna",
  area_m2: 2_420_000,
  created_at: "2025-09-01T12:00:00Z",
  deleted_at: null,
};

export const soy = aHarvest({ id: HARVEST_ID, name: "Soja 2025/26" });

export const planting: PlantingData = {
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
};

const disperse = aProduct({
  id: DISPERSE_ID,
  name: "Disperse",
  category: "agrochemical",
  subcategory: "herbicide",
  unit: "liter",
});

const disperseBalance = aStockBalance({
  company_id: farmOwner.id,
  owner_id: farmOwner.id,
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

export const application: ApplicationData = {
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
  machine_id: truck.id,
  machine_name: truck.name,
  notes: null,
  stock_status: "posted",
  stock_rejection: null,
  rejected_product_id: null,
  rejected_product_name: null,
  cost: 50_000,
  items: [
    {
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
      movement_id: "01960000-0000-7000-8000-000000000e01",
    },
  ],
  created_at: "2025-11-10T21:42:00Z",
};

const costs: PlantingCostsData = {
  planting,
  applications: [application],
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
};

export const HARVEST_RECORD_ID = "01960000-0000-7000-8000-000000000f01";

const harvestRecord = {
  id: HARVEST_RECORD_ID,
  planting_id: planting.id,
  field_id: planting.field_id,
  field_name: "Talhão A",
  property_name: "Paraúna",
  harvest_id: planting.harvest_id,
  harvest_name: "Soja 2025/26",
  harvested_on: "2026-04-02",
  net_grams: 18_000_000,
  final_grams: 17_460_000,
  destination_id: null,
  destination_name: null,
  ticket_code: "48213",
  ticket: null,
  notes: null,
  created_at: "2026-04-02T21:42:00Z",
  deleted_at: null,
};

const figures: PlantingFiguresData = {
  total: 1_250_000,
  cost_per_hectare: 5_165,
  cost_per_alqueire_paulista: 12_500,
  cost_per_alqueire_mineiro: 25_000,
  cost_per_sack: 4_295,
  final_grams: 17_460_000,
  net_grams: 18_000_000,
  planted_area_m2: 2_420_000,
  sacks: 29_100,
  sacks_per_hectare: 120,
  sacks_per_alqueire_paulista: 291,
  sacks_per_alqueire_mineiro: 582,
};

const comparison: HarvestComparisonData = {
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
  ],
  totals: figures,
  applications_total: 50_000,
  used_outside_fields: 7_000,
  general_expenses: 23_000,
  interest_total: 9_000,
  payroll_hidden: false,
};

const notFound = { status: 404, body: errorBody("not_found", "Registro não encontrado.") };
const one = <T extends { id: string }>(rows: T[], id: string) => {
  const row = rows.find((item) => item.id === id);
  return row ? { status: 200, body: { data: row } } : notFound;
};

export function farming(
  extra: Handlers = {},
  { companies = [farmOwner], applications = [application] }: { companies?: ReturnType<typeof aCompany>[]; applications?: ApplicationData[] } = {},
): Handlers {
  return {
    ...signedIn({ companies }),
    "GET /properties": () => ({ status: 200, body: pageOf([parauna], 20) }),
    "GET /properties/*": (_, [id]) => one([parauna], id),
    "GET /machines": () => ({ status: 200, body: pageOf([truck], 20) }),
    "GET /fields": () => ({ status: 200, body: pageOf([fieldA], 20) }),
    "GET /fields/*": (_, [id]) => one([fieldA], id),
    "GET /plantings": () => ({ status: 200, body: pageOf([planting], 20) }),
    "GET /plantings/*/costs": () => ({ status: 200, body: { data: costs } }),
    "GET /plantings/*": (_, [id]) => one([planting], id),
    "GET /field-applications": (request) =>
      new URL(request.url()).searchParams.get("stock_status") === "rejected"
        ? { status: 200, body: pageOf([], 1) }
        : { status: 200, body: pageOf(applications, 20) },
    "GET /field-applications/*": (_, [id]) => one(applications, id),
    "GET /harvest-records": () => ({ status: 200, body: pageOf([harvestRecord], 20) }),
    "GET /harvest-records/grain-merchant-tickets": () => ({ status: 200, body: { data: [] } }),
    "GET /harvest-records/*": (_, [id]) => one([harvestRecord], id),
    "GET /farming/reports/harvest": () => ({ status: 200, body: { data: comparison } }),
    "GET /harvests": () => ({ status: 200, body: pageOf([soy], 20) }),
    "GET /harvests/*": (_, [id]) => one([soy], id),
    "GET /products": () => ({ status: 200, body: pageOf([disperse], 20) }),
    "GET /products/*": (_, [id]) => one([disperse], id),
    "GET /stock-balances": () => ({ status: 200, body: pageOf([disperseBalance], 20) }),
    ...extra,
  };
}
