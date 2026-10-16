import { NuqsTestingAdapter, type OnUrlUpdateFunction } from "nuqs/adapters/testing";
import type { ReactElement } from "react";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import { aCompany } from "@/test/factories";
import { renderInCompany } from "@/test/render";

export type Served = { queries: URLSearchParams[]; bodies: unknown[] };

export function served(): Served {
  return { queries: [], bodies: [] };
}

export function lastQuery(record: Served): URLSearchParams {
  const query = record.queries.at(-1);
  if (!query) throw new Error("No request was made");
  return query;
}

export function lastBody(record: Served): unknown {
  if (record.bodies.length === 0) throw new Error("No body was sent");
  return record.bodies.at(-1);
}

export const activeCompany = aCompany();

export function renderPage(
  ui: ReactElement,
  {
    membership,
    company = activeCompany,
    searchParams = "",
    onUrlUpdate,
  }: {
    membership?: ActiveCompany["membership"];
    company?: ActiveCompany["company"];
    searchParams?: string;
    onUrlUpdate?: OnUrlUpdateFunction;
  } = {},
) {
  return renderInCompany(
    <NuqsTestingAdapter searchParams={searchParams} onUrlUpdate={onUrlUpdate} hasMemory>
      {ui}
    </NuqsTestingAdapter>,
    { company, ...(membership ? { membership } : {}) },
  );
}
