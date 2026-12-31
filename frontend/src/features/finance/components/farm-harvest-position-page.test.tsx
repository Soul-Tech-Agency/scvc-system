import { configure, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import type { components } from "@/lib/api/schema";
import { seriousAxeViolations } from "@/test/axe";
import { aHarvest } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { setViewportWidth } from "@/test/match-media";
import { restrictedTo } from "@/test/render";

import { aContract, aContractByValue, sacks } from "../test/factories";
import { farmCompany, renderPage, serveHarvests } from "../test/helpers";
import { FARM_POSITION_TEXTS, FarmHarvestPositionPage, closedShortText, excessText } from "./farm-harvest-position-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type Report = components["schemas"]["HarvestComparisonData"];

const HARVEST = "01960000-0000-7000-8000-0000000000f1";

function aRow(plantingId: string, hundredths: number | null): Report["rows"][number] {
  return {
    field_id: `f-${plantingId}`,
    field_name: "Talhão A",
    planting_id: plantingId,
    property_name: "Paraúna",
    cost_per_alqueire_mineiro: null,
    cost_per_alqueire_paulista: null,
    cost_per_hectare: null,
    cost_per_sack: null,
    final_grams: 0,
    net_grams: 0,
    planted_area_m2: 1_000_000,
    sacks: hundredths,
    sacks_per_alqueire_mineiro: null,
    sacks_per_alqueire_paulista: null,
    sacks_per_hectare: null,
    total: 0,
  };
}

function aReport(rows: Report["rows"]): Report {
  return {
    crop: "soybean",
    harvest_id: HARVEST,
    harvest_name: "Soja 2025/26",
    interest_total: 0,
    rows,
    season: null,
    applications_total: 0,
    general_expenses: 0,
    payroll_hidden: false,
    used_outside_fields: 0,
    totals: rows[0] ? { ...rows[0], sacks: 0 } : aRow("t", 0),
  } as Report;
}

const AC9_REPORT = aReport([aRow("p1", 700_000), aRow("p2", 500_000)]);
const AC9_CONTRACTS = [
  aContract({ id: "c4", kind: "sale", number: "004/2026", partner_name: "Empresa B", quantity: sacks(5000), pricing: "fixed", fixed: 0 }),
  aContract({
    id: "c5",
    kind: "sale",
    number: "005/2026",
    partner_name: "Empresa C",
    quantity: sacks(3000),
    pricing: "to_be_fixed",
    fixed: sacks(1000),
  }),
];

const DELIVERED_CONTRACTS = [
  aContract({
    id: "c4",
    kind: "sale",
    number: "004/2026",
    partner_name: "Empresa B",
    quantity: sacks(5000),
    delivered: sacks(2000),
  }),
  aContract({
    id: "c5",
    kind: "sale",
    number: "005/2026",
    partner_name: "Empresa C",
    quantity: sacks(3000),
    delivered: sacks(2500),
    status: "closed",
    closed_at: "2026-04-02T13:00:00Z",
  }),
];

function serve({ report = AC9_REPORT, contracts = AC9_CONTRACTS }: { report?: Report; contracts?: typeof AC9_CONTRACTS } = {}) {
  serveHarvests([aHarvest()]);
  const reads = { report: [] as URLSearchParams[], contracts: [] as URLSearchParams[] };
  server.use(
    http.get("/stock-balances/at-grain-merchants", ({ response }) =>
      response(200).json({ data: { lines: [], quantity: 0 } }),
    ),
    http.get("/farming/reports/harvest", ({ request, response }) => {
      reads.report.push(new URL(request.url).searchParams);
      return response(200).json({ data: report });
    }),
    http.get("/contracts", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      reads.contracts.push(query);
      return response(200).json({ data: contracts, meta: { page: 1, per_page: 100, total: contracts.length } });
    }),
  );
  return reads;
}

const render = (membership = restrictedTo("field_cost:read", "contract:read", "harvest:read")) =>
  renderPage(<FarmHarvestPositionPage />, { membership, company: farmCompany });

