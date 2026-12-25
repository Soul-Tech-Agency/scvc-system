import { delay, HttpResponse } from "msw";
import { createOpenApiHttp } from "openapi-msw";

import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import type { components, paths } from "@/lib/api/schema";
import type { ChartData, ChartValue } from "../api/chart-types";
import type { Card, CardValue, Catalog, Dashboard, LayoutCard, LayoutInput } from "../api/types";
import { MAX_CARDS } from "../lib/limits";
import { aChartValue, aHistory, SAMPLE_BARS, SAMPLE_CHARTS } from "./chart-factories";
import { aCatalog, aValue } from "./dashboard-factories";

const http = createOpenApiHttp<paths>({ baseUrl: API_URL });

export const EVALUATED_AT = "2026-12-24T17:32:00Z";
export const CONFLICT_TEXT = "O painel foi alterado em outra tela. Recarregue para ver a versão atual.";
export const HEAVY_TEXT = "O painel tem dados demais para calcular de uma vez. Remova alguns cards.";

type Route = "layout" | "values" | "catalog" | "preview" | "chart" | "save" | "suggest";
type ChartInput = LayoutCard | components["schemas"]["DashboardChartPreviewCardInput"];
type Failure = { status: number; code: string; message: string; field?: string; times?: number };
type Call = { route: Route; body?: unknown };

export type FakeDashboard = {
  dashboard: Dashboard;
  values: Record<string, Partial<CardValue>>;
  catalog: Catalog;
  suggested: { cards: Card[]; truncated: boolean };
  preview: (card: Card | null, cardId: string | null) => Partial<CardValue>;
  chart: (card: ChartInput) => ChartValue;
  chartMeta: { version?: number; evaluated_at?: string };
  calls: Call[];
  fail: (route: Route, failure: Failure) => void;
  recover: (route: Route) => void;
  hold: (route: Route) => () => void;
  callsTo: (route: Route) => Call[];
};

const MALFORMED: Failure = { status: 400, code: "bad_request", message: "Requisição inválida." };
const OUTDATED: Failure = { status: 409, code: "conflict", message: CONFLICT_TEXT };
const NOT_EMPTY: Failure = { status: 409, code: "dashboard_not_empty", message: "O painel já tem cards." };
const FULL: Failure = { status: 422, code: "invalid", message: "O painel tem no máximo 24 cards.", field: "cards" };

function sampleChart(card: ChartInput): ChartValue {
  if (card.kind !== "chart") return aHistory("182340.55", "170000.00", { difference: "12340.55" });
  const samples: Record<string, ChartData> = { ...SAMPLE_CHARTS, ...SAMPLE_BARS };
  return aChartValue(samples[card.ready.chart]);
}

function storedModel(card: LayoutCard | undefined): string | undefined {
  return card?.kind === "unsupported" ? undefined : card?.model;
}

function merge(stored: readonly LayoutCard[], body: LayoutInput): { cards: LayoutCard[] } | Failure {
  const kept = new Map(stored.filter((card) => card.kind === "unsupported").map((card) => [card.id, card]));
  const refusal = (id: string) => (stored.some((card) => card.id === id && !kept.has(id)) ? OUTDATED : MALFORMED);
  for (const id of body.remove_unsupported ?? []) {
    if (!kept.has(id)) return refusal(id);
  }
  for (const id of body.remove_unsupported ?? []) kept.delete(id);
  const cards: LayoutCard[] = [];
  for (const card of body.cards) {
    const own = kept.get(card.id);
    if (card.kind === "unsupported") {
      if (!own) return refusal(card.id);
      cards.push({ ...own, grid: card.grid ?? own.grid, phone: card.phone ?? own.phone });
    } else {
      if (own) return MALFORMED;
      const before = stored.find((item) => item.id === card.id);
      const { grid = before?.grid, phone = before?.phone, model, ...fields } = card;
      cards.push({ ...fields, grid, phone, model: model === null ? undefined : (model ?? storedModel(before)) });
    }
    kept.delete(card.id);
  }
  let next = 0;
  for (const card of stored) {
    const index = cards.findIndex((item) => item.id === card.id);
    if (index >= 0) next = index + 1;
    else if (kept.has(card.id)) cards.splice(next++, 0, card);
  }
  return cards.length > MAX_CARDS ? FULL : { cards };
}

