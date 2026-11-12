import { screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import { aContract } from "../test/factories";
import { aTotalsGroup, serveContractsTotals } from "../test/contracts-totals";
import { renderPage, serveContracts } from "../test/helpers";
import { ContractsSummaryHome } from "./unsigned-contracts-card";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });

describe("Resumo without the attention slot", () => {
  beforeEach(() => {
    serveContractsTotals(() => ({ company_kind: "grain_merchant", groups: [aTotalsGroup()] }));
  });

  it("keeps the grid as it was: the contracts card and the totals, no partner card, no partner request", async () => {
    serveContracts(() => [aContract()], () => 3);
    const partnerReads: string[] = [];
    server.use(
      http.get("/partners", ({ request, response }) => {
        partnerReads.push(request.url);
        return response(200).json({ data: [], meta: { page: 1, per_page: 1, total: 0 } });
      }),
    );
    renderPage(<ContractsSummaryHome fallback={<p>redirecionando</p>} />);

    expect(await screen.findByText("3 contratos abertos sem via assinada")).toBeInTheDocument();
    expect(screen.queryByText(/sem CPF\/CNPJ/)).not.toBeInTheDocument();
    expect(screen.queryByText(/cadastro incompleto/i)).not.toBeInTheDocument();
    expect(partnerReads).toEqual([]);
  });
});
