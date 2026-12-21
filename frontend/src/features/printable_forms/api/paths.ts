import type {
  ContractPick,
  DocumentBuilderPreview,
  DocumentCatalog,
  DocumentDefinition,
  DocumentIssuePreview,
  IssueBody,
  IssuePreviewBody,
  IssuedForm,
  IssuedFormRow,
  IssuedListQuery,
  Page,
  Template,
  TemplateKind,
  TemplateLimits,
  TemplateListQuery,
  TemplateSummary,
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

type FileOperation<TPath> = Body<never> & {
  parameters: Params<TPath, never>;
  responses: { 200: { headers: { [name: string]: unknown }; content: { "application/pdf": string } } };
};

export type Wrapped<T> = T | { data: T };
export type PageBody<T> = Page<T> | { data: T[]; meta: { total: number; page: number; per_page: number } };

type IdPath = { id: string };

export type FormsPaths = {
  "/printable-forms/limits": { get: Operation<never, never, never, Wrapped<TemplateLimits>> };
  "/printable-forms/document-catalog": { get: Operation<never, never, never, Wrapped<DocumentCatalog>> };
  "/printable-forms/templates": {
    get: Operation<never, TemplateListQuery, never, PageBody<TemplateSummary>>;
    post: Operation<never, never, Json<{ name: string; kind: TemplateKind }>, Wrapped<Template>>;
  };
  "/printable-forms/templates/document-preview": {
    post: Operation<never, never, Json<{ definition: DocumentDefinition }>, Wrapped<DocumentBuilderPreview>>;
  };
  "/printable-forms/templates/{id}/issue-preview": {
    post: Operation<IdPath, never, Json<IssuePreviewBody>, Wrapped<DocumentIssuePreview>>;
  };
  "/printable-forms/templates/{id}/contracts": {
    get: Operation<IdPath, { search?: string; page?: number }, never, PageBody<ContractPick>>;
  };
  "/printable-forms/templates/{id}": {
    get: Operation<IdPath, never, never, Wrapped<Template>>;
    patch: Operation<IdPath, never, Json<{ name: string }>, Wrapped<Template>>;
    delete: Operation<IdPath, never, never, unknown>;
  };
  "/printable-forms/templates/{id}/draft": {
    put: Operation<IdPath, never, Json<{ definition: DocumentDefinition; row_version: number }>, Wrapped<Template>>;
    post: Operation<IdPath, never, never, Wrapped<Template>>;
    delete: Operation<IdPath, never, never, unknown>;
  };
  "/printable-forms/templates/{id}/publish": {
    post: Operation<IdPath, never, Json<{ row_version: number }>, Wrapped<Template>>;
  };
  "/printable-forms/templates/{id}/archive": { post: Operation<IdPath, never, never, unknown> };
  "/printable-forms/templates/{id}/reactivate": { post: Operation<IdPath, never, never, unknown> };
  "/printable-forms/templates/{id}/copy": {
    post: Operation<IdPath, never, Json<{ name: string | null }>, Wrapped<Template>>;
  };
  "/printable-forms/issued": {
    get: Operation<never, IssuedListQuery, never, PageBody<IssuedFormRow>>;
    post: Operation<never, never, Json<IssueBody>, Wrapped<IssuedForm>>;
  };
  "/printable-forms/issued/{id}": { get: Operation<IdPath, never, never, Wrapped<IssuedForm>> };
  "/printable-forms/issued/{id}/pdf": { get: FileOperation<IdPath> };
};
