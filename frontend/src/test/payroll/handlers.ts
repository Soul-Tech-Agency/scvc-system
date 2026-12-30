import type {
  ChargeProfileData,
  ChargesData,
  ChargeRatesBody,
  CreateChargeProfileBody,
  ErrorBody,
  GuidePayableData,
  RecordGuideBody,
  RegisterRevenueCodeBody,
  RegisterRubricBody,
  RevenueCodeData,
  UpdateGuideBody,
  RubricData,
  CommitImportBody,
  CorrectRunBody,
  DiffBody,
  DraftEmployeeData,
  RunDocumentData,
  VersionSummaryData,
  RecordRunBody,
  RunData,
  ProblemData,
  ReverseRunBody,
  ValidatedImportBody,
  RunListMeta,
  RunSummaryData,
  UpdateRubricBody,
} from "@/features/payroll/api/types";

import { HttpResponse, http as rawHttp } from "msw";

import { parseMultipart } from "../finance-documents/factories";
import { API_URL } from "../msw/http";
import { server } from "../msw/server";
import { aRunData } from "./factories";
import { payrollHttp } from "./http";

export function anError(code: string, message: string, field: string | null = null): ErrorBody {
  return { error: { code, message, field } };
}

export type Failure = { status: 400 | 403 | 404 | 409 | 422 | 500; body: ErrorBody };

export type ChargeProfileServer = {
  reads: number;
  created: CreateChargeProfileBody[];
  superseded: { id: string; body: ChargeRatesBody }[];
  confirmed: string[];
};

