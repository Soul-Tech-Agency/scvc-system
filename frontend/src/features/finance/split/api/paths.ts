import type {
  AllocationSuggestion,
  FixPurchaseBody,
  LinkPurchaseBody,
  PurchaseSplitBody,
  PurchaseSplitView,
  PurchaseTicketOption,
  PurchaseTicketParams,
  SetAllocationsBody,
  SplitPurchase,
  SplitSale,
} from "./types";

type Json<T> = { content: { "application/json": T } };

type ApiErrorBody = { error: { code: string; message: string; field?: string | null } };
type Failures = Record<400 | 401 | 403 | 404 | 409 | 422 | 500, Json<ApiErrorBody>>;

type Op<Q = never, P = never, B = never, R = never> = {
  parameters: { query?: Q; header?: never; path?: P; cookie?: never };
  requestBody?: [B] extends [never] ? never : Json<B>;
  responses: R & Failures;
};

type Data<T> = { 200: Json<{ data: T }> };

export interface SplitPaths {
  "/sales/{id}/allocation-suggestion": { get: Op<never, { id: string }, never, Data<AllocationSuggestion>> };
  "/sales/{id}/allocations": { put: Op<never, { id: string }, SetAllocationsBody, Data<SplitSale>> };
  "/purchase-splits": {
    get: Op<PurchaseTicketParams, never, never, Data<PurchaseTicketOption[]>>;
    post: Op<never, never, PurchaseSplitBody, { 201: Json<{ data: PurchaseSplitView }> }>;
  };
  "/purchase-splits/{ticket_id}": { get: Op<never, { ticket_id: string }, never, Data<PurchaseSplitView>> };
  "/purchases/{id}/fixation": { post: Op<never, { id: string }, FixPurchaseBody, Data<SplitPurchase>> };
  "/purchases/{id}": { patch: Op<never, { id: string }, LinkPurchaseBody, Data<SplitPurchase>> };
}