export function fakeDashboard(
  cards: LayoutCard[] = [],
  values: Record<string, Partial<CardValue>> = {},
): FakeDashboard {
  const failures = new Map<Route, Failure>();
  const gates = new Map<Route, Promise<void>>();

  const fake: FakeDashboard = {
    dashboard: { version: cards.length > 0 ? 3 : 0, cards },
    values,
    catalog: aCatalog(),
    suggested: { cards: [], truncated: false },
    preview: () => ({}),
    chart: sampleChart,
    chartMeta: {},
    calls: [],
    fail: (route, failure) => void failures.set(route, failure),
    recover: (route) => void failures.delete(route),
    hold(route) {
      let open = () => {};
      gates.set(route, new Promise<void>((resolve) => (open = resolve)));
      return () => {
        gates.delete(route);
        open();
      };
    },
    callsTo: (route) => fake.calls.filter((call) => call.route === route),
  };

  const refuse = ({ status, code, message, field }: Failure) =>
    HttpResponse.json({ error: { code, message, ...(field ? { field } : {}) } }, { status }) as never;

  const enter = async (route: Route, body?: unknown) => {
    fake.calls.push({ route, body });
    await gates.get(route);
    await delay(0);
    const failure = failures.get(route);
    if (!failure) return null;
    if (failure.times !== undefined) {
      failure.times -= 1;
      if (failure.times <= 0) failures.delete(route);
    }
    return refuse(failure);
  };

  const isStale = (version: number) => version !== fake.dashboard.version;
  const conflict = () => refuse({ status: 409, code: "conflict", message: CONFLICT_TEXT });
  const store = (next: LayoutCard[]) => {
    fake.dashboard = { version: fake.dashboard.version + 1, cards: next };
  };

  server.use(
    http.get("/dashboard", async ({ response }) => {
      return (await enter("layout")) ?? response(200).json({ data: fake.dashboard });
    }),
    http.get("/dashboard/values", async ({ response }) => {
      const refused = await enter("values");
      return (
        refused ??
        response(200).json({
          data: {
            version: fake.dashboard.version,
            evaluated_at: EVALUATED_AT,
            cards: fake.dashboard.cards.filter(({ kind }) => kind === "number").map((card) => ({ ...aValue(fake.values[card.id]), id: card.id })),
          },
        })
      );
    }),
    http.get("/dashboard/catalog", async ({ response }) => {
      return (await enter("catalog")) ?? response(200).json({ data: fake.catalog });
    }),
    http.post("/dashboard/preview", async ({ request, response }) => {
      const body = (await request.json()) as { card?: Card; card_id?: string };
      const refused = await enter("preview", body);
      const id = body.card?.id ?? body.card_id ?? "";
      return (
        refused ??
        response(200).json({ data: { ...aValue(fake.preview(body.card ?? null, body.card_id ?? null)), id } })
      );
    }),
    http.post("/dashboard/charts/preview", async ({ request, response }) => {
      const body = await request.json();
      const refused = await enter("chart", body);
      if (refused) return refused;
      const card = body.card ?? fake.dashboard.cards.find(({ id }) => id === body.card_id);
      if (!card) return refuse({ status: 404, code: "not_found", message: "Card não encontrado." });
      return response(200).json({
        data: { ...fake.chart(card), id: card.id },
        meta: { version: fake.dashboard.version, evaluated_at: EVALUATED_AT, ...fake.chartMeta },
      });
    }),
    http.put("/dashboard", async ({ request, response }) => {
      const body = await request.json();
      const refused = await enter("save", body);
      if (refused) return refused;
      if (isStale(body.version)) return conflict();
      const merged = merge(fake.dashboard.cards, body);
      if ("status" in merged) return refuse(merged);
      store(merged.cards);
      return response(200).json({ data: fake.dashboard });
    }),
    http.post("/dashboard/suggestions", async ({ request, response }) => {
      const body = await request.json();
      const refused = await enter("suggest", body);
      if (refused) return refused;
      if (isStale(body.version)) return conflict();
      if (!body.replace && fake.dashboard.cards.length > 0) return refuse(NOT_EMPTY);
      if (fake.suggested.cards.length > 0) store(fake.suggested.cards);
      return response(200).json({ data: fake.dashboard, meta: { truncated: fake.suggested.truncated } });
    }),
  );
  return fake;
}
