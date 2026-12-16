import type {
  AccountPeriodClose,
  CloseAccountBody,
  CloseSettingsAccount,
  CloseSettingsBody,
  MonthDetail,
  MonthSummary,
  Reconciliation,
  ReopenedMonths,
  StatementUploadResult,
} from "./types";

type Json<T> = { content: { "application/json": T } };
type Reply<T> = { headers: { [name: string]: unknown }; content: { "application/json": T } };

type Params<TPath, TQuery> = [TPath] extends [never]
  ? { query: TQuery; header?: never; path?: never; cookie?: never }
  : { query?: never; header?: never; path: TPath; cookie?: never };

type Body<T> = [T] extends [never] ? { requestBody?: never } : { requestBody: T };

type Operation<TPath, TQuery, TBody, TResponses> = Body<TBody> & {
  parameters: Params<TPath, TQuery>;
  responses: TResponses;
};

type Data<T> = { data: T };
type AccountMonth = { id: string; month: string };
type MonthPath = { month: string };
type Reason = Json<{ reason: string }>;

export type PeriodClosePaths = {
  "/accounts/{id}/statements/{month}": {
    post: Operation<
      AccountMonth,
      never,
      { content: { "multipart/form-data": { file: string } } },
      { 200: Reply<StatementUploadResult>; 201: Reply<StatementUploadResult> }
    >;
  };
  "/accounts/{id}/statements/{month}/balance": {
    put: Operation<AccountMonth, never, Json<{ balance_cents: number }>, { 200: Reply<Data<Reconciliation>> }>;
  };
  "/accounts/{id}/reconciliations/{month}": {
    get: Operation<AccountMonth, never, never, { 200: Reply<Data<Reconciliation>> }>;
  };
  "/accounts/{id}/reconciliations/{month}/matches": {
    post: Operation<
      AccountMonth,
      never,
      Json<{ line_ids: string[]; transaction_ids: string[] }>,
      { 201: Reply<Data<Reconciliation>> }
    >;
  };
  "/accounts/{id}/reconciliations/{month}/matches/{match_id}": {
    delete: Operation<AccountMonth & { match_id: string }, never, never, { 200: Reply<Data<Reconciliation>> }>;
  };
  "/accounts/{id}/close-settings": {
    patch: Operation<{ id: string }, never, Json<CloseSettingsBody>, { 200: Reply<Data<CloseSettingsAccount>> }>;
  };
  "/accounts/{id}": {
    get: Operation<{ id: string }, never, never, { 200: Reply<Data<CloseSettingsAccount>> }>;
  };
  "/accounts/{id}/period-closes": {
    post: Operation<{ id: string }, never, Json<CloseAccountBody>, { 201: Reply<Data<AccountPeriodClose>> }>;
  };
  "/accounts/{id}/period-closes/{month}/reopen": {
    post: Operation<AccountMonth, never, Reason, { 200: Reply<Data<ReopenedMonths>> }>;
  };
  "/period-closes/months": {
    get: Operation<never, { year: number }, never, { 200: Reply<Data<MonthSummary[]>> }>;
  };
  "/period-closes/months/{month}": {
    get: Operation<MonthPath, never, never, { 200: Reply<Data<MonthDetail>> }>;
  };
  "/period-closes/months/{month}/close": {
    post: Operation<MonthPath, never, never, { 200: Reply<Data<MonthDetail>> }>;
  };
  "/period-closes/months/{month}/reopen": {
    post: Operation<MonthPath, never, Reason, { 200: Reply<Data<MonthDetail>> }>;
  };
};
