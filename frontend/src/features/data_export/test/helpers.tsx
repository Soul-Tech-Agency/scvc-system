import { HttpResponse } from "msw";
import { NuqsTestingAdapter, type OnUrlUpdateFunction } from "nuqs/adapters/testing";
import type { ReactElement } from "react";

import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderWithProviders } from "@/test/render";

import type { CompanyExportsPage } from "../api/company-exports";

export type Reply = CompanyExportsPage | { status: number; code: string; message: string } | "network";

export function serveExports(replies: Reply[]): URLSearchParams[] {
  const queries: URLSearchParams[] = [];
  server.use(
    http.get("/company-exports", ({ request, response }) => {
      queries.push(new URL(request.url).searchParams);
      const reply = replies[Math.min(queries.length - 1, replies.length - 1)];
      if (reply === "network") return HttpResponse.error();
      if ("status" in reply) {
        return HttpResponse.json(
          { error: { code: reply.code, message: reply.message, field: null } },
          { status: reply.status },
        );
      }
      return response(200).json(reply);
    }),
  );
  return queries;
}

export function renderExportsPage(
  ui: ReactElement,
  { searchParams = "", onUrlUpdate }: { searchParams?: string; onUrlUpdate?: OnUrlUpdateFunction } = {},
) {
  return renderWithProviders(
    <NuqsTestingAdapter searchParams={searchParams} onUrlUpdate={onUrlUpdate} hasMemory>
      {ui}
    </NuqsTestingAdapter>,
  );
}
