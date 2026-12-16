import { HttpResponse, http as rawHttp } from "msw";
import { createOpenApiHttp } from "openapi-msw";

import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import type {
  Encontro,
  EncontroAuthor,
  EncontroCandidate,
  EncontroListItem,
  EncontroPaths,
  EncontroReviewItem,
  SettlementEncontroOffset,
} from "../api/encontro-paths";
import type { TitleDetail } from "../api/titles";
import { PARTNER_ID, TITLE_ID, aSettlement, aTitle } from "./factories";

export const encontroHttp = createOpenApiHttp<EncontroPaths>({ baseUrl: API_URL });

export const ENCONTRO_ID = "01960000-0000-7000-8000-0000000002e1";
export const RECEIVABLE_ID = "01960000-0000-7000-8000-0000000002a2";
export const OTHER_RECEIVABLE_ID = "01960000-0000-7000-8000-0000000002a3";
export const PAYABLE_SETTLEMENT_ID = "01960000-0000-7000-8000-0000000002b1";
export const RECEIVABLE_SETTLEMENT_ID = "01960000-0000-7000-8000-0000000002b2";
export const MEMBER_ID = "01960000-0000-7000-8000-0000000000a1";
export const ENCONTRO_REASON = "Acordo de 25/09: milho abatido do adiantamento";

export type Failure = { status: 403 | 404 | 409 | 422; code: string; message: string; field?: string | null };

function failureBody(failure: Failure) {
  return { error: { code: failure.code, message: failure.message, field: failure.field ?? null } };
}

type TitleData = ReturnType<typeof aTitle>;

export function aPurchasePayable(overrides: Partial<TitleData> & Record<string, unknown> = {}): TitleData {
  return {
    ...aTitle({
      kind: "payable",
      origin: "purchase",
      origin_id: "01960000-0000-7000-8000-0000000003a1",
      description: "Compra de milho em 23/09/2026",
      partner_id: PARTNER_ID,
      partner_name: "João Pereira",
      amount: 4_918_500,
      open_amount: 4_918_500,
      created_at: "2026-09-23T15:00:00Z",
      installments: [
        { number: 1, due_on: "2026-10-23", amount: 4_918_500, open: 4_918_500, settled: 0, overdue: false, status: "open" },
      ],
    }),
    can_encontro: true,
    can_reverse_encontro: true,
    issued_on: "2026-09-23",
    ...overrides,
  } as TitleData;
}

export function aCandidate(overrides: Partial<EncontroCandidate> = {}): EncontroCandidate {
  return {
    title_id: RECEIVABLE_ID,
    kind: "receivable",
    description: "Adiantamento para a colheita",
    origin: "manual",
    installment_number: 1,
    issued_on: "2026-08-02",
    due_on: "2026-10-30",
    open_amount: 6_000_000,
    version: 5,
    requires_owner: false,
    owner_reason: null,
    ...overrides,
  };
}

export function anEncontro(overrides: Partial<Encontro> = {}): Encontro {
  return {
    id: ENCONTRO_ID,
    purpose: "encontro",
    amount: 4_918_500,
    settled_on: "2026-09-25",
    reason: ENCONTRO_REASON,
    partner_id: PARTNER_ID,
    partner_name: "João Pereira",
    payable: {
      title_id: TITLE_ID,
      kind: "payable",
      description: "Compra de milho em 23/09/2026",
      installment_number: 1,
      settlement_id: PAYABLE_SETTLEMENT_ID,
    },
    receivable: {
      title_id: RECEIVABLE_ID,
      kind: "receivable",
      description: "Adiantamento para a colheita",
      installment_number: 1,
      settlement_id: RECEIVABLE_SETTLEMENT_ID,
    },
    created_by_name: "Ana Souza",
    created_at: "2026-09-25T17:02:00Z",
    reversed: null,
    ...overrides,
  };
}

export function aListItem(overrides: Partial<EncontroListItem> = {}): EncontroListItem {
  return {
    ...anEncontro(),
    created_by: MEMBER_ID,
    payable_created_by: MEMBER_ID,
    payable_created_by_kind: "user",
    payable_created_by_name: "Ana Souza",
    payable_created_at: "2026-09-23T15:00:00Z",
    ...overrides,
  };
}

export function anEncontroOffset(overrides: Partial<SettlementEncontroOffset> = {}): SettlementEncontroOffset {
  return {
    id: ENCONTRO_ID,
    purpose: "encontro",
    contract_id: null,
    sale_id: null,
    reason: ENCONTRO_REASON,
    counterpart: {
      title_id: RECEIVABLE_ID,
      kind: "receivable",
      description: "Adiantamento para a colheita",
      installment_number: 1,
    },
    reversed: null,
    partner_purged: false,
    ...overrides,
  };
}

