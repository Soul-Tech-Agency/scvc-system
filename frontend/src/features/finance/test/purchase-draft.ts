import type { PurchaseDraft } from "../api/purchases";
import type { Ticket } from "../api/stock";
import { HARVEST_ID, PRODUCER_ID, SOY_ID, aTicket, sacks } from "./factories";

export const NOTE_ID = "01960000-0000-7000-8000-0000000000d8";

type Overrides = Partial<Omit<PurchaseDraft, "note">> & { note?: Partial<PurchaseDraft["note"]> };

export function aNoteItem(overrides: Partial<PurchaseDraft["items"][number]> = {}): PurchaseDraft["items"][number] {
  return { description: "SOJA EM GRAOS", ncm: "12019000", unit: "KG", quantity: "30000", unit_price: "2.05", ...overrides };
}

export function aPurchaseDraft({ note, ...overrides }: Overrides = {}): PurchaseDraft {
  return {
    note: {
      id: NOTE_ID,
      number: "4821",
      issued_on: "2026-03-10",
      issued_at: "2026-03-10T12:30:00Z",
      total: 6_150_000,
      nature: "VENDA DE PRODUCAO DO ESTABELECIMENTO",
      source: "xml",
      signature: "valid",
      late: false,
      ...note,
    },
    issuer_name: "João Exemplo",
    producer: { id: PRODUCER_ID, name: "João Exemplo" },
    product: { id: SOY_ID, name: "Soja" },
    quantity: sacks(500),
    price_per_sack: 12_300,
    items_state: "read",
    items: [aNoteItem()],
    future_delivery: null,
    ticket_id: null,
    ...overrides,
  };
}

export function aLoadOf(partnerId: string, name: string, overrides: Partial<Ticket> = {}): Ticket {
  return aTicket({
    direction: "inbound",
    stock_status: "posted",
    stock_weight_kg: "29700",
    harvest_id: HARVEST_ID,
    harvest_name: "Soja 2025/26",
    participants: [
      {
        alias_id: "01960000-0000-7000-8000-0000000001f4",
        external_id: "15",
        name: "PRODUTOR",
        own_stock: false,
        partner_id: partnerId,
        partner_name: name,
        partner_type: "producer",
      },
    ],
    ...overrides,
  });
}
