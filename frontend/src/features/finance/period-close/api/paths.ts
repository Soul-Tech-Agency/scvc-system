import type { MonthDetail, MonthSummary } from "./types";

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
type MonthPath = { month: string };
type Reason = Json<{ reason: string }>;

export type PeriodClosePaths = {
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
