import { configure, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { aHarvest } from "@/test/factories";
import { restrictedTo } from "@/test/render";
import { setViewportWidth } from "@/test/match-media";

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

const SACK = 60_000;
const MARCO = "01960000-0000-7000-8000-0000000005a1";
const JOAO = "01960000-0000-7000-8000-0000000005a2";

function withOwners() {
  return aProductPosition({
    owners: [
      { group: "house", owner_id: null, owner_name: null, quantity: 1_000 * SACK },
      { group: "house", owner_id: MARCO, owner_name: "Marco Antonio Martins Ramos", quantity: 20_210 * SACK },
      { group: "third_party", owner_id: JOAO, owner_name: "João da Silva", quantity: 800 * SACK },
      { group: "third_party", owner_id: "01960000-0000-7000-8000-0000000005a3", owner_name: null, quantity: 1_200 * SACK },
    ],
    house_total: 21_210 * SACK,
    third_party_total: 2_000 * SACK,
    silo_total: 23_210 * SACK,
  });
}

function text(element: Element | null | undefined): string {
  return (element?.textContent ?? "").replace(/[  ]/g, " ");
}

describe("HarvestPositionPage: the owners", () => {
  it("groups the house and the third parties with their totals", async () => {
    serveHarvests([aHarvest()]);
    serveHarvestPosition(() => aHarvestPosition({ products: [withOwners()] }));
    renderPage(<HarvestPositionPage />);

    const table = await screen.findByRole("table", { name: "De quem é o grão de Soja no silo" });
    expect(within(table).getByRole("rowheader", { name: "Da casa" })).toHaveAttribute("scope", "rowgroup");
    expect(text(within(table).getByRole("rowheader", { name: "Total da casa" }).closest("tr"))).toBe(
      "Total da casa21.210,00 sc (1.272.600 kg)",
    );
    expect(text(within(table).getByRole("rowheader", { name: "Total de terceiros" }).closest("tr"))).toBe(
      "Total de terceiros2.000,00 sc (120.000 kg)",
    );
    expect(text(within(table).getByRole("rowheader", { name: "Total no silo" }).closest("tr"))).toBe(
      "Total no silo23.210,00 sc (1.392.600 kg)",
    );
    expect(within(table).getByRole("link", { name: "Estoque da companhia" })).toHaveAttribute(
      "href",
      `/estoque/saldos?produto=${POSITION_PRODUCT_ID}&dono=companhia&safra=${POSITION_HARVEST_ID}`,
    );
    expect(within(table).getByRole("link", { name: "João da Silva" })).toHaveAttribute(
      "href",
      `/estoque/saldos?produto=${POSITION_PRODUCT_ID}&dono=${JOAO}&safra=${POSITION_HARVEST_ID}`,
    );
    expect(within(table).getByText("Parceiro removido")).toBeInTheDocument();
    expect(screen.getByText("Da casa: a companhia e os sócios.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Mudar os sócios" })).toHaveAttribute("href", "/financeiro/configuracoes#socios");
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("tells the owner when no sócio was set", async () => {
    serveHarvests([aHarvest()]);
    serveHarvestPosition(() =>
      aHarvestPosition({
        products: [
          aProductPosition({
            owners: [
              { group: "house", owner_id: null, owner_name: null, quantity: 1_000 * SACK },
              { group: "third_party", owner_id: MARCO, owner_name: "Marco Antonio Martins Ramos", quantity: 20_210 * SACK },
            ],
            house_total: 1_000 * SACK,
            third_party_total: 20_210 * SACK,
            silo_total: 21_210 * SACK,
          }),
        ],
      }),
    );
    renderPage(<HarvestPositionPage />);

    expect(await screen.findByText("Da casa: a companhia e os sócios. Nenhum sócio informado.")).toBeInTheDocument();
  });

  it("replaces the owners with a line when the API hides them, without the owner's link", async () => {
    serveHarvests([aHarvest()]);
    serveHarvestPosition(() => aHarvestPosition());
    renderPage(<HarvestPositionPage />, { membership: restrictedTo("finance_report:read", "harvest:read") });

    expect(
      await screen.findByText("Quem tem grão no silo aparece para quem pode ver os saldos do estoque."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("table", { name: /De quem é o grão/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Mudar os sócios" })).not.toBeInTheDocument();
  });

  it("has no serious axe violation on a phone", async () => {
    setViewportWidth(360);
    serveHarvests([aHarvest()]);
    serveHarvestPosition(() => aHarvestPosition({ products: [withOwners()] }));
    renderPage(<HarvestPositionPage />);

    await screen.findByRole("table", { name: "De quem é o grão de Soja no silo" });
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });
});
