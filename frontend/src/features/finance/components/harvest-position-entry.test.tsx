import { screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { aHarvest } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { aHarvestPosition, serveHarvestPosition } from "../test/employee-payments";
import { farmCompany, renderPage, serveHarvests } from "../test/helpers";
import { HarvestPositionEntry } from "./harvest-position-entry";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });

describe("HarvestPositionEntry", () => {
  it("opens the farm's position for a farm, with no merchant call", async () => {
    serveHarvests([aHarvest()]);
    const merchant = serveHarvestPosition(() => aHarvestPosition());
    server.use(
      http.get("/farming/reports/harvest", ({ response }) =>
        response(500).json({ error: { code: "internal", message: "x", field: null } }),
      ),
      http.get("/contracts", ({ response }) =>
        response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } }),
      ),
    );
    renderPage(<HarvestPositionEntry />, { company: farmCompany, membership: restrictedTo("contract:read", "harvest:read") });
    expect(await screen.findByRole("group", { name: "Resumo da safra" })).toBeInTheDocument();
    expect(merchant.queries).toHaveLength(0);
  });

  it("keeps the grain merchant's position for a grain merchant", async () => {
    serveHarvests([aHarvest()]);
    serveHarvestPosition(() => aHarvestPosition());
    renderPage(<HarvestPositionEntry />);
    expect(await screen.findByRole("table", { name: "Resultado de Soja na safra Soja 2025/26" })).toBeInTheDocument();
    expect(screen.queryByRole("group", { name: "Resumo da safra" })).not.toBeInTheDocument();
  });
});
