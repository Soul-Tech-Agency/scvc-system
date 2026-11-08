import type {
  EligibleSeller,
  Linkable,
  PartnerContract,
  PartnerContractAttachment,
  PartnerContractList,
  PartnerContractListParams,
  RegisterPartnerContractBody,
  SellerBalance,
  SellerBalanceParams,
  SellerOption,
  UpdatePartnerContractBody,
} from "./types";

type Json<T> = { content: { "application/json": T } };
type Blobbed = { content: { "application/octet-stream": Blob } };
type NoContent = { content?: never };

type ApiErrorBody = { error: { code: string; message: string; field?: string | null } };
type Failures = Record<400 | 401 | 403 | 404 | 409 | 422 | 500, Json<ApiErrorBody>>;

type Op<Q = never, P = never, B = never, R = never> = {
  parameters: { query?: Q; header?: never; path?: P; cookie?: never };
  requestBody?: [B] extends [never] ? never : Json<B>;
  responses: R & Failures;
};

type IdPath = { id: string };
type AttachmentPath = { id: string; attachment_id: string };
type Data<T> = { 200: Json<{ data: T }> };

/** Hand-written `paths` for the partner contract routes (ADR 0019 API sketch). */
export interface PartnerPaths {
  "/partner-contracts": {
    get: Op<PartnerContractListParams, never, never, { 200: Json<PartnerContractList> }>;
    post: Op<never, never, RegisterPartnerContractBody, { 201: Json<{ data: PartnerContract }> }>;
  };
  "/partner-contracts/next-number": { get: Op<never, never, never, Data<{ number: string }>> };
  "/partner-contracts/sellers": { get: Op<never, never, never, Data<SellerOption[]>> };
  "/partner-contracts/eligible-sellers": { get: Op<never, never, never, Data<EligibleSeller[]>> };
  "/partner-contracts/seller-balance": { get: Op<SellerBalanceParams, never, never, Data<SellerBalance | null>> };
  "/partner-contracts/linkable": {
    get: Op<{ withdrawal_id?: string; ticket_id?: string }, never, never, Data<Linkable>>;
  };
  "/partner-contracts/{id}": {
    get: Op<never, IdPath, never, Data<PartnerContract>>;
    patch: Op<never, IdPath, UpdatePartnerContractBody, Data<PartnerContract>>;
    delete: Op<{ version: number }, IdPath, never, { 204: NoContent }>;
  };
  "/partner-contracts/{id}/close": { post: Op<never, IdPath, { version: number }, Data<PartnerContract>> };
  "/partner-contracts/{id}/reopen": { post: Op<never, IdPath, { version: number }, Data<PartnerContract>> };
  "/partner-contracts/{id}/attachments/{attachment_id}": {
    get: Op<never, AttachmentPath, never, { 200: Blobbed }>;
    patch: Op<never, AttachmentPath, { withdrawal_id: string | null }, Data<PartnerContractAttachment>>;
    delete: Op<never, AttachmentPath, never, { 204: NoContent }>;
  };
  "/partner-contracts/{id}/attachments/{attachment_id}/preview": {
    get: Op<never, AttachmentPath, never, { 200: Blobbed }>;
  };
  "/withdrawals/{id}/partner-contract": {
    put: Op<never, IdPath, { partner_contract_id: string; current_partner_contract_id: string | null }, Data<unknown>>;
    delete: Op<{ partner_contract_id: string }, IdPath, never, Data<unknown>>;
  };
}
