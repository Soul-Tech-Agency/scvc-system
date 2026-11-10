import type { components } from "@/lib/api/schema";

/**
 * Entry-correction contract (ADR 0022), now carried by the generated `schema.ts`:
 * `GET /accounts/{id}`, `GET|PATCH /transactions/{id}` and `PATCH /settlements/{id}`
 * go through the shared `api` client / `http` MSW helper. These aliases keep the
 * names the correction screens were built with; nothing here is hand-typed.
 */
export type VersionedTransaction = components["schemas"]["TransactionData"];
export type AccountDetailData = components["schemas"]["AccountDetailData"];
export type UpdateTransactionBody = components["schemas"]["UpdateTransactionBody"];
export type UpdateSettlementBody = components["schemas"]["UpdateSettlementBody"];
