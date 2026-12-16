import type { TitleDetail } from "./titles";

type Json<T> = { content: { "application/json": T } };

type ApiErrorBody = { error: { code: string; message: string; field?: string | null } };
type Failures = Record<400 | 401 | 403 | 404 | 409 | 422 | 500, Json<ApiErrorBody>>;

type Op<P, B, R> = {
  parameters: P;
  requestBody: Json<B>;
  responses: R & Failures;
};

type Get<P, R> = {
  parameters: P;
  requestBody?: never;
  responses: R & Failures;
};

type NoParams = { query?: never; header?: never; path?: never; cookie?: never };
type IdParams = { query?: never; header?: never; path: { id: string }; cookie?: never };

export type EncontroSideKind = "payable" | "receivable";

export type EncontroSideRef = { title_id: string; installment_number: number; version: number };

export type EncontroCreate = {
  purpose: "encontro";
  payable: EncontroSideRef;
  receivable: EncontroSideRef;
  amount: number;
  settled_on: string;
  reason: string;
};

export type EncontroSide = {
  title_id: string;
  kind: EncontroSideKind;
  description: string;
  installment_number: number;
  settlement_id?: string;
};

export type EncontroReversed = { by_name: string | null; at: string; reason: string } | null;

export type Encontro = {
  id: string;
  purpose: "encontro";
  amount: number;
  settled_on: string;
  reason: string;
  partner_id?: string;
  partner_name?: string | null;
  payable: EncontroSide;
  receivable: EncontroSide;
  created_by_name: string | null;
  created_at: string;
  reversed: EncontroReversed;
};

export type PayableAuthorKind = "user" | "system" | "integration";

export type EncontroListItem = Encontro & {
  created_by: string;
  payable_created_by: string | null;
  payable_created_by_kind: PayableAuthorKind | null;
  payable_created_by_name: string | null;
  payable_created_at: string;
};

export type PayableAuthorFilter = "same" | "different" | "unknown" | "system" | "integration";
export type EncontroStatusFilter = "live" | "reversed" | "all";

export type EncontroListParams = {
  purpose: "encontro";
  from?: string;
  to?: string;
  partner_id?: string;
  created_by?: string;
  payable_created_by?: string;
  payable_author?: PayableAuthorFilter;
  status?: EncontroStatusFilter;
  page?: number;
  per_page?: number;
};

export type EncontroListPage = {
  data: EncontroListItem[];
  meta: { page: number; per_page: number; total: number };
};

export type OwnerReason = "own" | "unknown" | "integration";

export type EncontroCandidate = {
  title_id: string;
  kind: EncontroSideKind;
  description: string;
  origin: string;
  installment_number: number;
  issued_on: string;
  due_on: string;
  open_amount: number;
  version: number;
  requires_owner: boolean;
  owner_reason: OwnerReason | null;
};

export type ReviewOperationKind = "purchase" | "sale" | "withdrawal" | "input_purchase";
export type ReviewStatusFilter = "pending" | "checked" | "all";

export type EncontroReviewItem = {
  checked: { by_name: string | null; at: string } | null;
  operation: { kind: ReviewOperationKind; id: string; date: string };
  title: EncontroSide;
  encontro: { id: string; settled_on: string; amount: number; reason: string };
};

export type EncontroAuthor = { id: string; name: string };

export type ReviewCheckBody = { offset_id: string; operation_kind: ReviewOperationKind; operation_id: string };

export type ReverseEncontroBody = { reason: string; title_id: string; version: number };

export type SettlementEncontroOffset = {
  id: string;
  purpose?: string;
  contract_id?: string | null;
  sale_id?: string | null;
  reason?: string | null;
  counterpart?: EncontroSide | null;
  reversed?: EncontroReversed;
  partner_purged?: boolean;
};

export type TitleEncontroFields = {
  can_encontro?: boolean;
  can_reverse_encontro?: boolean;
  issued_on?: string;
};

export interface EncontroPaths {
  "/offsets": {
    post: Op<NoParams, EncontroCreate, { 201: Json<{ data: Encontro }> }>;
    get: Get<{ query: EncontroListParams; header?: never; path?: never; cookie?: never }, { 200: Json<EncontroListPage> }>;
  };
  "/offsets/export.csv": {
    get: Get<
      { query: Omit<EncontroListParams, "page" | "per_page">; header?: never; path?: never; cookie?: never },
      { 200: { content: { "text/csv": string } } }
    >;
  };
  "/offsets/{id}/reverse": {
    post: Op<IdParams, ReverseEncontroBody, { 200: Json<{ data: TitleDetail }> }>;
  };
  "/offsets/encontro-reviews": {
    get: Get<
      { query?: { status?: ReviewStatusFilter }; header?: never; path?: never; cookie?: never },
      { 200: Json<{ data: EncontroReviewItem[] }> }
    >;
  };
  "/offsets/encontro-reviews/checks": {
    post: Op<NoParams, ReviewCheckBody, { 201: { content?: never } }>;
  };
  "/offsets/encontro-authors": {
    get: Get<NoParams, { 200: Json<{ data: EncontroAuthor[] }> }>;
  };
  "/titles/{id}/encontro-candidates": {
    get: Get<IdParams, { 200: Json<{ data: EncontroCandidate[] }> }>;
  };
}
