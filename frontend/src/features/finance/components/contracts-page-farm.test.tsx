import { configure, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { aCompany } from "@/test/factories";

import { aSaleContract } from "../test/factories";
import { lastQuery, renderPage, serveContracts } from "../test/helpers";
import { ContractsPage } from "./contracts-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

describe("ContractsPage on a farm", () => {
  it("asks only for sale contracts and draws no kind filter, coverage, or margin", async () => {
    const contracts = serveContracts(() => [aSaleContract({ partner_name: "Ana" })]);
    renderPage(<ContractsPage />, { company: aCompany({ kind: "farm" }), searchParams: "tipo=purchase" });

    await screen.findByRole("table", { name: "Lista de contratos de compra e venda" });
    expect(lastQuery(contracts).get("kind")).toBe("sale");
    expect(screen.queryByRole("columnheader", { name: "Cobertura" })).not.toBeInTheDocument();
    expect(screen.queryByRole("columnheader", { name: "Margem bruta" })).not.toBeInTheDocument();
    expect(screen.queryByText("Tipo")).not.toBeInTheDocument();
  });

  it("keeps the kind filter and the purchase contracts for a grain merchant", async () => {
    const contracts = serveContracts(() => [aSaleContract({ partner_name: "Ana" })]);
    renderPage(<ContractsPage />, { company: aCompany({ kind: "grain_merchant" }) });

    await screen.findByRole("table", { name: "Lista de contratos de compra e venda" });
    expect(lastQuery(contracts).get("kind")).toBeNull();
    expect(screen.getByRole("columnheader", { name: "Cobertura" })).toBeInTheDocument();
  });
});