export function serveChargeProfiles(
  initial: ChargeProfileData[],
  {
    listFailure,
    writeFailure,
    supersededByOther = false,
    supersededBeforeConfirm = false,
  }: { listFailure?: Failure; writeFailure?: Failure; supersededByOther?: boolean; supersededBeforeConfirm?: boolean } = {},
): ChargeProfileServer {
  let rows = [...initial];
  let pendingConflict = supersededByOther;
  let pendingSupersede = supersededBeforeConfirm;
  const record: ChargeProfileServer = { reads: 0, created: [], superseded: [], confirmed: [] };
  server.use(
    payrollHttp.get("/payroll/charge-profiles", ({ response }) => {
      record.reads += 1;
      return listFailure
        ? response.untyped(HttpResponse.json(listFailure.body, { status: listFailure.status }))
        : response(200).json({ data: rows });
    }),
    payrollHttp.post("/payroll/charge-profiles", async ({ request, response }) => {
      const body = await request.json();
      record.created.push(body);
      if (writeFailure) return response.untyped(HttpResponse.json(writeFailure.body, { status: writeFailure.status }));
      const created = {
        ...body,
        id: `created-${record.created.length}`,
        valid_to: null,
        rat_adjusted: Math.floor((body.rat_rate * body.fap_factor) / 10_000),
        third_parties_total: body.third_parties.reduce((sum, line) => sum + line.rate, 0),
        confirmed: false,
        confirmed_at: null,
        superseded: false,
        created_at: "2026-11-14T12:00:00Z",
      } as ChargeProfileData;
      rows = [...rows, created];
      return response(201).json({ data: created });
    }),
    payrollHttp.patch("/payroll/charge-profiles/{id}", async ({ params, request, response }) => {
      const body = await request.json();
      record.superseded.push({ id: params.id, body });
      if (writeFailure) return response.untyped(HttpResponse.json(writeFailure.body, { status: writeFailure.status }));
      if (pendingConflict) {
        pendingConflict = false;
        const current = rows.find((row) => row.id === params.id);
        if (current) {
          rows = [
            ...rows.map((row) => (row.id === current.id ? { ...row, superseded: true } : row)),
            { ...current, id: `${current.id}-other`, rat_rate: 300, rat_adjusted: 300 },
          ];
        }
        return response.untyped(HttpResponse.json(CONFLICT, { status: 409 }));
      }
      const old = rows.find((row) => row.id === params.id);
      if (!old) return response.untyped(HttpResponse.json(anError("not_found", "Registro não encontrado."), { status: 404 }));
      const replacement = {
        ...old,
        ...body,
        id: `${old.id}-v2`,
        rat_adjusted: Math.floor((body.rat_rate * body.fap_factor) / 10_000),
        third_parties_total: body.third_parties.reduce((sum, line) => sum + line.rate, 0),
      } as ChargeProfileData;
      rows = [...rows.map((row) => (row.id === old.id ? { ...row, superseded: true } : row)), replacement];
      return response(200).json({ data: replacement });
    }),
    payrollHttp.post("/payroll/charge-profiles/{id}/confirm", ({ params, response }) => {
      record.confirmed.push(params.id);
      if (writeFailure) return response.untyped(HttpResponse.json(writeFailure.body, { status: writeFailure.status }));
      if (pendingSupersede) {
        pendingSupersede = false;
        const current = rows.find((each) => each.id === params.id);
        if (current) {
          rows = [
            ...rows.map((each) => (each.id === current.id ? { ...each, superseded: true } : each)),
            { ...current, id: `${current.id}-other`, fpas: "605" },
          ];
        }
        return response.untyped(
          HttpResponse.json(anError("profile_superseded", "Esta vigência foi alterada por outra pessoa. Atualize para ver a versão mais recente."), { status: 422 }),
        );
      }
      if (rows.find((each) => each.id === params.id)?.superseded) {
        return response.untyped(HttpResponse.json(anError("profile_superseded", "Esta vigência foi substituída."), { status: 422 }));
      }
      const row = rows.find((each) => each.id === params.id);
      if (!row) return response.untyped(HttpResponse.json(anError("not_found", "Registro não encontrado."), { status: 404 }));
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

const CONFLICT = anError("conflict", "Este registro foi alterado por outra pessoa. Atualize para ver a versão mais recente.");

export function serveRubrics(
  initial: RubricData[],
  {
    listFailure,
    writeFailure,
    conflictOnce = false,
  }: { listFailure?: Failure; writeFailure?: Failure; conflictOnce?: boolean } = {},
): RubricServer {
  let rows = [...initial];
  let pendingConflict = conflictOnce;
  const changedByOther = (id: string) => {
    if (!pendingConflict) return false;
    pendingConflict = false;
    rows = rows.map((row) => (row.id === id ? { ...row, description: `${row.description} (alterada)`, version: row.version + 1 } : row));
    return true;
  };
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
        ? response.untyped(HttpResponse.json(listFailure.body, { status: listFailure.status }))
        : response(200).json({ data: rows });
    }),
    payrollHttp.post("/payroll/rubrics", async ({ request, response }) => {
      const body = await request.json();
      record.registered.push(body);
      if (writeFailure) return response.untyped(HttpResponse.json(writeFailure.body, { status: writeFailure.status }));
      const created = {
        ...body,
        id: `rubric-${record.registered.length}`,
        in_provision_average: body.in_provision_average ?? false,
        active: true,
        usage_count: 0,
        version: 1,
        created_at: "2026-11-14T12:00:00Z",
      } as RubricData;
      rows = [...rows, created];
      return response(201).json({ data: created });
    }),
    payrollHttp.patch("/payroll/rubrics/{id}", async ({ params, request, response }) => {
      const body = await request.json();
      record.updated.push({ id: params.id, body });
      if (writeFailure) return response.untyped(HttpResponse.json(writeFailure.body, { status: writeFailure.status }));
      if (changedByOther(params.id)) return response.untyped(HttpResponse.json(CONFLICT, { status: 409 }));
      const old = rows.find((row) => row.id === params.id);
      if (!old) return response.untyped(HttpResponse.json(anError("not_found", "Registro não encontrado."), { status: 404 }));
      const saved: RubricData = {
        ...old,
        description: body.description,
        nature: body.nature as RubricData["nature"],
        in_inss_base: body.in_inss_base,
        in_fgts_base: body.in_fgts_base,
        in_irrf_base: body.in_irrf_base,
        management_category: body.management_category as RubricData["management_category"],
        in_provision_average: body.in_provision_average ?? old.in_provision_average,
        version: old.version + 1,
      };
      rows = rows.map((row) => (row.id === old.id ? saved : row));
      return response(200).json({ data: saved });
    }),
    payrollHttp.post("/payroll/rubrics/{id}/deactivate", async ({ params, request, response }) => {
      await toggle(false)({ params, request });
      if (writeFailure) return response.untyped(HttpResponse.json(writeFailure.body, { status: writeFailure.status }));
      if (changedByOther(params.id)) return response.untyped(HttpResponse.json(CONFLICT, { status: 409 }));
      const old = rows.find((row) => row.id === params.id);
      if (!old) return response.untyped(HttpResponse.json(anError("not_found", "Registro não encontrado."), { status: 404 }));
      const saved = { ...old, active: false, version: old.version + 1 };
      rows = rows.map((row) => (row.id === old.id ? saved : row));
      return response(200).json({ data: saved });
    }),
    payrollHttp.post("/payroll/rubrics/{id}/reactivate", async ({ params, request, response }) => {
      await toggle(true)({ params, request });
      if (writeFailure) return response.untyped(HttpResponse.json(writeFailure.body, { status: writeFailure.status }));
      const old = rows.find((row) => row.id === params.id);
      if (!old) return response.untyped(HttpResponse.json(anError("not_found", "Registro não encontrado."), { status: 404 }));
      const saved = { ...old, active: true, version: old.version + 1 };
      rows = rows.map((row) => (row.id === old.id ? saved : row));
      return response(200).json({ data: saved });
    }),
  );
  return record;
}

export function serveRuns(
  initial: RunSummaryData[],
  {
    meta = {},
    failure,
    changedByOther = false,
  }: { meta?: Partial<RunListMeta>; failure?: Failure; changedByOther?: boolean } = {},
): { queries: URLSearchParams[]; reversed: { id: string; body: ReverseRunBody }[] } {
  let rows = [...initial];
  let pendingConflict = changedByOther;
  const record = { queries: [] as URLSearchParams[], reversed: [] as { id: string; body: ReverseRunBody }[] };
  server.use(
    payrollHttp.get("/payroll/runs", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      if (failure) return response.untyped(HttpResponse.json(failure.body, { status: failure.status }));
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
    payrollHttp.post("/payroll/runs/{id}/reverse", async ({ params, request, response }) => {
      const body = await request.json();
      record.reversed.push({ id: params.id, body });
      const run = rows.find((row) => row.id === params.id);
      if (!run) return response.untyped(HttpResponse.json(anError("not_found", "Registro não encontrado."), { status: 404 }));
      if (pendingConflict) {
        pendingConflict = false;
        rows = rows.map((row) => (row.id === run.id ? { ...row, current_number: row.current_number + 1 } : row));
        return response.untyped(
          HttpResponse.json(anError("run_changed", "A folha mudou desde que você abriu. Atualize e tente de novo."), { status: 409 }),
        );
      }
      if (body.base_number !== run.current_number) {
        return response.untyped(HttpResponse.json(anError("run_changed", "A folha mudou desde que você abriu."), { status: 409 }));
      }
      const reversed = { ...run, void: true, current_number: run.current_number + 1, totals_status: "void" as const };
      rows = rows.map((row) => (row.id === run.id ? reversed : row));
      return response(201).json({
        data: aRunData({
          id: run.id,
          competence: run.competence,
          run_type: run.run_type,
          label: run.label,
          number: reversed.current_number,
          current_number: reversed.current_number,
          kind: "reversal",
          void: true,
          reason: body.reason,
          totals: run.totals,
          reported: null,
          totals_status: "void",
          employees: [],
        }),
      });
    }),
  );
  return record;
}

export type ImportServer = {
  validations: { fields: Record<string, string>; fileName: string | null }[];
  commits: { id: string; body: CommitImportBody }[];
  templates: number;
};

export function aValidatedImport(overrides: Partial<ValidatedImportBody> = {}, problems: ProblemData[] = []): ValidatedImportBody {
  return {
    data: {
      id: "01960000-0000-7000-8000-0000000001a0",
      format: "csv",
      competence: "2026-10-01",
      run_type: "monthly",
      status: problems.some((problem) => problem.severity === "error") ? "failed" : "validated",
      mapping: {},
      problems,
      validated_at: "2026-11-14T12:00:00Z",
      expires_at: "2026-11-15T12:00:00Z",
    },
    detected: { encoding: "utf-8", separator: ";", header: [] },
    employees: 5,
    totals: { earnings: 1_514_970, deductions: 195_249, net: 1_319_721 },
    ...overrides,
  };
}

export function serveImport(
  validated: ValidatedImportBody,
  {
    commitFailure,
    validateFailure,
    existingRuns = [],
  }: {
    commitFailure?: { status: 409 | 410 | 422; body: unknown };
    validateFailure?: { status: 422; body: unknown };
    existingRuns?: RunSummaryData[];
  } = {},
): ImportServer {
  const record: ImportServer = { validations: [], commits: [], templates: 0 };
  server.use(
    rawHttp.post(`${API_URL}/payroll/imports`, async ({ request }) => {
      const form = parseMultipart(await request.text(), request.headers.get("Content-Type") ?? "");
      const fields: Record<string, string> = {};
      for (const name of form.keys()) {
        const value = form.get(name);
        if (value !== null) fields[name] = value;
      }
      record.validations.push({ fields, fileName: form.file()?.name ?? null });
      if (validateFailure) return HttpResponse.json(validateFailure.body as object, { status: validateFailure.status });
      return HttpResponse.json(validated, { status: 201 });
    }),
    payrollHttp.post("/payroll/imports/{id}/commit", async ({ params, request, response }) => {
      const body = await request.json();
      record.commits.push({ id: params.id, body });
      if (commitFailure) return response.untyped(HttpResponse.json(commitFailure.body as ErrorBody, { status: commitFailure.status }));
      return response(200).json({
        data: aRunData({
          id: "run-imported",
          competence: validated.data.competence,
          run_type: validated.data.run_type,
          label: body.label ?? null,
          source: "file_import",
          totals: validated.totals,
          reported: body.reported,
        }),
      });
    }),
    payrollHttp.get("/payroll/runs", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      const data = existingRuns.filter(
        (run) => run.competence === query.get("from") && run.run_type === query.get("run_type"),
      );
      return response(200).json({
        data,
        meta: { page: 1, per_page: 100, total: data.length, missing_competences: [], counts: { total: data.length, void: 0, differs: 0 } },
      });
    }),
    rawHttp.get(`${API_URL}/payroll/import-template`, () => {
      record.templates += 1;
      return new HttpResponse("competencia;tipo_folha;cpf\n", {
        headers: { "Content-Type": "text/csv", "Content-Disposition": 'attachment; filename="modelo-folha.csv"' },
      });
    }),
  );
  return record;
}

export type RunEntryServer = {
  drafts: URLSearchParams[];
  recorded: RecordRunBody[];
  corrected: { id: string; body: CorrectRunBody }[];
  reads: number;
};

export function serveRunEntry({
  draft = [],
  run = null,
  recordFailure,
  correctFailure,
  changedByOther = false,
}: {
  draft?: DraftEmployeeData[];
  run?: RunData | null;
  recordFailure?: { status: 409 | 422; body: unknown };
  correctFailure?: { status: 422; body: unknown };
  changedByOther?: boolean;
} = {}): RunEntryServer {
  const record: RunEntryServer = { drafts: [], recorded: [], corrected: [], reads: 0 };
  let current = run;
  let pendingConflict = changedByOther;
  server.use(
    payrollHttp.get("/payroll/runs/draft-defaults", ({ request, response }) => {
      record.drafts.push(new URL(request.url).searchParams);
      return response(200).json({ data: draft });
    }),
    payrollHttp.get("/payroll/runs/{id}", ({ params, response }) => {
      record.reads += 1;
      if (!current || current.id !== params.id) {
        return response.untyped(HttpResponse.json(anError("not_found", "Registro não encontrado."), { status: 404 }));
      }
      return response(200).json({
        data: current,
        versions: [
          {
            number: current.current_number,
            void: current.void,
            source: current.source,
            reason: current.reason,
            reported: current.reported,
            created_by: current.created_by,
            created_at: current.created_at,
          },
        ],
        documents: [],
      });
    }),
    payrollHttp.post("/payroll/runs", async ({ request, response }) => {
      const body = await request.json();
      record.recorded.push(body);
      if (recordFailure) return response.untyped(HttpResponse.json(recordFailure.body as ErrorBody, { status: recordFailure.status }));
      return response(201).json({ data: aRunData({ id: "run-new", competence: body.competence, run_type: body.run_type as RunData["run_type"] }) });
    }),
    payrollHttp.post("/payroll/runs/{id}/versions", async ({ params, request, response }) => {
      const body = await request.json();
      record.corrected.push({ id: params.id, body });
      if (correctFailure) return response.untyped(HttpResponse.json(correctFailure.body as ErrorBody, { status: correctFailure.status }));
      if (!current) return response.untyped(HttpResponse.json(anError("not_found", "Registro não encontrado."), { status: 404 }));
      if (pendingConflict) {
        pendingConflict = false;
        current = { ...current, number: current.number + 1, current_number: current.current_number + 1 };
        return response.untyped(
          HttpResponse.json(anError("run_changed", "A folha mudou desde que você a abriu. Abra de novo e refaça a correção."), { status: 409 }),
        );
      }
      if (body.base_number !== current.current_number) {
        return response.untyped(HttpResponse.json(anError("run_changed", "A folha mudou desde que você a abriu."), { status: 409 }));
      }
      current = { ...current, number: current.number + 1, current_number: current.current_number + 1, reason: body.reason };
      return response(201).json({ data: current });
    }),
  );
  return record;
}

export type RunDetailServer = {
  reads: URLSearchParams[];
  diffs: { number: number; against: string | null }[];
  reversed: ReverseRunBody[];
  uploads: { fileName: string | null }[];
};

export function serveRunDetail({
  versions,
  documents = [],
  diff,
  failure,
  diffFailsOnce = false,
  uploadFailures = [],
}: {
  versions: RunData[];
  documents?: RunDocumentData[];
  diff?: DiffBody;
  failure?: Failure;
  diffFailsOnce?: boolean;
  uploadFailures?: { status: number; body: unknown }[];
}): RunDetailServer {
  let diffFailure = diffFailsOnce;
  let attached = [...documents];
  const pendingUploadFailures = [...uploadFailures];
  const record: RunDetailServer = { reads: [], diffs: [], reversed: [], uploads: [] };
  let all = [...versions];
  const latest = () => all.reduce((top, each) => (each.number > top.number ? each : top));
  const summaries = (): VersionSummaryData[] =>
    all.map((each) => ({
      number: each.number,
      void: each.void,
      source: each.source,
      reason: each.reason,
      reported: each.reported,
      created_by: each.created_by,
      created_at: each.created_at,
    }));
  server.use(
    payrollHttp.get("/payroll/runs/{id}", ({ params, request, response }) => {
      const query = new URL(request.url).searchParams;
      record.reads.push(query);
      if (failure) return response.untyped(HttpResponse.json(failure.body, { status: failure.status }));
      if (params.id !== latest().id) return response.untyped(HttpResponse.json(anError("not_found", "Registro não encontrado."), { status: 404 }));
      const wanted = query.get("version");
      const current = latest().number;
      const found = wanted ? all.find((each) => each.number === Number(wanted)) : latest();
      if (!found) return response.untyped(HttpResponse.json(anError("not_found", "Registro não encontrado."), { status: 404 }));
      return response(200).json({ data: { ...found, current_number: current }, versions: summaries(), documents: attached });
    }),
    payrollHttp.get("/payroll/runs/{id}/versions/{number}/diff", ({ params, request, response }) => {
      record.diffs.push({ number: Number(params.number), against: new URL(request.url).searchParams.get("against") });
      if (diffFailure) {
        diffFailure = false;
        return response.untyped(HttpResponse.json(anError("internal", "Erro interno."), { status: 500 }));
      }
      return response(200).json(diff ?? { number: Number(params.number), against: 1, data: [] });
    }),
    rawHttp.post(`${API_URL}/payroll/runs/:id/documents`, async ({ request }) => {
      const form = parseMultipart(await request.text(), request.headers.get("Content-Type") ?? "");
      record.uploads.push({ fileName: form.file()?.name ?? null });
      const failed = pendingUploadFailures.shift();
      if (failed) return HttpResponse.json(failed.body as object, { status: failed.status });
      const document: RunDocumentData = {
        document_id: `doc-${record.uploads.length}`,
        media_type: "application/pdf",
        size_bytes: 1_024,
        document_date: null,
        retain_until: "2031-11-14",
        purged: false,
        attached_by: "01960000-0000-7000-8000-0000000000a1",
        attached_at: "2026-11-14T12:00:00Z",
      };
      attached = [...attached, document];
      return HttpResponse.json({ data: document }, { status: 201 });
    }),
    payrollHttp.post("/payroll/runs/{id}/reverse", async ({ request, response }) => {
      const body = await request.json();
      record.reversed.push(body);
      const top = latest();
      const reversal = aRunData({ ...top, number: top.number + 1, current_number: top.number + 1, kind: "reversal", void: true, reason: body.reason, employees: [], reported: null, totals_status: "void", created_at: "2026-11-14T12:00:00Z" });
      all = [...all, reversal];
      return response(201).json({ data: reversal });
    }),
  );
  return record;
}

export function serveMemberNames(members: { user_id: string; name: string }[]) {
  server.use(
    rawHttp.get(`${API_URL}/member-names`, () =>
      HttpResponse.json({ data: members, meta: { page: 1, per_page: 100, total: members.length } }),
    ),
  );
}

export function aCharges(overrides: Partial<ChargesData> = {}): ChargesData {
  const noGuide = (estimated: number) => ({
    estimated,
    actual: null,
    difference: null,
    status: "no_guide" as const,
    cost_basis: "estimate" as const,
  });
  return {
    competence: "2026-10-01",
    profile_missing: false,
    profile_valid_from: "2026-01-01",
    fgts: noGuide(121_194),
    social_security: {
      ...noGuide(40_903),
      employer_inss: 0,
      rat: 0,
      third_parties: 40_903,
      employee_inss: { run: 161_249, guide: null, divergent: false },
      irrf: { run: 34_000, guide: null, divergent: false },
    },
    social_security_thirteenth: null,
    guides: [],
    fgts_by_employee: [
      {
        employee_id: "01960000-0000-7000-8000-0000000e1001",
        partner_id: "01960000-0000-7000-8000-0000000e2001",
        employee_name: "Ana Souza",
        employee_purged: false,
        reported: 26_150,
        estimated: 26_150,
      },
      {
        employee_id: "e-removed",
        partner_id: "p-removed",
        employee_name: null,
        employee_purged: true,
        reported: 8_000,
        estimated: 8_001,
      },
    ],
    ...overrides,
  };
}

export function serveCharges(
  charges: ChargesData,
  { runs = [], failure }: { runs?: RunSummaryData[]; failure?: Failure } = {},
): { competences: (string | null)[] } {
  const record = { competences: [] as (string | null)[] };
  server.use(
    payrollHttp.get("/payroll/charges", ({ request, response }) => {
      record.competences.push(new URL(request.url).searchParams.get("competence"));
      if (failure) return response.untyped(HttpResponse.json(failure.body, { status: failure.status }));
      return response(200).json({ data: charges });
    }),
    payrollHttp.get("/payroll/runs", ({ response }) =>
      response(200).json({
        data: runs,
        meta: { page: 1, per_page: 100, total: runs.length, missing_competences: [], counts: { total: runs.length, void: 0, differs: 0 } },
      }),
    ),
  );
  return record;
}

export type GuideServer = {
  recorded: RecordGuideBody[];
  updated: { id: string; body: UpdateGuideBody }[];
  removed: { id: string; version: string | null }[];
  codes: RegisterRevenueCodeBody[];
};

export function serveGuides({
  payables = [],
  codes = [],
  writeFailure,
}: { payables?: GuidePayableData[]; codes?: RevenueCodeData[]; writeFailure?: Failure } = {}): GuideServer {
  const record: GuideServer = { recorded: [], updated: [], removed: [], codes: [] };
  const rows = [...codes];
  const saved = (body: { titles?: RecordGuideBody["titles"] | null; lines?: RecordGuideBody["lines"] | null }) => ({
    data: {
      id: "guide-saved",
      competence: "2026-10-01",
      guide_kind: "dctfweb_darf",
      period: "monthly",
      version: 1,
      titles: body.titles ?? [],
      lines: body.lines ?? [],
      created_at: "2026-11-05T12:00:00Z",
    },
  });
  server.use(
    payrollHttp.get("/payroll/guides/payables", ({ response }) => response(200).json({ data: payables })),
    payrollHttp.get("/payroll/revenue-codes", ({ response }) => response(200).json({ data: rows })),
    payrollHttp.post("/payroll/revenue-codes", async ({ request, response }) => {
      const body = await request.json();
      record.codes.push(body);
      const code = { ...body, id: `code-${record.codes.length}`, version: 1 } as RevenueCodeData;
      rows.push(code);
      return response(201).json({ data: code });
    }),
    payrollHttp.post("/payroll/guides", async ({ request, response }) => {
      const body = await request.json();
      record.recorded.push(body);
      if (writeFailure) return response.untyped(HttpResponse.json(writeFailure.body, { status: writeFailure.status }));
      return response(201).json(saved(body));
    }),
    payrollHttp.patch("/payroll/guides/{id}", async ({ request, params, response }) => {
      const body = await request.json();
      record.updated.push({ id: String(params.id), body });
      if (writeFailure) return response.untyped(HttpResponse.json(writeFailure.body, { status: writeFailure.status }));
      return response(200).json(saved(body));
    }),
    payrollHttp.delete("/payroll/guides/{id}", ({ request, params, response }) => {
      record.removed.push({ id: String(params.id), version: new URL(request.url).searchParams.get("version") });
      return response(204).empty();
    }),
  );
  return record;
}
