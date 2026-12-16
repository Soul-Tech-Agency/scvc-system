import type { QueryClient } from "@tanstack/react-query";
import { NuqsTestingAdapter, type OnUrlUpdateFunction } from "nuqs/adapters/testing";
import type { ReactElement } from "react";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import type { components } from "@/lib/api/schema";
import { aCompany, pageOf, aPartnerDetail, aPartnerListItem } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany } from "@/test/render";

import { aPurchase, aSale, anInputPurchase, financeSettings } from "./finance-factories";

type ProductData = components["schemas"]["ProductData"];
type HarvestData = components["schemas"]["HarvestData"];
type MovementData = components["schemas"]["MovementData"];
type StockBalanceData = components["schemas"]["StockBalanceData"];
type PartnerData = components["schemas"]["PartnerData"];

export type Served = { queries: URLSearchParams[] };

function meta(query: URLSearchParams, total: number) {
  return { page: Number(query.get("page") ?? 1), per_page: Number(query.get("per_page") ?? 20), total };
}

export function serveProducts(
  pick: (query: URLSearchParams) => ProductData[],
  total?: number,
): Served {
  const served: Served = { queries: [] };
  server.use(
    http.get("/products", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      served.queries.push(query);
      const rows = pick(query);
      return response(200).json({ data: rows, meta: meta(query, total ?? rows.length) });
    }),
  );
  return served;
}

export function serveHarvests(
  pick: (query: URLSearchParams) => HarvestData[],
  total?: number,
): Served {
  const served: Served = { queries: [] };
  server.use(
    http.get("/harvests", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      served.queries.push(query);
      const rows = pick(query);
      return response(200).json({ data: rows, meta: meta(query, total ?? rows.length) });
    }),
  );
  return served;
}

export function serveMovements(
  pick: (query: URLSearchParams) => MovementData[],
  total?: number,
): Served {
  const served: Served = { queries: [] };
  server.use(
    http.get("/movements", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      served.queries.push(query);
      const rows = pick(query);
      return response(200).json({ data: rows, meta: meta(query, total ?? rows.length) });
    }),
  );
  return served;
}

export function isNegativeCountQuery(query: URLSearchParams): boolean {
  return query.get("negative") === "true" && query.get("per_page") === "1";
}

export type ServedBalances = Served & { countQueries: URLSearchParams[] };

export function serveBalances(
  pick: (query: URLSearchParams) => StockBalanceData[],
  total?: number,
): ServedBalances {
  const served: ServedBalances = { queries: [], countQueries: [] };
  server.use(
    http.get("/stock-balances", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      const negativeOnly = query.get("negative") === "true";
      (isNegativeCountQuery(query) ? served.countQueries : served.queries).push(query);
      const picked = pick(query);
      const rows = negativeOnly ? picked.filter((balance) => balance.negative) : picked;
      const count = negativeOnly ? rows.length : (total ?? rows.length);
      return response(200).json({
        data: isNegativeCountQuery(query) ? rows.slice(0, 1) : rows,
        meta: meta(query, count),
      });
    }),
  );
  return served;
}

export function servePartners(rows: PartnerData[]): Served {
  const served: Served = { queries: [] };
  server.use(
    http.get("/partners", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      served.queries.push(query);
      return response(200).json({ data: rows.map(aPartnerListItem), meta: meta(query, rows.length) });
    }),
    http.get("/partners/{id}", ({ params, response }) => {
      const partner = rows.find((row) => row.id === params.id);
      return partner
        ? response(200).json({ data: aPartnerDetail(partner) })
        : response(404).json({
            error: { code: "not_found", message: "Registro não encontrado.", field: null },
          });
    }),
  );
  return served;
}

export function serveFinanceWithoutSettlements() {
  server.use(
    http.get("/finance/settings", ({ response }) => response(200).json({ data: financeSettings() })),
    http.get("/purchases/{id}", ({ response }) => response(200).json({ data: aPurchase() })),
    http.get("/input-purchases/{id}", ({ response }) => response(200).json({ data: anInputPurchase() })),
    http.get("/sales", ({ response }) => response(200).json(pageOf([aSale()], 1))),
  );
}

export function lastQuery(served: Served): URLSearchParams {
  const query = served.queries.at(-1);
  if (!query) throw new Error("No request was made");
  return query;
}

export const activeCompany = aCompany();

export function renderPage(
  ui: ReactElement,
  {
    membership,
    company = activeCompany,
    searchParams = "",
    onUrlUpdate,
    queryClient,
    userId,
  }: {
    membership?: ActiveCompany["membership"];
    company?: ActiveCompany["company"];
    searchParams?: string;
    onUrlUpdate?: OnUrlUpdateFunction;
    queryClient?: QueryClient;
    userId?: string;
  } = {},
) {
  return renderInCompany(
    <NuqsTestingAdapter searchParams={searchParams} onUrlUpdate={onUrlUpdate} hasMemory>
      {ui}
    </NuqsTestingAdapter>,
    { company, userId, ...(membership ? { membership } : {}), ...(queryClient ? { queryClient } : {}) },
  );
}
