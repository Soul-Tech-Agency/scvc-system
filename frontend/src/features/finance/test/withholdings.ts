import type { components } from "@/lib/api/schema";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import { PRODUCER_ID } from "./factories";
import type { Served } from "./helpers";

type WithholdingTaxData = components["schemas"]["WithholdingTaxData"];
type WithheldAmountData = components["schemas"]["WithheldAmountData"];
type WithholdingTaxUpdateBody = components["schemas"]["WithholdingTaxUpdateBody"];
type WithheldTotalData = components["schemas"]["WithheldTotalData"];
type ProducerWithholdingTaxData = components["schemas"]["ProducerWithholdingTaxData"];
type ProducerWithholdingsData = components["schemas"]["ProducerWithholdingsData"];
type PurchaseWithholdingData = components["schemas"]["PurchaseWithholdingData"];
type WithholdingGuideData = components["schemas"]["WithholdingGuideData"];
type GuideWaitingForNoteData = components["schemas"]["GuideWaitingForNoteData"];
type GuideWaitingForNoteListMeta = components["schemas"]["GuideWaitingForNoteListMeta"];
type PurchaseWaitingForNoteData = components["schemas"]["PurchaseWaitingForNoteData"];

export const FUNRURAL_ID = "01960000-0000-7000-8000-0000000004a1";
export const PIS_ID = "01960000-0000-7000-8000-0000000004a2";
export const OLD_TAX_ID = "01960000-0000-7000-8000-0000000004a3";
export const RECEITA_ID = "01960000-0000-7000-8000-0000000000c9";
export const MONTH_TITLE_ID = "01960000-0000-7000-8000-0000000004b1";

const NOT_FOUND = { error: { code: "not_found", message: "Registro não encontrado.", field: null } };

export function aWithholdingTax(overrides: Partial<WithholdingTaxData> = {}): WithholdingTaxData {
  return {
    id: FUNRURAL_ID,
    name: "Funrural",
    rate: "1.63",
    withheld_by_default: true,
    active: true,
    payee_id: RECEITA_ID,
    payee_name: "Receita Federal",
    due_day: 20,
    due_day_adjustment: "previous_business_day",
    created_at: "2026-03-01T12:00:00Z",
    deleted_at: null,
    ...overrides,
  };
}

export function aWithheldAmount(overrides: Partial<WithheldAmountData> = {}): WithheldAmountData {
  return {
    purchase_id: "01960000-0000-7000-8000-0000000002e1",
    purchased_on: "2026-03-10",
    producer_id: PRODUCER_ID,
    producer_name: "Pedro",
    product_id: "01960000-0000-7000-8000-0000000000d1",
    product_name: "Soja",
    gross_value: 3_000_000,
    tax_id: FUNRURAL_ID,
    tax_name: "Funrural",
    rate: "1.63",
    amount: 48_900,
    status: "withheld",
    title_id: MONTH_TITLE_ID,
    title_status: "open",
    competence: `${(overrides.purchased_on ?? "2026-03-10").slice(0, 7)}-01`,
    competence_pending: null,
    competence_pending_reason: null,
    competence_source: "purchased_on",
    due_on: "2026-04-20",
    ...overrides,
  };
}

export function anUpdate(
  tax: WithholdingTaxData = aWithholdingTax(),
  meta: Partial<WithholdingTaxUpdateBody["meta"]> = {},
): WithholdingTaxUpdateBody {
  return { data: tax, meta: { months_recalculated: 0, months_kept: 0, ...meta } };
}

export function aTotal(overrides: Partial<WithheldTotalData> = {}): WithheldTotalData {
  return { tax_id: FUNRURAL_ID, name: "Funrural", amount: 48_900, reverted: 0, ...overrides };
}

export function aProducerTax(overrides: Partial<ProducerWithholdingTaxData> = {}): ProducerWithholdingTaxData {
  return {
    tax_id: FUNRURAL_ID,
    name: "Funrural",
    rate: "1.63",
    active: true,
    withheld_by_default: true,
    setting: null,
    withheld: true,
    ...overrides,
  };
}

export function producerWithholdings(
  taxes: ProducerWithholdingTaxData[],
  overrides: Partial<ProducerWithholdingsData> = {},
): ProducerWithholdingsData {
  return { producer_id: PRODUCER_ID, producer_name: "Pedro", taxes, ...overrides };
}

export function aPurchaseWithholding(overrides: Partial<PurchaseWithholdingData> = {}): PurchaseWithholdingData {
  return { tax_id: FUNRURAL_ID, name: "Funrural", rate: "1.63", amount: 48_900, status: "withheld", ...overrides };
}

export function aWithholdingGuide(overrides: Partial<WithholdingGuideData> = {}): WithholdingGuideData {
  return {
    title_id: MONTH_TITLE_ID,
    description: "Funrural retido em 11/2026",
    tax_name: "Funrural",
    competence: "2026-11-01",
    number: 1,
    due_on: "2026-12-18",
    original: 48_900,
    reversed: 0,
    paid: 0,
    open: 48_900,
    difference: 0,
    status: "open",
    overdue: false,
    ...overrides,
  };
}