function figure(name: string): HTMLElement {
  return screen.getByRole("group", { name });
}

describe("FarmHarvestPositionPage", () => {
  it("tells delivered from to deliver and keeps the closed contract's rest apart (#114 AC-1, AC-3, AC-7, AC-8, AC-9)", async () => {
    const reads = serve({ contracts: DELIVERED_CONTRACTS });
    render();

    await screen.findByRole("table", { name: "Contratos de venda desta safra" });
    expect(figure("Entregue")).toHaveTextContent(/4\.500,00\s*sc/);
    expect(figure("Entregue")).toHaveTextContent("vendas lançadas nos contratos");
    expect(figure("A entregar")).toHaveTextContent(/3\.000,00\s*sc/);
    expect(figure("A entregar")).toHaveTextContent("contratos abertos");
    expect(figure("Produzido")).toHaveTextContent(/12\.000,00\s*sc/);
    expect(figure("Vendido em contrato")).toHaveTextContent(/8\.000,00\s*sc/);
    expect(figure("Fixado")).toHaveTextContent(/8\.000,00\s*sc/);
    expect(figure("A vender")).toHaveTextContent(/4\.000,00\s*sc/);
    expect(screen.getByText("Encerrado sem entregar: 500,00 sacas")).toBeInTheDocument();
    expect(
      screen.getByText(
        "Cargas que saíram direto da cerealista só entram em «Entregue» quando a venda é lançada nesta fazenda.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Quanto você colheu, quanto já vendeu em contrato, quanto já entregou e quanto falta entregar e vender.",
      ),
    ).toBeInTheDocument();
    expect([...(reads.contracts[0]?.keys() ?? [])].sort()).toEqual(["harvest_id", "kind", "page", "per_page"]);
    expect(closedShortText(sacks(500))).toBe("Encerrado sem entregar: 500,00 sacas");
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("shows each contract's delivered and to deliver, and marks the closed one (#114 AC-4)", async () => {
    serve({ contracts: DELIVERED_CONTRACTS });
    render();

    const table = await screen.findByRole("table", { name: "Contratos de venda desta safra" });
    expect(within(table).getAllByRole("columnheader").map((header) => header.textContent)).toEqual([
      "Comprador",
      "Contrato",
      "Quantidade",
      "Entregue",
      "A entregar",
      "Fixado",
    ]);
    const [, open, closed] = within(table).getAllByRole("row");
    const openCells = within(open!).getAllByRole("cell");
    const closedCells = within(closed!).getAllByRole("cell");
    expect(openCells[3]).toHaveTextContent(/^2\.000,00\s*sc$/);
    expect(openCells[4]).toHaveTextContent(/^3\.000,00\s*sc$/);
    expect(within(open!).queryByText("Encerrado")).not.toBeInTheDocument();
    expect(closedCells[1]).toHaveTextContent("Encerrado");
    expect(closedCells[3]).toHaveTextContent(/^2\.500,00\s*sc$/);
    expect(within(closedCells[4]!).getByText("—")).toBeInTheDocument();
    expect(closedCells[4]).not.toHaveTextContent("sc");

    const items = within(screen.getByRole("list", { name: "Contratos de venda desta safra" })).getAllByRole("listitem");
    expect(items[0]).toHaveTextContent(/Entregue2\.000,00\s*sc/);
    expect(items[0]).toHaveTextContent(/A entregar3\.000,00\s*sc/);
    expect(items[1]).toHaveTextContent("Encerrado");
    expect(items[1]).toHaveTextContent(/A entregar—/);
  });

  it.each([
    [299, null],
    [300, "Encerrado sem entregar: 0,01 sacas"],
  ])("draws a closed rest of %i g only when it reads above 0,00 (#114)", async (missing, line) => {
    const quantity = sacks(100);
    serve({ contracts: [aContract({ id: "c6", kind: "sale", quantity, delivered: quantity - missing, status: "closed" })] });
    render();

    await screen.findByRole("table", { name: "Contratos de venda desta safra" });
    expect(screen.queryByText(/Encerrado sem entregar/)?.textContent ?? null).toBe(line);
  });

  it("counts what a contract by value delivered and shows the rest in reais (#149 AC-8)", async () => {
    const byValue = aContractByValue({
      id: "c7",
      kind: "sale",
      partner_name: "Empresa D",
      pricing: "fixed",
      price_per_sack: 12_000,
      premium: null,
      delivered: sacks(300),
      unpriced_delivered: 0,
    });
    serve({ contracts: [DELIVERED_CONTRACTS[0]!, byValue] });
    render();

    const table = await screen.findByRole("table", { name: "Contratos de venda desta safra" });
    expect(figure("Vendido em contrato")).toHaveTextContent(/5\.300,00\s*sc/);
    expect(figure("Vendido em contrato")).toHaveTextContent(/2 contratosMais R\$\s64\.000,00 em 1 contrato por valor$/);
    expect(figure("A vender")).toHaveTextContent(/6\.700,00\s*sc/);
    expect(figure("Fixado")).toHaveTextContent(/5\.300,00\s*sc/);
    expect(figure("Entregue")).toHaveTextContent(/2\.300,00\s*sc/);
    expect(figure("A entregar")).toHaveTextContent(/3\.000,00\s*sc/);
    expect(screen.getByText("A vender desconta só o que já foi entregue nos contratos por valor.")).toBeInTheDocument();
    const cells = within(within(table).getAllByRole("row")[2]!).getAllByRole("cell");
    expect(cells[2]).toHaveTextContent(/^R\$\s100\.000,00por valor$/);
    expect(cells[3]).toHaveTextContent(/^300,00\s*sc$/);
    expect(cells[4]).toHaveTextContent(/^R\$\s64\.000,00$/);
    expect(cells[5]).toHaveTextContent(/^300,00\s*scFixo$/);
  });

  it("says in reais what a closed contract by value left behind, without the note of the open ones (#149 AC-8)", async () => {
    serve({ contracts: [aContractByValue({ id: "c8", kind: "sale", pricing: "fixed", status: "closed" })] });
    render();

    const table = await screen.findByRole("table", { name: "Contratos de venda desta safra" });
    expect(screen.getByText(/^Encerrado sem entregar em contratos por valor: R\$\s64\.000,00$/)).toBeInTheDocument();
    expect(screen.queryByText(FARM_POSITION_TEXTS.byValueNote)).not.toBeInTheDocument();
    expect(within(within(table).getAllByRole("row")[1]!).getAllByRole("cell")[4]).toHaveTextContent("contrato encerrado");
  });

  it("draws the note about contracts by value only when there is one (#149 AC-8)", async () => {
    serve();
    render();

    await screen.findByRole("table", { name: "Contratos de venda desta safra" });
    expect(screen.queryByText(FARM_POSITION_TEXTS.byValueNote)).not.toBeInTheDocument();
  });

  it("does not draw the closed rest without a contract closed short (#114 AC-9)", async () => {
    serve({
      contracts: [
        DELIVERED_CONTRACTS[0]!,
        aContract({ id: "c6", kind: "sale", quantity: sacks(100), delivered: sacks(120), status: "closed" }),
      ],
    });
    render();

    await screen.findByRole("table", { name: "Contratos de venda desta safra" });
    expect(screen.queryByText(/Encerrado sem entregar/)).not.toBeInTheDocument();
  });

  it("shows produced, sold, fixed and to sell, and the safra's contracts (AC-9)", async () => {
    const reads = serve();
    render();

    const table = await screen.findByRole("table", { name: "Contratos de venda desta safra" });
    expect(figure("Produzido")).toHaveTextContent(/12\.000,00\s*sc/);
    expect(figure("Vendido em contrato")).toHaveTextContent(/8\.000,00\s*sc/);
    expect(figure("Vendido em contrato")).toHaveTextContent("2 contratos");
    expect(figure("Fixado")).toHaveTextContent(/6\.000,00\s*sc/);
    expect(figure("A vender")).toHaveTextContent(/4\.000,00\s*sc/);
    expect(reads.report[0]?.get("harvest_id")).toBe(HARVEST);
    expect(reads.contracts[0]?.get("kind")).toBe("sale");
    expect(reads.contracts[0]?.get("harvest_id")).toBe(HARVEST);
    expect(within(table).getByRole("link", { name: "Empresa B" })).toHaveAttribute("href", "/comercial/contratos/c4");
    const rows = within(table).getAllByRole("row");
    expect(rows[1]).toHaveTextContent("004/2026");
    expect(rows[1]).toHaveTextContent("Fixo");
    expect(rows[2]).toHaveTextContent("005/2026");
    expect(rows[2]).toHaveTextContent("A fixar");
    expect(screen.getByRole("link", { name: "Ver contratos" })).toHaveAttribute(
      "href",
      `/comercial/contratos?safra=${HARVEST}`,
    );
    for (const hidden of [/compras/i, /preço médio/i, /sobra/i, /Fechar safra/]) {
      expect(screen.queryByText(hidden)).not.toBeInTheDocument();
    }
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("shows the excess and zero to sell when contracts pass the production (AC-10)", async () => {
    serve({
      report: aReport([aRow("p1", 500_000)]),
      contracts: [aContract({ id: "c9", kind: "sale", quantity: sacks(5250.5), pricing: "fixed" })],
    });
    render();

    expect(await screen.findByText("Vendido acima do produzido: 250,50 sacas")).toBeInTheDocument();
    expect(figure("A vender")).toHaveTextContent(/0,00\s*sc/);
    expect(excessText(sacks(250.5))).toBe("Vendido acima do produzido: 250,50 sacas");
  });

  it("keeps the contracts and marks the production unavailable without field_cost:read (AC-11)", async () => {
    const reads = serve();
    render(restrictedTo("contract:read", "harvest:read"));

    await screen.findByRole("table", { name: "Contratos de venda desta safra" });
    expect(reads.report).toHaveLength(0);
    expect(figure("Produzido")).toHaveTextContent("Você não tem permissão para ver a produção.");
    expect(figure("Vendido em contrato")).toHaveTextContent(/8\.000,00\s*sc/);
    expect(screen.queryByRole("group", { name: "A vender" })).not.toBeInTheDocument();
    expect(screen.queryByText(/Vendido acima do produzido/)).not.toBeInTheDocument();
  });

  it("keeps the production and marks the contracts unavailable without contract:read (AC-11)", async () => {
    const reads = serve();
    render(restrictedTo("field_cost:read", "harvest:read"));

    await waitFor(() => expect(figure("Produzido")).toHaveTextContent(/12\.000,00\s*sc/));
    expect(reads.contracts).toHaveLength(0);
    expect(figure("Vendido em contrato")).toHaveTextContent("Você não tem permissão para ver os contratos.");
    for (const name of ["Fixado", "Entregue", "A entregar"]) {
      expect(figure(name)).toHaveTextContent("—");
      expect(figure(name)).toHaveTextContent("Você não tem permissão para ver os contratos.");
    }
    expect(screen.queryByText(FARM_POSITION_TEXTS.deliveredNote)).not.toBeInTheDocument();
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    expect(screen.queryByRole("group", { name: "A vender" })).not.toBeInTheDocument();
    expect(figure("Vendido em contrato")).not.toHaveTextContent(/contratos?$/);
  });

  it("says so, instead of a skeleton, without harvest:read and without ?safra=", async () => {
    serve();
    render(restrictedTo("field_cost:read", "contract:read"));

    expect(await screen.findByText("Você não tem permissão para ver as safras.")).toBeInTheDocument();
    expect(screen.queryByRole("group", { name: "Produzido" })).not.toBeInTheDocument();
  });

  it("counts a contract once when a page repeats it", async () => {
    serveHarvests([aHarvest()]);
    server.use(
      http.get("/farming/reports/harvest", ({ response }) => response(200).json({ data: AC9_REPORT })),
      http.get("/contracts", ({ request, response }) => {
        const page = Number(new URL(request.url).searchParams.get("page") ?? "1");
        const data = page === 1 ? DELIVERED_CONTRACTS : DELIVERED_CONTRACTS.slice(-1);
        return response(200).json({ data, meta: { page, per_page: 100, total: DELIVERED_CONTRACTS.length + 1 } });
      }),
    );
    render();
    await waitFor(() => expect(figure("Vendido em contrato")).toHaveTextContent(/8\.000,00\s*sc/));
    expect(figure("Entregue")).toHaveTextContent(/4\.500,00\s*sc/);
    expect(figure("A entregar")).toHaveTextContent(/3\.000,00\s*sc/);
    expect(screen.getByText("Encerrado sem entregar: 500,00 sacas")).toBeInTheDocument();
  });

  it("is forbidden with neither permission (AC-11)", async () => {
    const reads = serve();
    render(restrictedTo("harvest:read"));

    expect(await screen.findByText("Sem permissão para ver esta página")).toBeInTheDocument();
    expect(screen.queryByRole("group", { name: "Resumo da safra" })).not.toBeInTheDocument();
    expect(reads.report).toHaveLength(0);
    expect(reads.contracts).toHaveLength(0);
  });

  it("lets the owner see both without listing permissions", async () => {
    serve();
    renderPage(<FarmHarvestPositionPage />, { company: farmCompany });
    await waitFor(() => expect(figure("A vender")).toHaveTextContent(/4\.000,00\s*sc/));
  });

  it("shows zero and the empty contracts message for a safra with nothing yet", async () => {
    serve({ report: aReport([]), contracts: [] });
    render();

    expect(await screen.findByText("Nenhum contrato de venda nesta safra.")).toBeInTheDocument();
    expect(figure("Produzido")).toHaveTextContent(/0,00\s*sc/);
    expect(figure("A vender")).toHaveTextContent(/0,00\s*sc/);
    expect(figure("Vendido em contrato")).toHaveTextContent("0 contratos");
  });

  it("reads every page of the safra's contracts", async () => {
    serveHarvests([aHarvest()]);
    const pages: string[] = [];
    server.use(
      http.get("/farming/reports/harvest", ({ response }) => response(200).json({ data: AC9_REPORT })),
      http.get("/contracts", ({ request, response }) => {
        const page = Number(new URL(request.url).searchParams.get("page") ?? "1");
        pages.push(String(page));
        const data = [DELIVERED_CONTRACTS[page - 1]].filter((row) => row !== undefined);
        return response(200).json({ data, meta: { page, per_page: 1, total: 2 } });
      }),
    );
    render();
    await waitFor(() => expect(figure("Vendido em contrato")).toHaveTextContent(/8\.000,00\s*sc/));
    expect(pages).toEqual(["1", "2"]);
    expect(figure("Entregue")).toHaveTextContent(/4\.500,00\s*sc/);
    expect(figure("A entregar")).toHaveTextContent(/3\.000,00\s*sc/);
  });

  it("shows an error in one block and keeps the other", async () => {
    serveHarvests([aHarvest()]);
    server.use(
      http.get("/farming/reports/harvest", ({ response }) =>
        response(500).json({ error: { code: "internal", message: "Erro", field: null } }),
      ),
      http.get("/contracts", ({ response }) =>
        response(200).json({ data: AC9_CONTRACTS, meta: { page: 1, per_page: 100, total: 2 } }),
      ),
    );
    render();
    expect(await screen.findByText("Não foi possível carregar a produção.")).toBeInTheDocument();
    expect(await screen.findByRole("table", { name: "Contratos de venda desta safra" })).toBeInTheDocument();
  });

  it("stacks the contracts as a list on a 360 px phone", async () => {
    setViewportWidth(360);
    serve();
    render();
    const list = await screen.findByRole("list", { name: "Contratos de venda desta safra" });
    const items = within(list).getAllByRole("listitem");
    expect(items).toHaveLength(2);
    expect(items[0]).toHaveTextContent("Quantidade");
    expect(items[0]).toHaveTextContent("Fixado");
  });
});
