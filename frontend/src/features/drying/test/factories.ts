import type { components } from "@/lib/api/schema";

type DryerData = components["schemas"]["DryerData"];
type SiloData = components["schemas"]["SiloData"];
type ShiftSummaryData = components["schemas"]["ShiftSummaryData"];
type ShiftData = components["schemas"]["ShiftData"];
type ReadingData = components["schemas"]["ReadingData"];
type CostReportData = components["schemas"]["CostReportData"];
type CategoryData = components["schemas"]["CategoryData"];

export const ME_ID = "01960000-0000-7000-8000-0000000000b1";
export const CARLOS = { user_id: ME_ID, name: "Carlos Souza" };
export const MARIA = { user_id: "01960000-0000-7000-8000-0000000000b2", name: "Maria Lima" };

export function aDryer(overrides: Partial<DryerData> = {}): DryerData {
  return {
    id: "dryer-1",
    name: "Secador 1",
    temperature_names: ["Temperatura 1", "Temperatura 2", "Temperatura 3"],
    created_at: "2026-03-01T10:00:00Z",
    deleted_at: null,
    ...overrides,
  };
}

export function aSilo(overrides: Partial<SiloData> = {}): SiloData {
  return { id: "silo-3", name: "Silo 3", created_at: "2026-03-01T10:00:00Z", deleted_at: null, ...overrides };
}

export function aReading(overrides: Partial<ReadingData> = {}): ReadingData {
  return {
    id: "reading-1",
    read_at: "2026-03-15T07:00:00-03:00",
    moisture_in: "18.5",
    moisture_out: "13.5",
    temperatures: ["85", "42", "38"],
    silo_id: "silo-3",
    silo_name: "Silo 3",
    ...overrides,
  };
}

export function aShiftSummary(overrides: Partial<ShiftSummaryData> = {}): ShiftSummaryData {
  return {
    id: "shift-1",
    dryer_id: "dryer-1",
    dryer_name: "Secador 1",
    date: "2026-03-15",
    period: "day",
    starts_at: "2026-03-15T07:00:00-03:00",
    ends_at: "2026-03-15T19:00:00-03:00",
    operator_user_id: ME_ID,
    operator_name: "Carlos Souza",
    helper_name: null,
    product_id: null,
    product_name: null,
    notes: null,
    reading_count: 0,
    avg_moisture_in: null,
    avg_moisture_out: null,
    points_removed: null,
    version: 1,
    created_at: "2026-03-15T10:00:00Z",
    ...overrides,
  };
}

export function aShift(overrides: Partial<ShiftData> = {}): ShiftData {
  return {
    ...aShiftSummary(),
    temperature_names: ["Temperatura 1", "Temperatura 2", "Temperatura 3"],
    readings: [],
    ...overrides,
  };
}

export function aCostReport(overrides: Partial<CostReportData> = {}): CostReportData {
  return {
    from: "2026-02-01",
    to: "2026-04-30",
    items: [
      { category_id: "cat-lenha", category_name: "Lenha", total: 5_000_000, share: 100, counted: 5_000_000 },
      { category_id: "cat-energia", category_name: "Energia", total: 3_000_000, share: 80, counted: 2_400_000 },
      { category_id: "cat-agua", category_name: "Água", total: 200_000, share: 100, counted: 200_000 },
      { category_id: "cat-salarios", category_name: "Salários da secagem", total: 2_400_000, share: 100, counted: 2_400_000 },
    ],
    cost: 10_000_000,
    received_kg: 12_000_000,
    dried_kg: 7_500_000,
    received_sacks: 20_000_000,
    dried_sacks: 12_500_000,
    cost_per_received_sack: 50,
    cost_per_dried_sack: 80,
    fee_per_sack: 120,
    difference_per_sack: 70,
    products: [
      { product_id: "p-milho", product_name: "Milho", received_kg: 3_000_000, dried_kg: 2_100_000 },
      { product_id: "p-soja", product_name: "Soja", received_kg: 9_000_000, dried_kg: 5_400_000 },
    ],
    ...overrides,
  };
}

export function aCategory(overrides: Partial<CategoryData> = {}): CategoryData {
  return {
    id: "cat-lenha",
    name: "Lenha",
    kind: "expense",
    system_key: null,
    is_payroll: false,
    created_at: "2026-03-01T10:00:00Z",
    deleted_at: null,
    ...overrides,
  };
}
