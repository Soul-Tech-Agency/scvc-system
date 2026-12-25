import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { HttpResponse, http } from "msw";

import { API_URL } from "./http";

type Parameter = { name: string; in: string; schema?: { format?: string } };
type Route = { path: string; pattern: RegExp; methods: Record<string, { parameters?: Parameter[] }> };

const TIMESTAMP = /^\d{4}-\d{2}-\d{2}T/;

let routes: Route[] | undefined;

function parameterCount(path: string): number {
  return path.split("{").length - 1;
}

function specRoutes(): Route[] {
  routes ??= Object.entries(
    (JSON.parse(readFileSync(resolve(process.cwd(), "../backend/openapi.json"), "utf8")) as { paths: Record<string, Route["methods"]> }).paths,
  )
    .map(([path, methods]) => ({ path, methods, pattern: new RegExp(`^${path.replace(/\{[^}]+\}/g, "[^/]+")}$`) }))
    .sort((a, b) => parameterCount(a.path) - parameterCount(b.path));
  return routes;
}

/** Refuses, as the backend does, a timestamp on a query parameter the OpenAPI document declares as a date. */
export const refuseTimestampOnDate = http.all(`${API_URL}/*`, ({ request }) => {
  const url = new URL(request.url);
  const timestamps = [...url.searchParams].filter(([, value]) => TIMESTAMP.test(value));
  if (timestamps.length === 0) return undefined;
  const path = url.pathname.slice(new URL(API_URL).pathname.replace(/\/$/, "").length);
  const method = request.method.toLowerCase();
  const parameters = specRoutes().find((route) => route.pattern.test(path) && route.methods[method])?.methods[method].parameters ?? [];
  const refused = timestamps.some(([name]) =>
    parameters.some((parameter) => parameter.in === "query" && parameter.name === name && parameter.schema?.format === "date"),
  );
  return refused
    ? HttpResponse.json({ error: { code: "bad_request", message: "Requisição inválida.", field: null } }, { status: 400 })
    : undefined;
});
