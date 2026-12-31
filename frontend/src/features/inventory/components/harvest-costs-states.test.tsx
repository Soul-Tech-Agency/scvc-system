import { configure, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { aCompany, aHarvest, errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { renderPage } from "../test/helpers";
import { HarvestCostsPage } from "./harvest-costs-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const harvest = aHarvest({ id: "h1" });
const item = (overrides: Record<string, unknown> = {}) => ({
  product_id: "d1",
  product_name: "Diesel S10",
  category: "fuel",
  subcategory: "diesel_s10",
  unit: "liter",
  quantity: 1_200_000,
  cost: 732_000,
  ...overrides,
});

function serveCosts(items = [item()], total = 732_000) {
  server.use(
    http.get("/harvests/{id}", ({ response }) => response(200).json({ data: harvest })),
    http.get("/harvests/{id}/costs", ({ response }) =>
      response(200).json({ data: { harvest_id: "h1", items, total } }),
    ),
  );
}

describe("HarvestCostsPage states and math", () => {
  beforeEach(() => resetNavigation());

  it("shows the API's total even when it is not the sum of the rows", async () => {
    serveCosts([item({ cost: 100 }), item({ product_id: "u1", product_name: "Ureia 46%", cost: 250 })], 1_000_000);
    renderPage(<HarvestCostsPage id="h1" />);

    const table = await screen.findByRole("table", { name: "Insumos usados na safra Soja 2025/26" });
    const footer = within(table).getAllByRole("row").at(-1);
    expect(footer).toHaveTextContent("Total");
    expect(footer).not.toHaveTextContent("R$ 3,50");
    expect(screen.getAllByText("R$ 10.000,00")).toHaveLength(2);
  });

  it("writes a cost of zero as R$ 0,00 for a product entered with no cost", async () => {
    serveCosts([item({ cost: 0 })], 0);
    renderPage(<HarvestCostsPage id="h1" />);

    const row = within(await screen.findByRole("table")).getAllByRole("row")[1];
    expect(row).toHaveTextContent("R$ 0,00");
  });

  it("shows kilos, liters, and units in the unit of each item", async () => {
    serveCosts(
      [
        item(),
        item({ product_id: "u1", product_name: "Ureia 46%", category: "fertilizer", subcategory: "urea", unit: "kilogram", quantity: 5_000_000, cost: 1_100_000 }),
        item({ product_id: "s1", product_name: "Semente de milho", category: "seed", subcategory: "corn", unit: "unit", quantity: 40, cost: 124_000 }),
      ],
      1_956_000,
    );
    renderPage(<HarvestCostsPage id="h1" />);

    const rows = within(await screen.findByRole("table")).getAllByRole("row");
    expect(rows[1]).toHaveTextContent("1.200 L");
    expect(rows[2]).toHaveTextContent("5.000 kg");
    expect(rows[3]).toHaveTextContent("40 un");
  });

  it("keeps the product as text without movement:read", async () => {
    serveCosts();
    renderPage(<HarvestCostsPage id="h1" />, { membership: restrictedTo("harvest:read") });

    expect(await screen.findByText("Diesel S10")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Diesel S10" })).toBeNull();
    expect(screen.queryByRole("link", { name: "Registrar uso" })).toBeNull();
  });

  it("shows the API's error with a retry", async () => {
    let calls = 0;
    server.use(
      http.get("/harvests/{id}", ({ response }) => response(200).json({ data: harvest })),
      http.get("/harvests/{id}/costs", ({ response }) => {
        calls += 1;
        return calls === 1
          ? response(500).json(errorBody("internal", "Erro interno. Tente novamente."))
          : response(200).json({ data: { harvest_id: "h1", items: [item()], total: 732_000 } });
      }),
    );
    renderPage(<HarvestCostsPage id="h1" />);

    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));

    expect(await screen.findByRole("table")).toBeInTheDocument();
  });

  it("shows the forbidden state without harvest:read", () => {
    renderPage(<HarvestCostsPage id="h1" />, { membership: restrictedTo("movement:read") });

    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("shows the items and the total as list rows on a phone", async () => {
    setViewportWidth(360);
    serveCosts();
    renderPage(<HarvestCostsPage id="h1" />);

    const list = await screen.findByRole("list", { name: "Insumos usados na safra Soja 2025/26" });
    const items = within(list).getAllByRole("listitem");
    expect(items[0]).toHaveTextContent("Diesel S10");
    expect(items[0]).toHaveTextContent("1.200 L");
    expect(items[0]).toHaveTextContent("R$ 7.320,00");
    expect(items.at(-1)).toHaveTextContent("Total");
    expect(items.at(-1)).toHaveTextContent("R$ 7.320,00");
  });
});

describe("HarvestCostsPage on a farm, where defensivo and fertilizante leave by an application", () => {
  const FARM_TEXT =
    "Quando você registrar uma aplicação no talhão, ou uma saída ou perda de outro insumo dizendo que foi usado nesta safra, o custo aparece aqui.";
  const MERCHANT_TEXT =
    "Quando você registrar uma saída ou uma perda de insumo dizendo que foi usado nesta safra, o custo aparece aqui.";
  const farm = aCompany({ kind: "farm" });

  beforeEach(() => resetNavigation());

  it("asks for an application when nothing was used, and keeps the exit for the other products", async () => {
    serveCosts([], 0);
    renderPage(<HarvestCostsPage id="h1" />, { company: farm });

    expect(await screen.findByText(FARM_TEXT)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Registrar aplicação" })).toHaveAttribute("href", "/lavoura/aplicacoes/nova");
    expect(screen.getByRole("link", { name: "Registrar uso" })).toBeInTheDocument();
  });

  it("offers no application to who can't register one", async () => {
    serveCosts([], 0);
    renderPage(<HarvestCostsPage id="h1" />, {
      company: farm,
      membership: restrictedTo("harvest:read", "stock_entry_exit:create"),
    });

    expect(await screen.findByText(FARM_TEXT)).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Registrar aplicação" })).toBeNull();
    expect(screen.getAllByRole("link", { name: "Registrar uso" })).toHaveLength(2);
  });

  it.each([
    ["talhões", "product:read"],
    ["produtos", "field:read"],
  ])("offers no application to who can't see the %s its form asks for", async (_missing, permission) => {
    serveCosts([], 0);
    renderPage(<HarvestCostsPage id="h1" />, {
      company: farm,
      membership: restrictedTo("harvest:read", "field_application:create", permission),
    });

    expect(await screen.findByText(FARM_TEXT)).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Registrar aplicação" })).toBeNull();
  });

  it("says under the table that the applications count", async () => {
    serveCosts();
    renderPage(<HarvestCostsPage id="h1" />, { company: farm });

    expect(await screen.findByText(/As aplicações nos talhões entram aqui; as canceladas não\.$/)).toBeInTheDocument();
  });

  it.each([
    ["a computer", 1280],
    ["a phone", 360],
  ])("goes to the cost of each talhão of this harvest on %s", async (_, width) => {
    setViewportWidth(width);
    serveCosts();
    renderPage(<HarvestCostsPage id="h1" />, { company: farm });

    const link = await screen.findByRole("link", { name: "Ver o custo por talhão" });
    expect(link).toHaveAttribute("href", "/lavoura/comparacao?safra=h1");
    expect(screen.getByText(/as canceladas não\.$/).nextElementSibling).toBe(link);
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it.each([
    ["who can't see the costs of the fields", { company: farm, membership: restrictedTo("harvest:read") }],
    ["a cerealista", {}],
  ])("has no link to the talhões for %s", async (_, options) => {
    serveCosts();
    renderPage(<HarvestCostsPage id="h1" />, options);

    expect(await screen.findByText(/^Saídas e perdas marcadas como usadas nesta safra/)).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ver o custo por talhão" })).toBeNull();
  });

  it("speaks of no application to a cerealista", async () => {
    serveCosts([], 0);
    renderPage(<HarvestCostsPage id="h1" />);

    expect(await screen.findByText(MERCHANT_TEXT)).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Registrar aplicação" })).toBeNull();
  });
});
