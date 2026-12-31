import type { components } from "@/lib/api/schema";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import { POSITION_HARVEST_ID, POSITION_PRODUCT_ID } from "./employee-payments";
import type { Served } from "./helpers";

type HarvestClosingData = components["schemas"]["HarvestClosingData"];
type HarvestClosingPreviewData = components["schemas"]["HarvestClosingPreviewData"];
type ClosingProductData = components["schemas"]["ClosingProductData"];
type PreviewProductData = components["schemas"]["PreviewProductData"];
type ClosingTicketData = components["schemas"]["ClosingTicketData"];
type ErrorBody = { error: { code: string; message: string; field?: string } };

export const CLOSING_ID = "01960000-0000-7000-8000-0000000007c1";
export const TICKET_1201 = "01960000-0000-7000-8000-0000000007t1";
export const TICKET_1202 = "01960000-0000-7000-8000-0000000007t2";
export const MOVEMENT_ID = "01960000-0000-7000-8000-0000000007m1";

export function aClosingTicket(overrides: Partial<ClosingTicketData> = {}): ClosingTicketData {
  return {
    ticket_id: TICKET_1201,
    ticket_scale_code: "1201",
    product_id: POSITION_PRODUCT_ID,
    quantity: 15_000_000,
    second_weighing_at: "2026-04-12T11:12:00Z",
    customer_id: "c1",
    customer_name: "Agro Comércio",
    refused: null,
    ...overrides,
  };
}

export const TWO_TICKETS = [
  aClosingTicket(),
  aClosingTicket({ ticket_id: TICKET_1202, ticket_scale_code: "1202", quantity: 5_799_000, second_weighing_at: "2026-04-15T13:40:00Z" }),
];

export function aClosingProduct(overrides: Partial<ClosingProductData> = {}): ClosingProductData {
  return {
    product_id: POSITION_PRODUCT_ID,
    product_name: "Soja",
    bought: 240_000_000,
    bought_unpriced: 0,
    average_purchase_price: 11_550,
    sold: 240_000_000,
    sold_unpriced: 0,
    average_sale_price: 12_025,
    gain_per_sack: 475,
    gross_result: 1_900_000,
    to_deliver: 60_000_000,
    company_stock: 0,
    to_receive: 30_000_000,
    uncovered: 30_000_000,
    owners: null,
    house_total: null,
    third_party_total: null,
    owing_total: null, silo_total: null,
    carried_surplus_quantity: 0,
    carried_surplus_value: 0,
    surplus_quantity: 20_799_000,
    surplus_price_per_sack: 12_000,
    surplus_value: 4_159_800,
    surplus_status: "recorded",
    surplus_movement_id: MOVEMENT_ID,
    surplus_rejection_code: null,
    missing_quantity: null,
    tickets: TWO_TICKETS,
    ...overrides,
  };
}

export function aPreviewProduct(overrides: Partial<PreviewProductData> = {}): PreviewProductData {
  return {
    ...aClosingProduct({
      surplus_status: null,
      surplus_movement_id: null,
      surplus_price_per_sack: null,
      surplus_value: 0,
      surplus_quantity: 0,
      missing_quantity: 20_799_000,
    }),
    board_price_id: "bp1",
    outside_stock: [],
    price_per_sack: 12_000,
    to_deliver_by_value: { contracts: 0, value: 0 },
    to_receive_by_value: { contracts: 0, value: 0 },
    ...overrides,
  };
}

export function aPreview(overrides: Partial<HarvestClosingPreviewData> = {}): HarvestClosingPreviewData {
  return {
    harvest_id: POSITION_HARVEST_ID,
    harvest_name: "Soja 2025/26",
    harvest_starts_on: "2025-09-01",
    harvest_ends_on: "2026-04-30",
    partial: false,
    tickets_in_review: 0,
    tickets_awaiting_approval: 0,
    total_result: null,
    totals: { bought: 240_000_000, sold: 240_000_000, owing_total: null, silo_total: null, total_result: null },
    products: [aPreviewProduct()],
    ...overrides,
  };
}

export function aClosing(overrides: Partial<HarvestClosingData> = {}): HarvestClosingData {
  return {
    id: CLOSING_ID,
    status: "closed",
    harvest_id: POSITION_HARVEST_ID,
    harvest_name: "Soja 2025/26",
    harvest_starts_on: "2025-09-01",
    harvest_ends_on: "2026-04-30",
    closed_at: "2026-04-30T18:00:00Z",
    closed_by: "m1",
    closed_by_name: "Ana Souza",
    reopened_at: null,
    reopened_by: null,
    reopened_by_name: null,
    reopen_reason: null,
    partial: false,
    outdated: false,
    total_result: 6_059_800,
    totals: { bought: 240_000_000, sold: 240_000_000, owing_total: null, silo_total: null, total_result: 6_059_800 },
    products: [aClosingProduct()],
    ...overrides,
  };
}

export function servePreview(read: () => HarvestClosingPreviewData | { status: number; body: ErrorBody }): Served {
  const record: Served = { queries: [], bodies: [] };
  server.use(
    http.get("/harvest-closings/preview", ({ request, response }) => {
      record.queries.push(new URL(request.url).searchParams);
      const result = read();
      if ("body" in result) return response.untyped(Response.json(result.body, { status: result.status }));
      return response(200).json({ data: result });
    }),
  );
  return record;
}

export function serveClosings(rows: () => HarvestClosingData[]): Served {
  const record: Served = { queries: [], bodies: [] };
  server.use(
    http.get("/harvest-closings", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      const all = rows();
      const perPage = Number(query.get("per_page") ?? 25);
      return response(200).json({ data: all.slice(0, perPage), meta: { page: 1, per_page: perPage, total: all.length } });
    }),
  );
  return record;
}

export function serveClosing(read: () => HarvestClosingData | { status: number; body: ErrorBody }): Served {
  const record: Served = { queries: [], bodies: [] };
  server.use(
    http.get("/harvest-closings/{id}", ({ request, response }) => {
      record.queries.push(new URL(request.url).searchParams);
      const result = read();
      if ("body" in result) return response.untyped(Response.json(result.body, { status: result.status }));
      return response(200).json({ data: result });
    }),
  );
  return record;
}

export function serveClose(answer: (body: unknown) => HarvestClosingData | { status: number; body: ErrorBody }): Served {
  const record: Served = { queries: [], bodies: [] };
  server.use(
    http.post("/harvest-closings", async ({ request, response }) => {
      const body: unknown = await request.json();
      record.bodies.push(body);
      const result = answer(body);
      if ("body" in result) return response.untyped(Response.json(result.body, { status: result.status }));
      return response(201).json({ data: result });
    }),
  );
  return record;
}

export function serveReopen(answer: (body: unknown) => HarvestClosingData | { status: number; body: ErrorBody }): Served {
  const record: Served = { queries: [], bodies: [] };
  server.use(
    http.post("/harvest-closings/{id}/reopen", async ({ request, response }) => {
      const body: unknown = await request.json();
      record.bodies.push(body);
      const result = answer(body);
      if ("body" in result) return response.untyped(Response.json(result.body, { status: result.status }));
      return response(200).json({ data: result });
    }),
  );
  return record;
}