export function aGuideWaitingForNote(overrides: Partial<GuideWaitingForNoteData> = {}): GuideWaitingForNoteData {
  return {
    title_id: MONTH_TITLE_ID,
    title_description: "Funrural retido em 11/2026",
    due_on: "2026-12-18",
    guide_paid: false,
    purchases_count: 3,
    amount: 58_680,
    ...overrides,
  };
}

export function aPurchaseWaitingForNote(
  overrides: Partial<PurchaseWaitingForNoteData> = {},
): PurchaseWaitingForNoteData {
  return {
    purchase_id: "01960000-0000-7000-8000-0000000002e1",
    producer_name: "Pedro",
    purchased_on: "2026-11-03",
    product_name: "Soja",
    gross_value: 2_000_000,
    tax_name: "Funrural",
    rate: "1.63",
    amount: 32_600,
    producer_note: "with_note",
    ...overrides,
  };
}

function served(): Served {
  return { queries: [], bodies: [] };
}

export function serveWaitingForNote(
  read: (query: URLSearchParams) => GuideWaitingForNoteData[] = () => [],
  {
    meta = {},
    purchases = () => [],
  }: {
    meta?: Partial<GuideWaitingForNoteListMeta>;
    purchases?: (titleId: string) => PurchaseWaitingForNoteData[];
  } = {},
): { guides: URLSearchParams[]; purchases: URLSearchParams[] } {
  const guidesAsked: URLSearchParams[] = [];
  const purchasesAsked: URLSearchParams[] = [];
  server.use(
    http.get("/purchase-withholdings/waiting-for-note", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      guidesAsked.push(query);
      const data = read(query);
      return response(200).json({
        data,
        meta: {
          purchases_count: data.reduce((sum, guide) => sum + guide.purchases_count, 0),
          amount: data.reduce((sum, guide) => sum + guide.amount, 0),
          months: ["2026-12-01", "2026-11-01"],
          paid_purchases_count: 0,
          ...meta,
        },
      });
    }),
    http.get("/purchase-withholdings/waiting-for-note/purchases", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      purchasesAsked.push(query);
      const rows = purchases(query.get("title_id") ?? "");
      const page = Number(query.get("page") ?? 1);
      const perPage = Number(query.get("per_page") ?? 20);
      return response(200).json({
        data: rows.slice((page - 1) * perPage, page * perPage),
        meta: { page, per_page: perPage, total: rows.length },
      });
    }),
  );
  return { guides: guidesAsked, purchases: purchasesAsked };
}

export function serveWithholdingTaxes(rows: WithholdingTaxData[]): Served {
  serveWaitingForNote();
  const record = served();
  server.use(
    http.get("/withholding-taxes", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      const active = query.get("active");
      const data = active === null ? rows : rows.filter((row) => String(row.active) === active);
      return response(200).json({
        data,
        meta: { page: 1, per_page: Number(query.get("per_page") ?? 20), total: data.length },
      });
    }),
    http.get("/withholding-taxes/{id}", ({ params, response }) => {
      const tax = rows.find((row) => row.id === params.id);
      return tax ? response(200).json({ data: tax }) : response(404).json(NOT_FOUND);
    }),
  );
  return record;
}

export function servePurchaseWithholdings(
  read: (query: URLSearchParams) => WithheldAmountData[],
  totals: WithheldTotalData[] = [],
): Served {
  const record = served();
  server.use(
    http.get("/purchase-withholdings", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      const rows = read(query);
      return response(200).json({
        data: rows,
        meta: {
          page: Number(query.get("page") ?? 1),
          per_page: Number(query.get("per_page") ?? 20),
          total: rows.length,
          totals: rows.length > 0 ? totals : [],
        },
      });
    }),
  );
  return record;
}

export function serveWithholdingGuides(read: (query: URLSearchParams) => WithholdingGuideData[]): Served {
  const record = served();
  server.use(
    http.get("/purchase-withholdings/guides", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      const data = read(query);
      const sum = (amountOf: (guide: WithholdingGuideData) => number) =>
        data.reduce((total, guide) => total + amountOf(guide), 0);
      return response(200).json({
        data,
        meta: {
          in_force: sum((guide) => guide.original - guide.reversed),
          paid: sum((guide) => guide.paid),
          open: sum((guide) => guide.open),
          count: data.length,
          reversed_count: data.filter((guide) => guide.status === "reversed").length,
        },
      });
    }),
  );
  return record;
}

export function serveProducerWithholdings(read: (producerId: string) => ProducerWithholdingsData): Served {
  const record = served();
  server.use(
    http.get("/producer-withholdings/{producer_id}", ({ params, response }) => {
      record.queries.push(new URLSearchParams({ producer: String(params.producer_id) }));
      return response(200).json({ data: read(String(params.producer_id)) });
    }),
  );
  return record;
}
