import { HttpResponse } from "msw";
import { createOpenApiHttp } from "openapi-msw";

import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import type { NotChargedEntry } from "../api/not-charged";
import type { NotChargedPaths, NotChargedPreview } from "../api/not-charged-paths";
import type { TitleDetail } from "../api/titles";
import { TITLE_ID } from "./factories";

export const notChargedHttp = createOpenApiHttp<NotChargedPaths>({ baseUrl: API_URL });

export const OFFSET_ID = "01960000-0000-7000-8000-0000000001f1";
export const REASON = "Combinado com o dono: não será cobrado.";

export type Failure = { status: 403 | 404 | 409 | 422; code: string; message: string; field?: string | null };

export function failureBody(failure: Failure) {
  return { error: { code: failure.code, message: failure.message, field: failure.field ?? null } };
}

export function aPreview(overrides: Partial<NotChargedPreview> = {}): NotChargedPreview {
  return {
    title: {
      id: TITLE_ID,
      kind: "receivable",
      origin: "manual",
      description: "Manutenção L200",
      partner_name: "Parceiro A",
      issued_on: "2026-11-02",
      amount: 140_500,
      open_amount: 140_500,
    },
    purpose: "not_charged",
    amount: 140_500,
    open_after: 0,
    installments: [{ number: 1, due_on: "2026-11-30", open_amount: 140_500, closes: 140_500 }],
    settled_on: "2026-12-14",
    reason: REASON,
    commission: { present: false, commissions: [], payable: null, broker_debit_proposed: null },
    preview_token: "v1.token",
    ...overrides,
  };
}

export function anEntry(overrides: Partial<NotChargedEntry> = {}): NotChargedEntry {
  return {
    offset_id: OFFSET_ID,
    purpose: "not_charged",
    intercompany_settlement_id: null,
    amount: 140_500,
    settled_on: "2026-12-14",
    reason: REASON,
    created_by_name: "Ana Souza",
    created_at: "2026-12-14T15:00:00Z",
    reversed: null,
    ...overrides,
  };
}

type Step = NotChargedPreview | Failure | "network";

export type NotChargedServer = { previews: unknown[]; registers: unknown[]; reverses: { id: string; body: unknown }[] };

function isFailure(step: Step): step is Failure {
  return typeof step === "object" && "code" in step;
}

export function serveNotCharged({
  previews = [aPreview()],
  register = null,
  reverse = null,
  title,
}: {
  previews?: Step[];
  register?: Failure | "network" | null;
  reverse?: Failure | "network" | null;
  title: () => TitleDetail;
}): NotChargedServer {
  const record: NotChargedServer = { previews: [], registers: [], reverses: [] };
  server.use(
    notChargedHttp.post("/titles/{id}/not-charged/preview", async ({ request, response }) => {
      record.previews.push(await request.json());
      const step = previews[Math.min(record.previews.length - 1, previews.length - 1)] ?? aPreview();
      if (step === "network") return HttpResponse.error();
      if (isFailure(step)) return response(step.status).json(failureBody(step));
      return response(200).json({ data: step });
    }),
    notChargedHttp.post("/titles/{id}/not-charged", async ({ request, response }) => {
      record.registers.push(await request.json());
      if (register === "network") return HttpResponse.error();
      if (register) return response(register.status).json(failureBody(register));
      return response(201).json({ data: title() });
    }),
    notChargedHttp.post("/offsets/{id}/reverse", async ({ params, request, response }) => {
      record.reverses.push({ id: String((params as { id?: string }).id), body: await request.json() });
      if (reverse === "network") return HttpResponse.error();
      if (reverse) return response(reverse.status).json(failureBody(reverse));
      return response(200).json({ data: title() });
    }),
  );
  return record;
}
