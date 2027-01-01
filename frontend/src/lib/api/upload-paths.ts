import type { components } from "./schema";

type ErrorBody = components["schemas"]["ErrorBody"];
export type LiveUploads = components["schemas"]["LiveUploadListBody"];

type JsonContent<T> = { headers: { [name: string]: unknown }; content: { "application/json": T } };
type JsonError = JsonContent<ErrorBody>;
type NoContent = { headers: { [name: string]: unknown }; content?: never };
type CompanyHeader = { "X-Company-Id": string };

export type StagedDocumentLink = { target: "title" | "settlement" | "card_bill_payment"; id: string };

export type StagedDocumentType =
  | "nota_fiscal"
  | "boleto"
  | "cupom"
  | "contrato"
  | "pedido"
  | "comprovante"
  | "recibo"
  | "outro";

export type UploadTargets = {
  finance_document: { links: StagedDocumentLink[]; type: StagedDocumentType };
  finance_document_replace: { document_id: string };
  finance_contract_attachment: { contract_id: string };
  finance_partner_contract_attachment: { partner_contract_id: string };
  finance_service_contract_attachment: { service_contract_id: string };
  payroll_run_document: { run_id: string };
  tasks_task_file: { task_id: string };
  tasks_observation_attachment: { observation_id: string };
  procurement_quote_file: { request_id: string; quote_id: string };
};

export type UploadPurpose = keyof UploadTargets;

export type StagedTarget = {
  [Purpose in UploadPurpose]: { purpose: Purpose; target: UploadTargets[Purpose] };
}[UploadPurpose];

export type UploadOpenInput = StagedTarget & { size_bytes: number; sha256: string };

export type UploadSessionState =
  | "open"
  | "complete"
  | "claimed"
  | "settled"
  | "expired"
  | "canceled"
  | "failed";

export type UploadSession = {
  id: string;
  purpose: UploadPurpose;
  size_bytes: number;
  part_size: number;
  parts_total: number;
  received: number[];
  state: UploadSessionState;
  expires_at: string;
};

export type UploadPartResult = {
  received: number[];
  state: "open" | "complete" | "claimed";
  expires_at: string;
};

type Unused<Methods extends string> = { [Method in Methods]?: never };

export type UploadPaths = {
  "/uploads": Unused<"put" | "delete" | "options" | "head" | "patch" | "trace"> & {
    get: {
      parameters: { query?: never; header: CompanyHeader; path?: never; cookie?: never };
      requestBody?: never;
      responses: { 200: JsonContent<LiveUploads>; 401: JsonError; 403: JsonError };
    };
    post: {
      parameters: { query?: never; header: CompanyHeader; path?: never; cookie?: never };
      requestBody: { content: { "application/json": UploadOpenInput } };
      responses: {
        200: JsonContent<{ data: UploadSession }>;
        201: JsonContent<{ data: UploadSession }>;
        401: JsonError;
        403: JsonError;
        404: JsonError;
        422: JsonError;
        429: JsonError;
      };
    };
  };
  "/uploads/{id}": Unused<"put" | "post" | "options" | "head" | "patch" | "trace"> & {
    get: {
      parameters: { query?: never; header: CompanyHeader; path: { id: string }; cookie?: never };
      requestBody?: never;
      responses: { 200: JsonContent<{ data: UploadSession }>; 401: JsonError; 403: JsonError; 404: JsonError };
    };
    delete: {
      parameters: { query?: never; header: CompanyHeader; path: { id: string }; cookie?: never };
      requestBody?: never;
      responses: { 204: NoContent; 401: JsonError; 403: JsonError; 404: JsonError; 409: JsonError };
    };
  };
  "/uploads/{id}/parts/{n}": Unused<"get" | "post" | "delete" | "options" | "head" | "patch" | "trace"> & {
    put: {
      parameters: {
        query?: never;
        header: CompanyHeader & { "Part-Sha256": string };
        path: { id: string; n: number };
        cookie?: never;
      };
      requestBody: { content: { "application/octet-stream": ArrayBuffer } };
      responses: {
        200: JsonContent<{ data: UploadPartResult }>;
        401: JsonError;
        403: JsonError;
        404: JsonError;
        409: JsonError;
        410: JsonError;
        422: JsonError;
        503: JsonError;
      };
    };
  };
};
