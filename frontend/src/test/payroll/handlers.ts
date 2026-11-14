import type {
  ChargeProfileData,
  ChargeRatesBody,
  CreateChargeProfileBody,
  ErrorBody,
  RegisterRubricBody,
  RubricData,
  RunListMeta,
  RunSummaryData,
  UpdateRubricBody,
} from "@/features/payroll/api/types";

import { server } from "../msw/server";
import { payrollHttp } from "./http";

export function anError(code: string, message: string, field: string | null = null): ErrorBody {
  return { error: { code, message, field } };
}

export type Failure = { status: 400 | 403 | 404 | 409 | 422 | 500; body: ErrorBody };

export type ChargeProfileServer = {
  created: CreateChargeProfileBody[];
  superseded: { id: string; body: ChargeRatesBody }[];
  confirmed: string[];
};

export function serveChargeProfiles(
  initial: ChargeProfileData[],
  { listFailure, writeFailure }: { listFailure?: Failure; writeFailure?: Failure } = {},
): ChargeProfileServer {
  let rows = [...initial];
  const record: ChargeProfileServer = { created: [], superseded: [], confirmed: [] };
  server.use(
    payrollHttp.get("/payroll/charge-profiles", ({ response }) =>
      listFailure
        ? response("default").json(listFailure.body, { status: listFailure.status })
        : response(200).json({ data: rows }),
    ),
    payrollHttp.post("/payroll/charge-profiles", async ({ request, response }) => {
      const body = await request.json();
      record.created.push(body);
      if (writeFailure) return response("default").json(writeFailure.body, { status: writeFailure.status });
      const created: ChargeProfileData = {
        ...body,
        id: `created-${record.created.length}`,
        valid_to: null,
        rat_adjusted: Math.floor((body.rat_rate * body.fap_factor) / 10_000),
        third_parties_total: body.third_parties.reduce((sum, line) => sum + line.rate, 0),
        confirmed: false,
        confirmed_at: null,
        superseded: false,
        created_at: "2026-11-14T12:00:00Z",
      };
      rows = [...rows, created];
      return response(201).json({ data: created });
    }),
    payrollHttp.patch("/payroll/charge-profiles/{id}", async ({ params, request, response }) => {
      const body = await request.json();
      record.superseded.push({ id: params.id, body });
      if (writeFailure) return response("default").json(writeFailure.body, { status: writeFailure.status });
      const old = rows.find((row) => row.id === params.id);
      if (!old) return response("default").json(anError("not_found", "Registro não encontrado."), { status: 404 });
      const replacement: ChargeProfileData = {
        ...old,
        ...body,
        id: `${old.id}-v2`,
        rat_adjusted: Math.floor((body.rat_rate * body.fap_factor) / 10_000),
        third_parties_total: body.third_parties.reduce((sum, line) => sum + line.rate, 0),
      };
      rows = [...rows.map((row) => (row.id === old.id ? { ...row, superseded: true } : row)), replacement];
      return response(200).json({ data: replacement });
    }),
    payrollHttp.post("/payroll/charge-profiles/{id}/confirm", ({ params, response }) => {
      record.confirmed.push(params.id);
      if (writeFailure) return response("default").json(writeFailure.body, { status: writeFailure.status });
      const row = rows.find((each) => each.id === params.id);
      if (!row) return response("default").json(anError("not_found", "Registro não encontrado."), { status: 404 });
      const confirmed = { ...row, confirmed: true, confirmed_at: "2026-11-14T12:00:00Z" };
      rows = rows.map((each) => (each.id === row.id ? confirmed : each));
      return response(200).json({ data: confirmed });
    }),
  );
  return record;
}

export type RubricServer = {
  queries: URLSearchParams[];
  registered: RegisterRubricBody[];
  updated: { id: string; body: UpdateRubricBody }[];
  toggled: { id: string; active: boolean; version: number }[];
};

