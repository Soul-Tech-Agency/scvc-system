import type { MonthDetail } from "./types";

type Json<T> = { content: { "application/json": T } };
type Reply<T> = { headers: { [name: string]: unknown }; content: { "application/json": T } };

type Params<TPath> = { query?: never; header?: never; path: TPath; cookie?: never };

type Body<T> = [T] extends [never] ? { requestBody?: never } : { requestBody: T };

type Operation<TPath, TBody, TResponses> = Body<TBody> & {
  parameters: Params<TPath>;
  responses: TResponses;
};

type Data<T> = { data: T };
type MonthPath = { month: string };
type Reason = Json<{ reason: string }>;

export type PeriodClosePaths = {
  "/period-closes/months/{month}/close": {
    post: Operation<MonthPath, never, { 200: Reply<Data<MonthDetail>> }>;
  };
  "/period-closes/months/{month}/reopen": {
    post: Operation<MonthPath, Reason, { 200: Reply<Data<MonthDetail>> }>;
  };
};
