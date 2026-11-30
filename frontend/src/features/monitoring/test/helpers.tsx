import { http as mswHttp, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import type { ReactElement } from "react";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import { API_URL, http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany } from "@/test/render";

import type { Camera } from "../api/cameras";
import { aCatalog, publishUrlsFor } from "./factories";

export type Served = { count: number; bodies: unknown[]; queries: URLSearchParams[] };

function served(): Served {
  return { count: 0, bodies: [], queries: [] };
}

export function errorJson(code: string, message: string, field: string | null = null) {
  return { error: { code, message, field } };
}

export const NOT_FOUND = errorJson("not_found", "Registro não encontrado.");
export const FORBIDDEN = errorJson("forbidden", "Você não tem permissão para esta ação.");

export function membershipWith(permissions: string[], effective?: string[]): ActiveCompany["membership"] {
  const membership = { member_id: "01960000-0000-7000-8000-0000000000a2", role: "restricted" as const, permissions };
  return effective ? Object.assign(membership, { effective_permissions: effective }) : membership;
}

export function renderCameras(
  ui: ReactElement,
  { membership, searchParams }: { membership?: ActiveCompany["membership"]; searchParams?: string } = {},
) {
  return renderInCompany(
    <NuqsTestingAdapter hasMemory searchParams={searchParams}>
      {ui}
    </NuqsTestingAdapter>,
    membership ? { membership } : {},
  );
}

export function serveCatalog(options: Parameters<typeof aCatalog>[0] = {}) {
  server.use(mswHttp.get(`${API_URL}/permissions`, () => HttpResponse.json(aCatalog(options))));
}

export function serveCameras(rows: Camera[] | (() => Camera[]), total?: number): Served {
  const result = served();
  server.use(
    http.get("/cameras", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      result.count += 1;
      result.queries.push(query);
      const data = typeof rows === "function" ? rows() : rows;
      return response(200).json({
        data,
        meta: { page: Number(query.get("page") ?? 1), per_page: Number(query.get("per_page") ?? 20), total: total ?? data.length },
      });
    }),
  );
  return result;
}

export function serveCamerasError(status: 403 | 404 | 500, body = status === 404 ? NOT_FOUND : status === 403 ? FORBIDDEN : errorJson("internal", "Erro interno. Tente novamente.")) {
  const result = served();
  server.use(
    mswHttp.get(`${API_URL}/cameras`, () => {
      result.count += 1;
      return HttpResponse.json(body, { status });
    }),
  );
  return result;
}

export function serveCamera(camera: Camera | (() => Camera | 404)): Served {
  const result = served();
  server.use(
    mswHttp.get(`${API_URL}/cameras/:id`, () => {
      result.count += 1;
      const value = typeof camera === "function" ? camera() : camera;
      if (value === 404) return HttpResponse.json(NOT_FOUND, { status: 404 });
      return HttpResponse.json({ data: value });
    }),
  );
  return result;
}

export function serveCameraError(status: number, body: unknown): Served {
  const result = served();
  server.use(
    mswHttp.get(`${API_URL}/cameras/:id`, () => {
      result.count += 1;
      return HttpResponse.json(body as Record<string, unknown>, { status });
    }),
  );
  return result;
}

export function serveRegister(camera: Camera): Served {
  const result = served();
  server.use(
    mswHttp.post(`${API_URL}/cameras`, async ({ request }) => {
      result.count += 1;
      result.bodies.push(await request.json());
      return HttpResponse.json({ data: camera, publish: publishUrlsFor(camera.id) }, { status: 201 });
    }),
  );
  return result;
}

export function serveUpdate(camera: Camera): Served {
  const result = served();
  server.use(
    mswHttp.patch(`${API_URL}/cameras/:id`, async ({ request }) => {
      result.count += 1;
      const body = (await request.json()) as Partial<Camera>;
      result.bodies.push(body);
      return HttpResponse.json({ data: { ...camera, ...body } });
    }),
  );
  return result;
}

export function serveRotate(camera: Camera): Served {
  const result = served();
  server.use(
    mswHttp.post(`${API_URL}/cameras/:id/rotate-key`, () => {
      result.count += 1;
      return HttpResponse.json({ data: camera, publish: publishUrlsFor(camera.id) });
    }),
  );
  return result;
}

export function serveRemove(camera: Camera): Served {
  const result = served();
  server.use(
    mswHttp.delete(`${API_URL}/cameras/:id`, () => {
      result.count += 1;
      return HttpResponse.json({ data: { ...camera, deleted_at: "2026-11-30T12:00:00Z" } });
    }),
  );
  return result;
}

export function serveFailure(method: "post" | "patch" | "delete", path: string, status: number, body: unknown): Served {
  const result = served();
  server.use(
    mswHttp[method](`${API_URL}${path}`, async ({ request }) => {
      result.count += 1;
      if (method !== "delete") result.bodies.push(await request.json().catch(() => null));
      return HttpResponse.json(body as Record<string, unknown>, { status });
    }),
  );
  return result;
}

export function serveViewerToken(token: unknown, status = 200): Served {
  const result = served();
  server.use(
    mswHttp.post(`${API_URL}/cameras/:id/viewer-tokens`, async ({ request }) => {
      result.count += 1;
      result.bodies.push(await request.json());
      return HttpResponse.json(token as Record<string, unknown>, { status });
    }),
  );
  return result;
}
