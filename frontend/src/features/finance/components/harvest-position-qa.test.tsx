import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { aHarvest } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import {
  POSITION_HARVEST_ID,
  POSITION_PRODUCT_ID,
  aHarvestPosition,
  aProductPosition,
  serveHarvestPosition,
} from "../test/employee-payments";
import { renderPage, serveHarvests } from "../test/helpers";
import { HarvestPositionPage } from "./harvest-position-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const GONE_ID = "01960000-0000-7000-8000-0000000000f9";
const ANNOUNCED = "Posição de Soja 2025/26 carregada.";

function text(element: Element | null | undefined): string {
  return (element?.textContent ?? "").replace(/ /g, " ");
}

describe("HarvestPositionPage QA", () => {
  it("reads Coberto when the sales are exactly covered", async () => {
    serveHarvests([aHarvest()]);
    serveHarvestPosition(() => aHarvestPosition({ products: [aProductPosition({ uncovered: 0, to_receive: 60_000_000 })] }));
    renderPage(<HarvestPositionPage />);
    expect(await screen.findByText("Coberto")).toBeInTheDocument();
    expect(screen.getByText("2.000,00 − (1.000,00 + 1.000,00) = 0,00 sc")).toBeInTheDocument();
  });

  it("shows the harvest totals with two products and leaves out No silo without owners", async () => {
    serveHarvests([aHarvest()]);
    serveHarvestPosition(() =>
      aHarvestPosition({
        products: [
          aProductPosition({ product_name: "Soja convencional" }),
          aProductPosition({ product_id: "01960000-0000-7000-8000-0000000000d2", product_name: "Soja transgênica" }),
        ],
        totals: { bought: 420_000_000, sold: 330_000_000, owing_total: null, silo_total: null },
      }),
    );
    renderPage(<HarvestPositionPage />);
    const total = await screen.findByRole("region", { name: "Total da safra" });
    expect(text(total)).toContain("Comprado 7.000,00 sc");
    expect(text(total)).toContain("Vendido 5.500,00 sc");
    expect(text(total)).not.toContain("No silo");
    expect(screen.getByRole("heading", { level: 2, name: "Soja convencional" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 2, name: "Soja transgênica" })).toBeInTheDocument();
  });

  it("links the unpriced grain to the pending purchases only with purchase:read", async () => {
    serveHarvests([aHarvest()]);
    serveHarvestPosition(() => aHarvestPosition({ products: [aProductPosition({ bought_unpriced: 12_000_000 })] }));
    renderPage(<HarvestPositionPage />, {
      membership: restrictedTo("finance_report:read", "harvest:read", "stock_balance:read"),
    });
    expect(await screen.findByText("200,00 sc sem preço, fora da média")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ver compras sem preço" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "A entregar em contratos de venda" })).not.toBeInTheDocument();
  });

  it("links the unpriced grain to the filtered purchases list", async () => {
    serveHarvests([aHarvest()]);
    serveHarvestPosition(() => aHarvestPosition({ products: [aProductPosition({ bought_unpriced: 12_000_000 })] }));
    renderPage(<HarvestPositionPage />);
    expect(await screen.findByRole("link", { name: "Ver compras sem preço" })).toHaveAttribute(
      "href",
      `/comercial/compras?safra=${POSITION_HARVEST_ID}&produto=${POSITION_PRODUCT_ID}&situacao=pending&periodo=todos`,
    );
  });

  it("drops the harvest from the URL from the not-found state", async () => {
    serveHarvests([aHarvest(), aHarvest({ id: GONE_ID, name: "Soja 2024/25" })]);
    server.use(
      http.get("/finance/reports/harvest-position", ({ request, response }) =>
        new URL(request.url).searchParams.get("harvest_id") === GONE_ID
          ? response(404).json({ error: { code: "not_found", message: "Registro não encontrado.", field: null } })
          : response(200).json({ data: aHarvestPosition() }),
      ),
    );
    renderPage(<HarvestPositionPage />, { searchParams: `?safra=${GONE_ID}` });
    expect(await screen.findByRole("heading", { name: "Safra não encontrada" })).toBeInTheDocument();
    expect(await seriousAxeViolations(document.body)).toEqual([]);
    await userEvent.click(screen.getByRole("button", { name: "Escolher outra safra" }));
    expect(await screen.findByRole("table", { name: "Resultado de Soja na safra Soja 2025/26" })).toBeInTheDocument();
  });

  it("keeps the figures and shows a toast when Atualizar fails", async () => {
    serveHarvests([aHarvest()]);
    serveHarvestPosition(() => aHarvestPosition());
    const error = vi.spyOn(notify, "error");
    renderPage(<HarvestPositionPage />);
    await screen.findByRole("table", { name: "Resultado de Soja na safra Soja 2025/26" });
    server.use(http.get("/finance/reports/harvest-position", () => HttpResponse.error()));
    await userEvent.click(screen.getByRole("button", { name: "Atualizar" }));
    await waitFor(() =>
      expect(error).toHaveBeenCalledWith("Sem conexão com o servidor. Confira a internet e tente de novo."),
    );
    expect(screen.getByRole("table", { name: "Resultado de Soja na safra Soja 2025/26" })).toBeInTheDocument();
  });

  it("announces Atualizar once and not again on a background refetch", async () => {
    serveHarvests([aHarvest()]);
    const position = serveHarvestPosition(() => aHarvestPosition());
    const { queryClient } = renderPage(<HarvestPositionPage />);
    await screen.findByRole("table", { name: "Resultado de Soja na safra Soja 2025/26" });
    await userEvent.click(screen.getByRole("button", { name: "Atualizar" }));
    const status = await screen.findByText(ANNOUNCED);

    const announcements: string[] = [];
    const observer = new MutationObserver(() => {
      if (status.textContent) announcements.push(status.textContent);
    });
    observer.observe(status, { childList: true, characterData: true, subtree: true });
    const reads = position.queries.length;
    await queryClient.refetchQueries({ type: "active" });
    expect(position.queries.length).toBeGreaterThan(reads);
    await waitFor(() => expect(screen.getByRole("button", { name: "Atualizar" })).toBeEnabled());
    observer.disconnect();
    expect(announcements).toEqual([]);
  });

  it("has no serious axe violations with unpriced grain, a loss, and the hidden owners line", async () => {
    serveHarvests([aHarvest()]);
    serveHarvestPosition(() =>
      aHarvestPosition({
        products: [
          aProductPosition({
            bought_unpriced: 12_000_000,
            sold_unpriced: 18_000_000,
            average_sale_price: 11_000,
            gain_per_sack: -550,
            gross_result: -1_650_000,
            uncovered: -30_000_000,
          }),
        ],
      }),
    );
    renderPage(<HarvestPositionPage />, {
      membership: restrictedTo("finance_report:read", "harvest:read", "purchase:read", "sale:read", "contract:read"),
    });
    const result = await screen.findByRole("table", { name: "Resultado de Soja na safra Soja 2025/26" });
    expect(within(result).getByText("Prejuízo")).toBeInTheDocument();
    expect(screen.getByText("Quem tem grão no silo aparece para quem pode ver os saldos do estoque.")).toBeInTheDocument();
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("has no serious axe violations in the empty and not-found states", async () => {
    serveHarvests([aHarvest()]);
    serveHarvestPosition(() => aHarvestPosition({ products: [] }));
    const { unmount } = renderPage(<HarvestPositionPage />);
    await screen.findByRole("heading", { name: "Nada nesta safra ainda" });
    expect(await seriousAxeViolations(document.body)).toEqual([]);
    unmount();
  });
});