export function anEncontroSettlement(
  offset: Partial<SettlementEncontroOffset> = {},
  overrides: Record<string, unknown> = {},
): TitleDetail["settlements"][number] {
  return {
    ...aSettlement({
      id: PAYABLE_SETTLEMENT_ID,
      kind: "offset",
      account_id: null,
      account_name: null,
      amount: 4_918_500,
      net: 4_918_500,
      settled_on: "2026-09-25",
    }),
    offset: anEncontroOffset(offset),
    ...overrides,
  } as TitleDetail["settlements"][number];
}

export function aReviewItem(overrides: Partial<EncontroReviewItem> = {}): EncontroReviewItem {
  return {
    checked: null,
    operation: { kind: "purchase", id: "01960000-0000-7000-8000-0000000003a1", date: "2026-09-14" },
    title: { title_id: TITLE_ID, kind: "payable", description: "Compra de milho", installment_number: 1 },
    encontro: { id: ENCONTRO_ID, settled_on: "2026-09-25", amount: 4_918_500, reason: ENCONTRO_REASON },
    ...overrides,
  };
}

type Answer<T> = T | Failure | "network";

function isFailure(value: unknown): value is Failure {
  return typeof value === "object" && value !== null && "code" in value && "status" in value;
}

export type EncontroServer = {
  candidates: string[];
  registers: unknown[];
  reverses: { id: string; body: unknown }[];
  lists: URLSearchParams[];
  exports: URLSearchParams[];
  reviews: URLSearchParams[];
  checks: unknown[];
  documents: number;
  documentBodies: string[];
};

export function serveEncontros({
  candidates = [aCandidate()],
  register = [anEncontro()],
  reverse = null,
  title = () => aPurchasePayable(),
  list = () => [aListItem()],
  total,
  reviews = () => [],
  check = null,
  authors = [{ id: MEMBER_ID, name: "Ana Souza" }],
  documents = "ok",
}: {
  candidates?: Answer<EncontroCandidate[]>;
  register?: Answer<Encontro>[];
  reverse?: Failure | "network" | null;
  title?: () => TitleDetail;
  list?: (query: URLSearchParams) => EncontroListItem[] | Failure;
  total?: number;
  reviews?: (query: URLSearchParams) => EncontroReviewItem[];
  check?: Failure | null;
  authors?: EncontroAuthor[];
  documents?: "ok" | Failure;
} = {}): EncontroServer {
  const record: EncontroServer = {
    candidates: [],
    registers: [],
    reverses: [],
    lists: [],
    exports: [],
    reviews: [],
    checks: [],
    documents: 0,
    documentBodies: [],
  };
  server.use(
    encontroHttp.get("/titles/{id}/encontro-candidates", ({ params, response }) => {
      record.candidates.push(String((params as { id?: string }).id));
      if (candidates === "network") return HttpResponse.error();
      if (isFailure(candidates)) return response(candidates.status).json(failureBody(candidates));
      return response(200).json({ data: candidates });
    }),
    encontroHttp.post("/offsets", async ({ request, response }) => {
      record.registers.push(await request.json());
      const step = register[Math.min(record.registers.length - 1, register.length - 1)] ?? anEncontro();
      if (step === "network") return HttpResponse.error();
      if (isFailure(step)) return response(step.status).json(failureBody(step));
      return response(201).json({ data: step });
    }),
    encontroHttp.get("/offsets", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.lists.push(query);
      const rows = list(query);
      if (isFailure(rows)) return response(rows.status).json(failureBody(rows));
      const page = Number(query.get("page") ?? 1);
      const perPage = Number(query.get("per_page") ?? 20);
      return response(200).json({ data: rows, meta: { page, per_page: perPage, total: total ?? rows.length } });
    }),
    encontroHttp.get("/offsets/export.csv", ({ request }) => {
      record.exports.push(new URL(request.url).searchParams);
      return new HttpResponse("﻿data;valor\n", { headers: { "Content-Type": "text/csv" } });
    }),
    encontroHttp.post("/offsets/{id}/reverse", async ({ params, request, response }) => {
      record.reverses.push({ id: String((params as { id?: string }).id), body: await request.json() });
      if (reverse === "network") return HttpResponse.error();
      if (reverse) return response(reverse.status).json(failureBody(reverse));
      return response(200).json({ data: title() });
    }),
    encontroHttp.get("/offsets/encontro-reviews", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.reviews.push(query);
      return response(200).json({ data: reviews(query) });
    }),
    encontroHttp.post("/offsets/encontro-reviews/checks", async ({ request }) => {
      record.checks.push(await request.json());
      if (check) return HttpResponse.json(failureBody(check), { status: check.status });
      return new HttpResponse(null, { status: 201 });
    }),
    encontroHttp.get("/offsets/encontro-authors", ({ response }) => response(200).json({ data: authors })),
  );
  server.use(
    rawHttp.post(`${API_URL}/documents`, async ({ request }) => {
      record.documents += 1;
      record.documentBodies.push(await request.text());
      if (documents !== "ok") return HttpResponse.json(failureBody(documents), { status: documents.status });
      return HttpResponse.json({ data: { id: "doc-1" } }, { status: 201 });
    }),
  );
  return record;
}
