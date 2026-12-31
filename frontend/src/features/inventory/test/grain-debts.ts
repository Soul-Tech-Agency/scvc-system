import { HttpResponse, http as rawHttp } from "msw";

import type { components } from "@/lib/api/schema";
import { aStockBalance, pageOf } from "@/test/factories";
import { API_URL, http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import type {
  ChargeGrainDebtBody,
  OffsetGrainDebtBody,
  WaiveGrainDebtBody,
  GrainDebt,
  GrainDebtAction,
  GrainDebtHistoryEntry,
  GrainDebtSummaryRow,
} from "../api/grain-debts";

export const P1_ID = "0a000000-0000-4000-8000-000000000001";
export const P2_ID = "0a000000-0000-4000-8000-000000000002";
export const MILHO_ID = "0b000000-0000-4000-8000-000000000001";
export const SOJA_ID = "0b000000-0000-4000-8000-000000000002";
export const HARVEST_ID = "0c000000-0000-4000-8000-000000000001";

export function aGrainDebt(overrides: Partial<GrainDebt> = {}): GrainDebt {
  return {
    owner_id: P1_ID,
    owner_name: "P1",
    owner_is_shareholder: false,
    product_id: MILHO_ID,
    product_name: "Milho",
    category: "grain",
    unit: "kilogram",
    is_residue: false,
    harvest_id: HARVEST_ID,
    harvest_name: "Milho 2025/26",
    open_quantity: 18_000_000,
    status: "open",
    actions: { charge: true, offset: true, waive: true },
    offset_sources: [],
    ...overrides,
  };
}

export function aSummaryRow(overrides: Partial<GrainDebtSummaryRow> = {}): GrainDebtSummaryRow {
  return {
    product_id: MILHO_ID,
    product_name: "Milho",
    category: "grain",
    unit: "kilogram",
    open_quantity: 18_000_000,
    system_total_quantity: 120_000_000,
    ...overrides,
  };
}

export function aHistoryEntry(overrides: Partial<GrainDebtHistoryEntry> = {}): GrainDebtHistoryEntry {
  return {
    action_id: "0d000000-0000-4000-8000-000000000001",
    action: "charged",
    source: null,
    occurred_at: "2026-12-10T13:00:00-03:00",
    user_name: "Ana",
    owner_id: P1_ID,
    owner_name: "P1",
    product_id: MILHO_ID,
    product_name: "Milho",
    category: "grain",
    unit: "kilogram",
    is_residue: false,
    harvest_id: HARVEST_ID,
    harvest_name: "Milho 2025/26",
    from_harvest_id: null,
    from_harvest_name: null,
    quantity: 6_000_000,
    price_per_sack: 6_000,
    value: 600_000,
    title_id: "0e000000-0000-4000-8000-000000000001",
    reason: null,
    reference_price_per_sack: 6_200,
    reference_value: null,
    ticket_id: null,
    ticket_code: null,
    movement_id: "0f000000-0000-4000-8000-000000000001",
    reversed: null,
    ...overrides,
  };
}

export function anAction(overrides: Partial<GrainDebtAction> = {}): GrainDebtAction {
  return aHistoryEntry({
    action_id: "0d000000-0000-4000-8000-000000000009",
    action: "charged",
    occurred_at: "2026-12-16T10:00:00-03:00",
    user_name: "Dono 1",
    quantity: 18_000_000,
    price_per_sack: 6_000,
    value: 1_800_000,
    title_id: null,
    reference_price_per_sack: null,
    movement_id: "0f000000-0000-4000-8000-000000000009",
    ...overrides,
  });
}

type ContractEntry = components["schemas"]["GrainDebtHistoryEntryData"];

function asContract(entry: GrainDebtHistoryEntry): ContractEntry {
  return { ...entry, source: entry.source as ContractEntry["source"] };
}

function meta(query: URLSearchParams, total: number) {
  return { page: Number(query.get("page") ?? 1), per_page: Number(query.get("per_page") ?? 20), total };
}

export type Served = { queries: URLSearchParams[] };

export function serveGrainDebts(
  pick: (query: URLSearchParams) => GrainDebt[] | Response,
): Served {
  const served: Served = { queries: [] };
  server.use(
    http.get("/grain-debts", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      served.queries.push(query);
      const rows = pick(query);
      if (rows instanceof Response) return response.untyped(rows);
      const perPage = Number(query.get("per_page") ?? 20);
      return response(200).json({ data: rows.slice(0, perPage), meta: meta(query, rows.length) });
    }),
  );
  return served;
}