export function serveRubrics(
  initial: RubricData[],
  { listFailure, writeFailure }: { listFailure?: Failure; writeFailure?: Failure } = {},
): RubricServer {
  let rows = [...initial];
  const record: RubricServer = { queries: [], registered: [], updated: [], toggled: [] };
  const toggle = (active: boolean) =>
    async ({ params, request }: { params: { id: string }; request: Request }) => {
      const body = (await request.json()) as { version: number };
      record.toggled.push({ id: params.id, active, version: body.version });
      return body;
    };
  server.use(
    payrollHttp.get("/payroll/rubrics", ({ request, response }) => {
      record.queries.push(new URL(request.url).searchParams);
      return listFailure
        ? response("default").json(listFailure.body, { status: listFailure.status })
        : response(200).json({ data: rows });
    }),
    payrollHttp.post("/payroll/rubrics", async ({ request, response }) => {
      const body = await request.json();
      record.registered.push(body);
      if (writeFailure) return response("default").json(writeFailure.body, { status: writeFailure.status });
      const created: RubricData = {
        ...body,
        id: `rubric-${record.registered.length}`,
        in_provision_average: body.in_provision_average ?? false,
        active: true,
        usage_count: 0,
        version: 1,
        created_at: "2026-11-14T12:00:00Z",
      };
      rows = [...rows, created];
      return response(201).json({ data: created });
    }),
    payrollHttp.patch("/payroll/rubrics/{id}", async ({ params, request, response }) => {
      const body = await request.json();
      record.updated.push({ id: params.id, body });
      if (writeFailure) return response("default").json(writeFailure.body, { status: writeFailure.status });
      const old = rows.find((row) => row.id === params.id);
      if (!old) return response("default").json(anError("not_found", "Registro não encontrado."), { status: 404 });
      const saved: RubricData = {
        ...old,
        description: body.description,
        nature: body.nature,
        in_inss_base: body.in_inss_base,
        in_fgts_base: body.in_fgts_base,
        in_irrf_base: body.in_irrf_base,
        management_category: body.management_category,
        in_provision_average: body.in_provision_average ?? old.in_provision_average,
        version: old.version + 1,
      };
      rows = rows.map((row) => (row.id === old.id ? saved : row));
      return response(200).json({ data: saved });
    }),
    payrollHttp.post("/payroll/rubrics/{id}/deactivate", async ({ params, request, response }) => {
      await toggle(false)({ params, request });
      if (writeFailure) return response("default").json(writeFailure.body, { status: writeFailure.status });
      const old = rows.find((row) => row.id === params.id);
      if (!old) return response("default").json(anError("not_found", "Registro não encontrado."), { status: 404 });
      const saved = { ...old, active: false, version: old.version + 1 };
      rows = rows.map((row) => (row.id === old.id ? saved : row));
      return response(200).json({ data: saved });
    }),
    payrollHttp.post("/payroll/rubrics/{id}/reactivate", async ({ params, request, response }) => {
      await toggle(true)({ params, request });
      if (writeFailure) return response("default").json(writeFailure.body, { status: writeFailure.status });
      const old = rows.find((row) => row.id === params.id);
      if (!old) return response("default").json(anError("not_found", "Registro não encontrado."), { status: 404 });
      const saved = { ...old, active: true, version: old.version + 1 };
      rows = rows.map((row) => (row.id === old.id ? saved : row));
      return response(200).json({ data: saved });
    }),
  );
  return record;
}

export function serveRuns(
  rows: RunSummaryData[],
  { meta = {}, failure }: { meta?: Partial<RunListMeta>; failure?: Failure } = {},
): { queries: URLSearchParams[] } {
  const record = { queries: [] as URLSearchParams[] };
  server.use(
    payrollHttp.get("/payroll/runs", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      if (failure) return response("default").json(failure.body, { status: failure.status });
      const type = query.get("run_type");
      const data = type ? rows.filter((row) => row.run_type === type) : rows;
      return response(200).json({
        data,
        meta: {
          page: Number(query.get("page") ?? 1),
          per_page: Number(query.get("per_page") ?? 20),
          total: data.length,
          missing_competences: [],
          counts: { total: data.length, void: 0, differs: 0 },
          ...meta,
        },
      });
    }),
  );
  return record;
}
