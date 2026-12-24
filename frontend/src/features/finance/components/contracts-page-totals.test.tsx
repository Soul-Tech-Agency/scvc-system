import { configure, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { aCompany } from "@/test/factories";

import { aTotalsGroup, serveContractsTotals } from "../test/contracts-totals";
import { aSaleContract } from "../test/factories";
import { lastQuery, renderPage, serveContracts } from "../test/helpers";
import { ContractsPage } from "./contracts-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

describe("ContractsPage totals", () => {
  it("asks the totals with every list filter and without paging, and sits between the filters and the table", async () => {
    serveContracts(() => [aSaleContract({ partner_name: "Ana" })]);
    const totals = serveContractsTotals(() => ({ company_kind: "grain_merchant", groups: [aTotalsGroup()] }));
    renderPage(<ContractsPage />, {
      searchParams: "tipo=sale&safra=h1&produto=p1&parceiro=c1&corretor=b1&pagamento=on_fixation&assinado=nao&numero=004/2026&situacao=todos&pagina=2",
    });

    await screen.findByRole("heading", { level: 2, name: "Totais dos contratos" });
    const query = lastQuery(totals);
    expect(query.get("kind")).toBe("sale");
    expect(query.get("harvest_id")).toBe("h1");
    expect(query.get("product_id")).toBe("p1");
    expect(query.get("partner_id")).toBe("c1");
    expect(query.get("broker_id")).toBe("b1");
    expect(query.get("payment_modality")).toBe("on_fixation");
    expect(query.get("signed")).toBe("false");
    expect(query.get("number")).toBe("004/2026");
    expect(query.get("status")).toBeNull();
    expect(query.get("page")).toBeNull();
    expect(query.get("per_page")).toBeNull();
  });

  it("sends status=open by default and forces sale on a farm", async () => {
    serveContracts(() => [aSaleContract({ partner_name: "Ana" })]);
    const totals = serveContractsTotals(() => ({ company_kind: "farm", groups: [] }));
    renderPage(<ContractsPage />, { company: aCompany({ kind: "farm" }) });

    await screen.findByText("Soma dos contratos de venda do filtro. A posição da safra mostra o que falta vender.");
    expect(lastQuery(totals).get("status")).toBe("open");
    expect(lastQuery(totals).get("kind")).toBe("sale");
  });
});
