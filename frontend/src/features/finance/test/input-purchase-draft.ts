import type { InputPurchaseDraft } from "../api/input-purchases";
import { DIESEL_ID, PARTNER_ID } from "./factories";

export const NOTE_ID = "01960000-0000-7000-8000-0000000000d8";
export const FERTILIZER_ID = "01960000-0000-7000-8000-0000000000d9";

type DraftItem = InputPurchaseDraft["items"][number];
type Overrides = Partial<Omit<InputPurchaseDraft, "note">> & { note?: Partial<InputPurchaseDraft["note"]> };

export function aSuppliesItem(overrides: Partial<DraftItem> = {}): DraftItem {
  return {
    description: "FERTILIZANTE 04-14-08",
    ncm: "31052000",
    unit: "TON",
    quantity: "10",
    unit_price: "2500",
    cost: 2_500_000,
    is_grain: false,
    product: { id: FERTILIZER_ID, name: "Fertilizante 04-14-08", unit: "kilogram" },
    quantities: { kilogram: 10_000_000, liter: null, unit: null },
    ...overrides,
  };
}

export function aDieselItem(overrides: Partial<DraftItem> = {}): DraftItem {
  return aSuppliesItem({
    description: "OLEO DIESEL S10",
    ncm: "27101921",
    unit: "L",
    quantity: "1000",
    unit_price: "6",
    cost: 600_000,
    product: { id: DIESEL_ID, name: "Diesel S10", unit: "liter" },
    quantities: { kilogram: null, liter: 1_000_000, unit: null },
    ...overrides,
  });
}

export function anInputPurchaseDraft({ note, ...overrides }: Overrides = {}): InputPurchaseDraft {
  return {
    note: {
      id: NOTE_ID,
      number: "5120",
      issued_on: "2026-03-12",
      issued_at: "2026-03-12T12:30:00Z",
      total: 3_150_000,
      nature: "VENDA DE MERCADORIA",
      source: "xml",
      signature: "valid",
      late: false,
      ...note,
    },
    issuer_name: "Fornecedor Exemplo",
    supplier: { id: PARTNER_ID, name: "Fornecedor Exemplo" },
    items_state: "read",
    items: [aSuppliesItem(), aDieselItem()],
    installments: [
      { due_on: "2026-04-12", amount: 1_575_000 },
      { due_on: "2026-05-12", amount: 1_575_000 },
    ],
    future_delivery: null,
    ...overrides,
  };
}
