import { HttpResponse, http } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import type { ReactElement } from "react";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import type { Company } from "@/lib/account/queries";
import { aCompany } from "@/test/factories";
import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany } from "@/test/render";

import type { TemplateImage } from "../api/images";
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
    logo = null,
    assistant = false,
  }: { membership?: ActiveCompany["membership"]; searchParams?: string; kind?: "farm" | "grain_merchant"; logo?: Company["logo"]; assistant?: boolean } = {},
) {
  return renderInCompany(
    <NuqsTestingAdapter hasMemory searchParams={searchParams}>
      {ui}
    </NuqsTestingAdapter>,
    { company: aCompany({ kind, logo, assistant_enabled: assistant }), ...(membership ? { membership } : {}) },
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

export function serveImages(initial: TemplateImage[], { missing = [], inUse = [] }: { missing?: string[]; inUse?: string[] } = {}) {
  const state = { images: initial, thumbnails: 0 };
  server.use(
    http.get(url("/printable-forms/images"), ({ request }) => {
      const query = new URL(request.url).searchParams;
      const found = state.images.filter((image) => image.purpose === query.get("purpose"));
      const [page, size] = [Number(query.get("page")), Number(query.get("per_page"))];
      return HttpResponse.json({ data: found.slice((page - 1) * size, page * size), meta: { total: found.length, page, per_page: size } });
    }),
    http.get(url("/printable-forms/images/:id/thumbnail"), ({ params }) => {
      state.thumbnails += 1;
      if (missing.includes(params.id as string)) return HttpResponse.json(errorJson("not_found", "Não encontrado."), { status: 404 });
      return new HttpResponse("image", { headers: { "Content-Type": "image/jpeg" } });
    }),
    http.delete(url("/printable-forms/images/:id"), ({ params }) => {
      if (inUse.includes(params.id as string)) {
        return HttpResponse.json(errorJson("image_in_use", "Esta imagem está em um modelo e não pode ser excluída."), { status: 409 });
      }
      state.images = state.images.filter((image) => image.id !== params.id);
      return new HttpResponse(null, { status: 204 });
    }),
  );
  return state;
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
