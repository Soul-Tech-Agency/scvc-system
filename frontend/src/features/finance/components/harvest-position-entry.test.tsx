import { screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { aHarvest } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router, setLocation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { farmCompany, renderPage, serveHarvests } from "../test/helpers";
import { HarvestPositionEntry } from "./harvest-position-entry";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });

const HARVEST_ID = "01960000-0000-7000-8000-0000000000d1";
const PATH = "/comercial/posicao-da-safra";

beforeEach(() => resetNavigation());

describe("HarvestPositionEntry", () => {
  it("opens the farm's position for a farm", async () => {
    serveHarvests([aHarvest()]);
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
    expect(router.replace).not.toHaveBeenCalledWith(expect.stringMatching(/^\/estoque\/safras/));
  });

  it.each([
    ["the harvest of the address", `safra=${HARVEST_ID}`, `/estoque/safras/${HARVEST_ID}`],
    ["Safras without a harvest", "", "/estoque/safras"],
    ["Safras when the harvest is not an id", "safra=../../membros", "/estoque/safras"],
  ])("takes a grain merchant to %s", async (_name, search, target) => {
    setLocation(PATH, search);
    renderPage(<HarvestPositionEntry />);

    await waitFor(() => expect(router.replace).toHaveBeenCalledWith(target));
    expect(screen.queryByRole("group", { name: "Resumo da safra" })).not.toBeInTheDocument();
  });

  it("asks for no balance at a cerealista when the company is a grain merchant", async () => {
    const asked = vi.fn();
    server.use(
      http.get("/stock-balances/at-grain-merchants", ({ response }) => {
        asked();
        return response(200).json({ data: { lines: [], quantity: 0 } });
      }),
    );
    setLocation(PATH, `safra=${HARVEST_ID}`);
    renderPage(<HarvestPositionEntry />, { searchParams: `?safra=${HARVEST_ID}` });

    await waitFor(() => expect(router.replace).toHaveBeenCalled());
    expect(screen.queryByRole("heading", { name: "Saldo na cerealista" })).not.toBeInTheDocument();
    expect(asked).not.toHaveBeenCalled();
  });

  it("takes a grain merchant's member who reads no harvest to Safras, where the closings are", async () => {
    setLocation(PATH, `safra=${HARVEST_ID}`);
    renderPage(<HarvestPositionEntry />, { membership: restrictedTo("finance_report:read") });

    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/estoque/safras"));
  });
});