export function serveSummary(rows: GrainDebtSummaryRow[] | (() => Response)) {
  server.use(
    http.get("/grain-debts/summary", ({ response }) =>
      typeof rows === "function" ? response.untyped(rows()) : response(200).json({ data: rows }),
    ),
  );
}

export function serveHistory(
  pick: (query: URLSearchParams) => GrainDebtHistoryEntry[] | Response,
): Served {
  const served: Served = { queries: [] };
  server.use(
    http.get("/grain-debts/history", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      served.queries.push(query);
      const rows = pick(query);
      if (rows instanceof Response) return response.untyped(rows);
      return response(200).json({ data: rows.map(asContract), meta: meta(query, rows.length) });
    }),
  );
  return served;
}

export function serveCharge(
  answer: (body: ChargeGrainDebtBody) => Response | GrainDebtAction,
  ownStockLeft: number | null = null,
) {
  const bodies: ChargeGrainDebtBody[] = [];
  server.use(
    http.post("/grain-debts/charge", async ({ request, response }) => {
      const body = await request.json();
      bodies.push(body);
      const result = answer(body);
      if (result instanceof Response) return response.untyped(result);
      return response(201).json({
        data: asContract(result),
        ...(ownStockLeft === null
          ? {}
          : {
              negative_balances: [
                {
                  product_id: body.product_id,
                  owner_id: null,
                  harvest_id: body.harvest_id,
                  quantity: ownStockLeft,
                },
              ],
            }),
      });
    }),
  );
  return bodies;
}

export function serveOwnStock(quantity: number | null) {
  const queries: URLSearchParams[] = [];
  server.use(
    http.get("/stock-balances", ({ request, response }) => {
      queries.push(new URL(request.url).searchParams);
      const own = aStockBalance({ product_id: MILHO_ID, owner_id: null, harvest_id: HARVEST_ID, quantity: quantity ?? 0 });
      return response(200).json(pageOf(quantity === null ? [] : [own]));
    }),
  );
  return queries;
}

export function serveOffset() {
  const bodies: OffsetGrainDebtBody[] = [];
  server.use(
    http.post("/grain-debts/offset", async ({ request, response }) => {
      bodies.push(await request.json());
      return response(201).json({
        data: asContract(anAction({ action: "paid_with_grain", source: "offset", price_per_sack: null, value: null })),
      });
    }),
  );
  return bodies;
}

export function serveWaive(answer: () => Response | GrainDebtAction = () => anAction({ action: "waived" })) {
  const bodies: WaiveGrainDebtBody[] = [];
  server.use(
    http.post("/grain-debts/waive", async ({ request, response }) => {
      bodies.push(await request.json());
      const result = answer();
      if (result instanceof Response) return response.untyped(result);
      return response(201).json({ data: asContract(result) });
    }),
  );
  return bodies;
}

export function serveWaiverReversal() {
  const reasons: { id: string; reason: string }[] = [];
  server.use(
    http.post("/grain-debts/waivers/{action_id}/reverse", async ({ request, params, response }) => {
      const { reason } = await request.json();
      reasons.push({ id: String(params.action_id), reason });
      return response(200).json({ data: asContract(anAction({ action: "waived" })) });
    }),
  );
  return reasons;
}

export function serveBoardPrice(pricePerSack: number | null, productId = MILHO_ID) {
  const queries: URLSearchParams[] = [];
  server.use(
    rawHttp.get(`${API_URL}/board-prices`, ({ request }) => {
      const query = new URL(request.url).searchParams;
      queries.push(query);
      const data =
        pricePerSack === null
          ? []
          : [
              {
                id: "10000000-0000-4000-8000-000000000001",
                product_id: query.get("product_id") ?? productId,
                product_name: "Milho",
                price_per_sack: pricePerSack,
                effective_at: "2026-12-16T08:00:00-03:00",
                created_at: "2026-12-16T08:00:00-03:00",
              },
            ];
      return HttpResponse.json({ data, meta: { page: 1, per_page: 1, total: data.length } });
    }),
  );
  return queries;
}

export function apiError(status: number, code: string, message: string, extra: Record<string, unknown> = {}) {
  return HttpResponse.json({ error: { code, message, field: null, ...extra } }, { status });
}
