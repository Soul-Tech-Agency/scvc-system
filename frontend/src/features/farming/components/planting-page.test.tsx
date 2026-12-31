import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import {
  APPLICATION_ID,
  FIELD_ID,
  HARVEST_ID,
  PLANTING_ID,
  aPlanting,
  anApplication,
  anItem,
  HARVEST_RECORD_ID,
  aField,
  aHarvestRecord,
  harvestedCosts,
  holdField,
  leaveWindowAndComeBack,
  renderPage,
  serveHarvestRecords,
  serveFields,
  servePlantings,
  somePlantingCosts,
} from "../test/helpers";
import { PlantingPage } from "./planting-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

function serveCosts(costs = somePlantingCosts()) {
  server.use(http.get("/plantings/{id}/costs", ({ response }) => response(200).json({ data: costs })));
}

beforeEach(() => {
  serveHarvestRecords();
});

describe("PlantingPage", () => {
  it("shows the colheita figures and the loads of the plantio (AC-24, AC-25)", async () => {
    servePlantings();
    serveCosts(harvestedCosts());
    const loads = serveHarvestRecords(() => [aHarvestRecord()]);
    renderPage(<PlantingPage id={PLANTING_ID} />);

    const harvest = (await screen.findByRole("heading", { name: "A colheita" })).closest("section");
    if (!harvest) throw new Error("No colheita section");
    expect(harvest).toHaveTextContent(/14\.520,00\ssc/);
    expect(harvest).toHaveTextContent(/871\.200\skg de peso final/);
    expect(harvest).toHaveTextContent(/880\.000\skg líquidos/);
    expect(within(harvest).getByText("60,00 sc/ha")).toBeInTheDocument();
    expect(within(harvest).getByText("145,20 sc/alq. paulista")).toBeInTheDocument();
    expect(within(harvest).getByText("290,40 sc/alq. mineiro")).toBeInTheDocument();
    expect(within(harvest).getByText("R$ 45,00 / sc")).toBeInTheDocument();
    expect(screen.getByText("R$ 2.700,00 / ha")).toBeInTheDocument();

    const table = await screen.findByRole("table", { name: "Colheitas deste talhão" });
    expect(within(table).getByRole("link", { name: "02/04/2026" })).toHaveAttribute(
      "href",
      `/lavoura/colheitas/${HARVEST_RECORD_ID}`,
    );
    expect(within(table).getByText("48213")).toBeInTheDocument();
    expect(within(table).getByText("Cerealista Boa Safra")).toBeInTheDocument();
    expect(loads.queries[0]?.get("planting_id")).toBe(PLANTING_ID);
    expect(loads.queries[0]?.get("per_page")).toBe("10");
    expect(screen.getByRole("link", { name: "Ver todas as colheitas" })).toHaveAttribute(
      "href",
      `/lavoura/colheitas?safra=${HARVEST_ID}&talhao=${FIELD_ID}`,
    );
    expect(screen.getByRole("link", { name: "Registrar colheita" })).toHaveAttribute(
      "href",
      `/lavoura/colheitas/nova?plantio=${PLANTING_ID}`,
    );
  });

  it("shows no colheita yet with dashes and the way to register one", async () => {
    servePlantings();
    serveCosts();
    renderPage(<PlantingPage id={PLANTING_ID} />);
    const harvest = (await screen.findByRole("heading", { name: "A colheita" })).closest("section");
    if (!harvest) throw new Error("No colheita section");
    expect(within(harvest).getByText("Nenhuma colheita registrada.")).toBeInTheDocument();
    expect(within(harvest).getAllByText("—").length).toBeGreaterThan(0);
    expect(within(harvest).getByRole("link", { name: "Registrar colheita" })).toBeInTheDocument();
    await waitFor(() => expect(screen.getAllByText("Nenhuma colheita registrada.")).toHaveLength(2));
  });

  it("shows the API's message when the cost passes the supported limit", async () => {
    servePlantings();
    server.use(
      http.get("/plantings/{id}/costs", () =>
        Response.json(
          { error: { code: "planting_cost_overflow", message: "O custo do plantio passa do limite suportado.", field: null } },
          { status: 422 },
        ),
      ),
    );
    renderPage(<PlantingPage id={PLANTING_ID} />);
    expect(await screen.findByText("O custo do plantio passa do limite suportado.")).toBeInTheDocument();
  });

  it("lists the loads without the costs for a member with field_harvest:read only", async () => {
    servePlantings();
    serveHarvestRecords(() => [aHarvestRecord()]);
    renderPage(<PlantingPage id={PLANTING_ID} />, { membership: restrictedTo("field:read", "field_harvest:read") });
    expect(await screen.findByText("Você pode ver o plantio, mas não os custos.")).toBeInTheDocument();
    expect(await screen.findByRole("table", { name: "Colheitas deste talhão" })).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "A colheita" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Registrar colheita" })).not.toBeInTheDocument();
  });

  it("answers how much the talhão spent in the safra, with each application and expense", async () => {
    servePlantings();
    serveCosts();
    renderPage(<PlantingPage id={PLANTING_ID} />);

    expect(await screen.findByRole("heading", { level: 1, name: "Talhão A · Soja 2025/26" })).toBeInTheDocument();
    expect(screen.getByText(/Paraúna · Soja · 242,00 ha · 100,00 alq. paulista · 50,00 alq. mineiro plantados · plantio em 20\/09\/2025 · cultivar BMX Desafio/)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Registrar aplicação" })).toHaveAttribute(
      "href",
      `/lavoura/aplicacoes/nova?plantio=${PLANTING_ID}`,
    );
    expect(await screen.findByRole("heading", { name: "O custo do talhão" })).toBeInTheDocument();
    expect(screen.getByText("R$ 12.500,00")).toBeInTheDocument();
    expect(screen.getByText("R$ 51,65 / ha")).toBeInTheDocument();

    const applications = screen.getByRole("table", { name: "Aplicações lançadas neste talhão" });
    expect(within(applications).getByRole("link", { name: "10/11/2025 a 11/11/2025" })).toHaveAttribute(
      "href",
      `/lavoura/aplicacoes/${APPLICATION_ID}`,
    );
    expect(within(applications).getByText(/Pulverização · 242,00/)).toBeInTheDocument();
    expect(within(applications).getAllByText("100 ml por alq. paulista").length).toBeGreaterThan(0);
    expect(within(applications).getByRole("rowheader", { name: "Total das aplicações" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver a lista de aplicações" })).toHaveAttribute(
      "href",
      `/lavoura/aplicacoes?safra=${HARVEST_ID}&talhao=${FIELD_ID}`,
    );

    const expenses = screen.getByRole("table", { name: "Despesas ligadas a este talhão" });
    expect(within(expenses).getByRole("link", { name: "Pulverização aérea" })).toHaveAttribute(
      "href",
      "/financeiro/contas-a-pagar/01960000-0000-7000-8000-000000000c51",
    );
    expect(within(expenses).getByText("Conta a pagar")).toBeInTheDocument();
    expect(screen.getByText("Entra o valor de cada conta, paga ou não, menos os descontos e o que o fornecedor não cobrou, na data do primeiro vencimento. Os juros e as multas não entram no custo.")).toBeInTheDocument();
  });

  it("marks products without cost and shows the empty sections", async () => {
    servePlantings();
    serveCosts(
      somePlantingCosts({
        applications: [anApplication({ cost: 0, items: [anItem({ cost: 0 })] })],
        expenses: [],
        expenses_total: 0,
      }),
    );
    renderPage(<PlantingPage id={PLANTING_ID} />);
    expect((await screen.findAllByText("Sem custo no estoque")).length).toBeGreaterThan(0);
    expect(screen.getByText(/Nenhuma despesa ligada a este talhão/)).toBeInTheDocument();
  });

  it("shows the interest apart from the total of the expenses", async () => {
    servePlantings();
    serveCosts(somePlantingCosts({ interest_total: 15_000 }));
    const { unmount } = renderPage(<PlantingPage id={PLANTING_ID} />);
    expect(await screen.findByText(/Juros e multas pagos, fora do custo:/)).toHaveTextContent("R$ 150,00");
    const total = screen.getByRole("rowheader", { name: "Total das despesas" }).closest("tr");
    expect(total).toHaveTextContent("R$ 12.000,00");
    unmount();

    serveCosts();
    renderPage(<PlantingPage id={PLANTING_ID} />);
    expect(await screen.findByRole("rowheader", { name: "Total das despesas" })).toBeInTheDocument();
    expect(screen.queryByText(/Juros e multas/)).not.toBeInTheDocument();
  });

  it("says that the payroll expenses are hidden", async () => {
    servePlantings();
    serveCosts(somePlantingCosts({ payroll_hidden: true }));
    renderPage(<PlantingPage id={PLANTING_ID} />);
    expect(
      await screen.findByText("Sem os gastos com pessoal: você não tem permissão para ver."),
    ).toBeInTheDocument();
  });

  it("shows a plantio without applications with the way to register one, only for who can use its form", async () => {
    servePlantings();
    serveCosts(somePlantingCosts({ applications: [], applications_total: 0 }));
    const owner = renderPage(<PlantingPage id={PLANTING_ID} />);
    expect(await screen.findByText("Nenhuma aplicação lançada neste talhão ainda.")).toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: "Registrar aplicação" })).toHaveLength(2);
    owner.unmount();

    renderPage(<PlantingPage id={PLANTING_ID} />, {
      membership: restrictedTo("field:read", "field_cost:read", "field_application:create", "harvest:read"),
    });
    expect(await screen.findByText("Nenhuma aplicação lançada neste talhão ainda.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Registrar aplicação" })).not.toBeInTheDocument();
  });

  it("shows the plantio without the costs to a member without field_cost:read", async () => {
    servePlantings();
    renderPage(<PlantingPage id={PLANTING_ID} />, { membership: restrictedTo("field:read") });
    expect(await screen.findByText("Você pode ver o plantio, mas não os custos.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Registrar aplicação" })).not.toBeInTheDocument();
  });

  it("shows the API's message when the costs cannot be read", async () => {
    servePlantings();
    server.use(
      http.get("/plantings/{id}/costs", ({ response }) =>
        response(503).json({
          error: { code: "gateway_error", message: "Não foi possível ler o financeiro agora.", field: null },
        }),
      ),
    );
    renderPage(<PlantingPage id={PLANTING_ID} />);
    expect(await screen.findByText("Não foi possível ler o financeiro agora.")).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1, name: "Talhão A · Soja 2025/26" })).toBeInTheDocument();
  });

  it("links back to the talhão and removes the plantio from its menu", async () => {
    servePlantings();
    serveCosts();
    serveFields([aField()]);
    server.use(
      http.delete("/plantings/{id}", ({ response }) => response(200).json({ data: aPlanting() })),
    );
    renderPage(<PlantingPage id={PLANTING_ID} />);
    await screen.findByRole("heading", { level: 1, name: "Talhão A · Soja 2025/26" });
    expect(
      screen.getAllByRole("link").some((link) => link.getAttribute("href") === `/lavoura/talhoes/${FIELD_ID}`),
    ).toBe(true);
    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    expect(await screen.findByRole("menuitem", { name: "Ver o talhão" })).toHaveAttribute("href", `/lavoura/talhoes/${FIELD_ID}`);
    await userEvent.click(screen.getByRole("menuitem", { name: "Remover plantio" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(within(dialog).queryByRole("link", { name: "Ver o plantio" })).not.toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/lavoura/talhoes/${FIELD_ID}`));
  });

  it("waits for the talhão's area before editing and keeps the planted-area limit", async () => {
    servePlantings();
    serveCosts();
    let release: () => void = () => undefined;
    const ready = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      http.get("/fields/{id}", async ({ response }) => {
        await ready;
        return response(200).json({ data: aField() });
      }),
    );
    renderPage(<PlantingPage id={PLANTING_ID} />);
    await screen.findByRole("heading", { level: 1, name: "Talhão A · Soja 2025/26" });
    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Editar plantio" }));
    const dialog = await screen.findByRole("dialog", { name: "Editar plantio" });
    expect(within(dialog).getByTestId("planting-dialog-skeleton")).toBeInTheDocument();
    expect(dialog.querySelector('[data-slot="dialog-description"]')?.tagName).toBe("DIV");
    expect(within(dialog).queryByRole("textbox", { name: "Área plantada" })).not.toBeInTheDocument();
    release();
    const area = await within(dialog).findByRole("textbox", { name: "Área plantada" });
    await userEvent.clear(area);
    await userEvent.type(area, "101");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    expect(await within(dialog).findByText("A área plantada não pode passar da área do talhão.")).toBeInTheDocument();
  });

  it("keeps the plantio's dialog and what was typed when the talhão's area is read again (AC-6)", async () => {
    servePlantings();
    serveCosts();
    const field = holdField();
    const { queryClient } = renderPage(<PlantingPage id={PLANTING_ID} />);
    await screen.findByRole("heading", { level: 1, name: "Talhão A · Soja 2025/26" });
    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Editar plantio" }));
    await field.answer("failed");
    const dialog = await screen.findByRole("dialog", { name: "Editar plantio" });
    const cultivar = await within(dialog).findByRole("textbox", { name: "Cultivar (opcional)" });
    await userEvent.clear(cultivar);
    await userEvent.type(cultivar, "TMG 7063");

    leaveWindowAndComeBack();
    await field.waiting();
    expect(cultivar).toBeInTheDocument();
    await field.answer("failed");
    await waitFor(() => expect(queryClient.isFetching()).toBe(0));
    expect(cultivar).toBeInTheDocument();

    leaveWindowAndComeBack();
    await field.answer("found");
    await waitFor(() => expect(queryClient.isFetching()).toBe(0));
    expect(cultivar).toBeInTheDocument();
    expect(cultivar).toHaveValue("TMG 7063");
  });
});
