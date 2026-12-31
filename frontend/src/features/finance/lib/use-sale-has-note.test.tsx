import { QueryClientProvider } from "@tanstack/react-query";
import { renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { expect, it } from "vitest";

import { ActiveCompanyProvider } from "@/lib/account/active-company-context";
import { aCompany, anInvoice, anIssue } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { createTestQueryClient, restrictedTo } from "@/test/render";

import { useSaleHasNote } from "./use-sale-has-note";

function wrapperWith(client = createTestQueryClient()) {
  return function Wrapper({ children }: { children: ReactNode }) {
    return (
      <QueryClientProvider client={client}>
        <ActiveCompanyProvider value={{ company: aCompany(), membership: restrictedTo("invoice:read") }}>
          {children}
        </ActiveCompanyProvider>
      </QueryClientProvider>
    );
  };
}

it.each([
  ["an authorized note", "production", "authorized", true],
  ["a note SEFAZ still has", "production", "processing", true],
  ["a rejected note", "production", "rejected", false],
  ["an authorized test note", "homologation", "authorized", false],
  ["a test note SEFAZ still has", "homologation", "processing", false],
])("with %s, says whether the sale has one", async (_name, environment, status, expected) => {
  server.use(
    http.get("/invoices", ({ response }) =>
      response(200).json({
        data: [anInvoice({ issue: anIssue({ environment, status }) })],
        meta: { page: 1, per_page: 100, total: 1 },
      }),
    ),
  );
  const { result } = renderHook(() => useSaleHasNote("s1"), { wrapper: wrapperWith() });
  await waitFor(() => expect(result.current).toBe(expected));
});
