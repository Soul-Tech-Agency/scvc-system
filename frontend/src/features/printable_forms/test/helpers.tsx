import { HttpResponse, http } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import type { ReactElement } from "react";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import { aCompany } from "@/test/factories";
import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany } from "@/test/render";

import type { DocumentBuilderPreview, Template, TemplateSummary } from "../api/types";
import { CATALOG, LIMITS, SVG_PAGE } from "./factories";

export type Recorded = { bodies: unknown[]; queries: URLSearchParams[]; count: number };

export function recorder(): Recorded {
  return { bodies: [], queries: [], count: 0 };
}

export function errorJson(code: string, message: string, extra: Record<string, unknown> = {}) {
  return { error: { code, message, field: null, ...extra } };
}

export function member(permissions: string[]): ActiveCompany["membership"] {
  return { member_id: "01960000-0000-7000-8000-0000000000b1", role: "restricted", permissions };
}

export const MANAGER = member(["printable_form_template:manage", "printable_form:read"]);

export function renderForms(
  ui: ReactElement,
  {
    membership,
    searchParams,
    kind = "grain_merchant",
  }: { membership?: ActiveCompany["membership"]; searchParams?: string; kind?: "farm" | "grain_merchant" } = {},
) {
  return renderInCompany(
    <NuqsTestingAdapter hasMemory searchParams={searchParams}>
      {ui}
    </NuqsTestingAdapter>,
    { company: aCompany({ kind }), ...(membership ? { membership } : {}) },
  );
}

export function url(path: string): string {
  return `${API_URL}${path}`;
}

export function serveBasics() {
  server.use(
    http.get(url("/printable-forms/limits"), () => HttpResponse.json({ data: LIMITS })),
    http.get(url("/printable-forms/document-catalog"), () => HttpResponse.json({ data: CATALOG })),
  );
}

export function serveTemplate(template: Template | (() => Template)) {
  const read = typeof template === "function" ? template : () => template;
  server.use(http.get(url("/printable-forms/templates/:id"), () => HttpResponse.json({ data: read() })));
}

export function serveTemplateError(status: number, code: string, message: string) {
  server.use(http.get(url("/printable-forms/templates/:id"), () => HttpResponse.json(errorJson(code, message), { status })));
}

export function previewOf(overrides: Partial<DocumentBuilderPreview> = {}): DocumentBuilderPreview {
  return { pages: [SVG_PAGE], page_count: 1, too_long: false, details: [], ...overrides };
}

export function serveBuilderPreview(answer: DocumentBuilderPreview | (() => Response | DocumentBuilderPreview) = previewOf()): Recorded {
  const recorded = recorder();
  server.use(
    http.post(url("/printable-forms/templates/document-preview"), async ({ request }) => {
      recorded.bodies.push(await request.json());
      recorded.count += 1;
      const value = typeof answer === "function" ? answer() : answer;
      return value instanceof Response ? value : HttpResponse.json({ data: value });
    }),
  );
  return recorded;
}

export function serveDraftSave(answer: (body: unknown) => Response | Template): Recorded {
  const recorded = recorder();
  server.use(
    http.put(url("/printable-forms/templates/:id/draft"), async ({ request }) => {
      const body = await request.json();
      recorded.bodies.push(body);
      recorded.count += 1;
      const value = answer(body);
      return value instanceof Response ? value : HttpResponse.json({ data: value });
    }),
  );
  return recorded;
}

export function serveTemplates(items: TemplateSummary[] | (() => TemplateSummary[])): Recorded {
  const recorded = recorder();
  server.use(
    http.get(url("/printable-forms/templates"), ({ request }) => {
      recorded.queries.push(new URL(request.url).searchParams);
      const list = typeof items === "function" ? items() : items;
      return HttpResponse.json({ data: list, meta: { total: list.length, page: 1, per_page: 20 } });
    }),
  );
  return recorded;
}
