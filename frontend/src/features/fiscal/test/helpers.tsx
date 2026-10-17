import type { QueryClient } from "@tanstack/react-query";
import { NuqsTestingAdapter, type OnUrlUpdateFunction } from "nuqs/adapters/testing";
import type { ReactElement } from "react";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import { accountKeys } from "@/lib/account/keys";
import { aCompany, aUser } from "@/test/factories";
import { createTestQueryClient, renderInCompany } from "@/test/render";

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
    queryClient,
  }: {
    membership?: ActiveCompany["membership"];
    company?: ActiveCompany["company"];
    searchParams?: string;
    onUrlUpdate?: OnUrlUpdateFunction;
    queryClient?: QueryClient;
  } = {},
) {
  return renderInCompany(
    <NuqsTestingAdapter searchParams={searchParams} onUrlUpdate={onUrlUpdate} hasMemory>
      {ui}
    </NuqsTestingAdapter>,
    { company, ...(membership ? { membership } : {}), ...(queryClient ? { queryClient } : {}) },
  );
}

export function meQueryClient(): QueryClient {
  const queryClient = createTestQueryClient();
  queryClient.setQueryData(accountKeys.me(), aUser());
  return queryClient;
}
