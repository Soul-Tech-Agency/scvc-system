import { QueryClientProvider, type QueryClient } from "@tanstack/react-query";
import { act, renderHook } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it } from "vitest";

import { aChargeProfile, aRunData, aRunSummary } from "@/test/payroll/factories";
import { aValidatedImport, serveChargeProfiles, serveImport, serveRunEntry, serveRuns } from "@/test/payroll/handlers";
import { createTestQueryClient } from "@/test/render";

import { useConfirmChargeProfile, useCreateChargeProfile, useSupersedeChargeProfile } from "./charge-profiles";
import { useCommitImport } from "./imports";
import { chargeKeys, provisionKeys } from "./keys";
import { useCorrectRun, useRecordRun, useReverseRun } from "./runs";

type Write = { mutateAsync: (input: unknown) => Promise<unknown> };

const TOTALS = { earnings: 100, deductions: 0, net: 100 };
const PROFILE_BODY = {
  employer_type: "rural_individual",
  tax_regime: "rural_individual",
  fpas: "604",
  employer_inss_rate: 0,
  rat_rate: 0,
  fap_factor: 10_000,
  fgts_rate: 800,
  fgts_rounding: "truncate",
  inss_substitution: "funrural",
  third_parties: [{ entity: "incra", rate: 20 }],
  notes: null,
};

function seeded(): QueryClient {
  const queryClient = createTestQueryClient();
  queryClient.setQueryData(provisionKeys.list("2026-10-01"), []);
  queryClient.setQueryData(provisionKeys.statement("e1", "2026-01-01", "2026-10-01"), []);
  queryClient.setQueryData(chargeKeys.month("2026-10-01"), {});
  return queryClient;
}

function stale(queryClient: QueryClient) {
  return [
    queryClient.getQueryState(provisionKeys.list("2026-10-01"))?.isInvalidated,
    queryClient.getQueryState(provisionKeys.statement("e1", "2026-01-01", "2026-10-01"))?.isInvalidated,
    queryClient.getQueryState(chargeKeys.month("2026-10-01"))?.isInvalidated,
  ];
}

function wrapperOf(queryClient: QueryClient) {
  return function Wrapper({ children }: { children: ReactNode }) {
    return <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>;
  };
}

describe("writes that change the derived figures", () => {
  it.each([
    [
      "record a run",
      () => serveRunEntry(),
      () => useRecordRun(),
      { competence: "2026-10-01", run_type: "monthly", label: null, reported: TOTALS, employees: [] },
    ],
    [
      "correct a run",
      () => serveRunEntry({ run: aRunData() }),
      () => useCorrectRun(),
      { id: aRunData().id, body: { base_number: 1, reason: "x", reported: TOTALS, employees: [] } },
    ],
    [
      "reverse a run",
      () => serveRuns([aRunSummary()]),
      () => useReverseRun(),
      { id: aRunSummary().id, body: { base_number: 1, reason: "x" } },
    ],
    [
      "commit an import",
      () => serveImport(aValidatedImport()),
      () => useCommitImport(),
      { id: aValidatedImport().data.id, body: { reported: TOTALS } },
    ],
    [
      "create a charge profile",
      () => serveChargeProfiles([aChargeProfile()]),
      () => useCreateChargeProfile(),
      { ...PROFILE_BODY, valid_from: "2027-01-01" },
    ],
    [
      "supersede a charge profile",
      () => serveChargeProfiles([aChargeProfile()]),
      () => useSupersedeChargeProfile(),
      { id: aChargeProfile().id, body: PROFILE_BODY },
    ],
    [
      "confirm a charge profile",
      () => serveChargeProfiles([aChargeProfile()]),
      () => useConfirmChargeProfile(),
      aChargeProfile().id,
    ],
  ] as const)("marks provisions and charges stale after: %s", async (_name, serve, useWrite, variables) => {
    serve();
    const queryClient = seeded();
    const { result } = renderHook(() => useWrite() as Write, { wrapper: wrapperOf(queryClient) });
    expect(stale(queryClient)).toEqual([false, false, false]);

    await act(async () => {
      await result.current.mutateAsync(variables);
    });

    expect(stale(queryClient)).toEqual([true, true, true]);
  });
});
