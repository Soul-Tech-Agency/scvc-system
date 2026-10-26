import { configure, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { aHarvest } from "@/test/factories";
import { restrictedTo } from "@/test/render";

import { POSITION_HARVEST_ID, aHarvestPosition } from "../test/employee-payments";
import { renderPage, serveHarvests } from "../test/helpers";
import { CLOSING_ID, aClosing, serveClosings } from "../test/harvest-closings";
import { serveHarvestPosition } from "../test/employee-payments";
import { HarvestPositionPage } from "./harvest-position-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

describe("HarvestPositionPage and the closing", () => {
  it("offers Fechar safra to who may close an open harvest", async () => {
    serveHarvests([aHarvest()]);
    serveHarvestPosition(() => aHarvestPosition());
    serveClosings(() => []);
    const { unmount } = renderPage(<HarvestPositionPage />);
    expect(await screen.findByRole("link", { name: "Fechar safra" })).toHaveAttribute(
      "href",
      `/comercial/fechamentos-de-safra/novo?safra=${POSITION_HARVEST_ID}`,
    );
    unmount();

    renderPage(<HarvestPositionPage />, { membership: restrictedTo("finance_report:read", "harvest:read") });
    expect(await screen.findByRole("table", { name: "Resultado de Soja na safra Soja 2025/26" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Fechar safra" })).not.toBeInTheDocument();
  });

  it("marks a closed harvest and links its closing (AC-11, AC-15)", async () => {
    serveHarvests([aHarvest()]);
    serveHarvestPosition(() =>
      aHarvestPosition({ closing: { id: CLOSING_ID, closed_at: "2026-04-30T18:00:00Z", partial: true } }),
    );
    renderPage(<HarvestPositionPage />);
    expect(await screen.findByText("Safra fechada em 30/04/2026")).toBeInTheDocument();
    expect(screen.getByText("Os números desta página são de agora. O fechamento guarda os de 30/04/2026.")).toBeInTheDocument();
    expect(screen.getByText("Parcial")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver o fechamento" })).toHaveAttribute("href", `/comercial/fechamentos-de-safra/${CLOSING_ID}`);
    expect(screen.queryByRole("link", { name: "Fechar safra" })).not.toBeInTheDocument();
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("tells a harvest closed and reopened before", async () => {
    serveHarvests([aHarvest()]);
    serveHarvestPosition(() => aHarvestPosition());
    serveClosings(() => [aClosing({ status: "reopened" })]);
    renderPage(<HarvestPositionPage />);
    expect(await screen.findByText("Esta safra já foi fechada e reaberta antes.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver o histórico de fechamentos" })).toHaveAttribute(
      "href",
      `/comercial/fechamentos-de-safra/${CLOSING_ID}`,
    );
    expect(screen.getByRole("link", { name: "Fechar safra" })).toBeInTheDocument();
  });
});
