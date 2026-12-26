import type {
  DocumentTarget,
  DuplicateCheck,
  FinanceDocument,
  PreviousVersion,
  TitleDocuments,
  UnlinkResult,
} from "./types";

type Json<T> = { content: { "application/json": T } };

type Params<TPath, TQuery> = [TPath] extends [never]
  ? { query?: TQuery; header?: never; path?: never; cookie?: never }
  : { query?: TQuery; header?: never; path: TPath; cookie?: never };

type Body<T> = [T] extends [never] ? { requestBody?: never } : { requestBody: T };

type Operation<TPath, TQuery, TBody, TResponse> = Body<TBody> & {
  parameters: Params<TPath, TQuery>;
  responses: { 200: { headers: { [name: string]: unknown }; content: { "application/json": TResponse } } };
};

type NoQuery = never;
type IdPath = { id: string };
type Data<T> = { data: T };
type FileBytes = { "application/octet-stream": string };

type FileOperation<TPath> = Body<never> & {
  parameters: Params<TPath, NoQuery>;
  responses: { 200: { headers: { [name: string]: unknown }; content: FileBytes } };
};

export type DocumentPaths = {
  "/titles/{id}/documents": {
    get: Operation<IdPath, never, never, Data<TitleDocuments>>;
  };
  "/documents": {
    get: Operation<never, { card_bill_payment_id: string; per_page: number }, never, Data<FinanceDocument[]>>;
  };
  "/documents/duplicates": {
    get: Operation<never, { sha256?: string; access_key?: string; transaction_id?: string }, never, DuplicateCheck>;
  };
  "/documents/{id}": {
    patch: Operation<IdPath, never, Json<Record<string, string | number | null>>, Data<FinanceDocument>>;
  };
  "/documents/{id}/links": {
    post: Operation<IdPath, never, Json<{ links: DocumentTarget[] }>, Data<FinanceDocument>>;
  };
  "/documents/{id}/links/{link_id}": {
    delete: Operation<{ id: string; link_id: string }, never, never, Data<UnlinkResult>>;
  };
  "/documents/{id}/file": {
    get: FileOperation<IdPath>;
  };
  "/documents/{id}/preview": {
    get: FileOperation<IdPath>;
  };
  "/documents/{id}/versions": {
    get: Operation<IdPath, never, never, Data<PreviousVersion[]>>;
  };
  "/documents/{id}/versions/{number}/file": {
    get: FileOperation<{ id: string; number: number }>;
  };
};
