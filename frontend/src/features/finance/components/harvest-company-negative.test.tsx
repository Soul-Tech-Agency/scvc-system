import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { aHarvest } from "@/test/factories";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { POSITION_HARVEST_ID, POSITION_PRODUCT_ID, aHarvestPosition, aProductPosition, serveHarvestPosition } from "../test/employee-payments";
import {
  CLOSING_ID,
  aClosing,
  aClosingProduct,
  aPreview,
  aPreviewProduct,
  serveClose,
  serveClosing,
  serveClosings,
  servePreview,
} from "../test/harvest-closings";
import { renderPage, serveHarvests } from "../test/helpers";
import { HarvestClosingFormPage } from "./harvest-closing-form-page";
import { HarvestClosingPage } from "./harvest-closing-page";
import { HarvestPositionPage, coverageSum } from "./harvest-position-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const SACK = 60_000;
const NEGATIVE = -24_414_130;
const MARCO = "01960000-0000-7000-8000-0000000005a1";
const SEARCH = `?safra=${POSITION_HARVEST_ID}`;

function text(element: Element | null | undefined): string {
  return (element?.textContent ?? "").replace(/[  ]/g, " ");
}

function negativeProduct() {
  return aProductPosition({
    to_deliver: 2_000 * SACK,
    company_stock: NEGATIVE,
    to_receive: 500 * SACK,
    uncovered: 2_000 * SACK - (NEGATIVE + 500 * SACK),
    owners: [
      { group: "house", owner_id: null, owner_name: null, quantity: NEGATIVE },
      { group: "house", owner_id: MARCO, owner_name: "Marco Antonio Martins Ramos", quantity: 1_000 * SACK },
    ],
    house_total: 1_000 * SACK + NEGATIVE,
    third_party_total: 0,
    owing_total: 0,
    silo_total: 1_000 * SACK + NEGATIVE,
  });
}

function sumLine(label: string): string {
  return text(screen.getByText(label, { selector: "dt" }).parentElement);
}

afterEach(() => {
  resetNavigation();
  vi.restoreAllMocks();
});

describe("The company's negative grain balance (#145)", () => {
  it("writes the sum with the signed company stock", () => {
    expect(
      coverageSum({ to_deliver: 2_000 * SACK, company_stock: NEGATIVE, to_receive: 500 * SACK, uncovered: 2_000 * SACK - (NEGATIVE + 500 * SACK) }),
    ).toBe("2.000,00 − (−406,90 + 500,00) = 1.906,90 sc");
  });

  it("keeps the company's negative row in «Da casa» and explains it (AC-16, N25, N26)", async () => {
    serveHarvests([aHarvest()]);
    serveHarvestPosition(() => aHarvestPosition({ products: [negativeProduct()] }));
    renderPage(<HarvestPositionPage />);

    const table = await screen.findByRole("table", { name: "De quem é o grão de Soja no silo" });
    const companyRow = within(table).getByRole("link", { name: "Estoque da companhia" }).closest("tr");
    expect(text(companyRow)).toBe("Estoque da companhianegativo: −406,90 sc (−24.414,13 kg)");
    expect(companyRow?.querySelector(".text-destructive")).not.toBeNull();
    expect(text(within(table).getByRole("rowheader", { name: "Total da casa" }).closest("tr"))).toBe(
      "Total da casa593,10 sc (35.585,87 kg)",
    );
    expect(within(table).queryByText(/Devendo/)).not.toBeInTheDocument();
    expect(
      screen.getByText("O estoque da companhia está negativo: «Da casa» já desconta esse grão."),
    ).toBeInTheDocument();

    const coverage = screen.getByRole("table", { name: "Cobertura das vendas de Soja" });
    expect(text(within(coverage).getByRole("link", { name: "Estoque da companhia na safra" }).closest("tr"))).toBe(
      "Estoque da companhia na safranegativo: −406,90 sc",
    );
    expect(screen.getByText("Faltam 1.906,90 sc para cobrir as vendas")).toBeInTheDocument();
    expect(screen.getByText("2.000,00 − (−406,90 + 500,00) = 1.906,90 sc", { normalizer: (value) => value.replace(/[  ]/g, " ") })).toBeInTheDocument();
    expect(
      screen.getByText(
        "O estoque da companhia está negativo: saiu mais grão do que o estoque tinha. A conta acima já desconta isso e, no fechamento da safra, ele vira sobra técnica.",
      ),
    ).toBeInTheDocument();
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("shows neither line when the company is not negative", async () => {
    serveHarvests([aHarvest()]);
    serveHarvestPosition(() => aHarvestPosition());
    renderPage(<HarvestPositionPage />);

    await screen.findByRole("table", { name: "Cobertura das vendas de Soja" });
    expect(screen.queryByText(/O estoque da companhia está negativo/)).not.toBeInTheDocument();
  });

  it("proposes a sobra from the negative balance alone and closes it with its price (AC-17, N27–N32)", async () => {
    const user = userEvent.setup();
    servePreview(() =>
      aPreview({ products: [aPreviewProduct({ tickets: [], company_stock: NEGATIVE, surplus_quantity: -NEGATIVE })] }),
    );
    serveClosings(() => []);
    const close = serveClose(() => aClosing());
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    expect(
      await screen.findByText(
        "O grão que saiu do silo da companhia além do que o estoque tinha: cargas recusadas por falta de saldo e saldo negativo do estoque da companhia.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByRole("table", { name: /Cargas recusadas por falta de saldo/ })).not.toBeInTheDocument();
    expect(screen.queryByText(/Nenhuma carga/)).not.toBeInTheDocument();
    expect(sumLine("Cargas incluídas")).toBe("Cargas incluídas0,00 sc (0 kg)");
    expect(sumLine("Mais o estoque da companhia negativo na safra")).toBe(
      "Mais o estoque da companhia negativo na safra406,90 sc (24.414,13 kg)",
    );
    expect(sumLine("Sobra técnica")).toBe("Sobra técnica406,90 sc (24.414,13 kg)");
    expect(screen.getByText("Começa pela lousa de agora (R$ 120,00 / sc). Entra no resultado do fechamento.", { normalizer: (value) => value.replace(/[  ]/g, " ") })).toBeInTheDocument();
    expect(text(screen.getByText("Valor da sobra").parentElement)).toBe("Valor da sobraR$ 48.828,26");
    expect(text(screen.getByRole("heading", { name: "Resultado total" }).parentElement)).toContain("Sobra técnica R$ 48.828,26");

    await user.click(screen.getByRole("button", { name: "Fechar safra" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Fechar a safra Soja 2025/26?" });
    expect(
      within(dialog).getByText("O estoque da companhia ganha 406,90 sc de Soja (sobra técnica) e o saldo negativo volta para 0,00 sc.", {
        normalizer: (value) => value.replace(/[  ]/g, " "),
      }),
    ).toBeInTheDocument();
    expect(within(dialog).queryByText(/^(O ticket|Os tickets)/)).not.toBeInTheDocument();

    await user.click(within(dialog).getByRole("button", { name: "Fechar safra" }));
    await waitFor(() => expect(close.bodies).toHaveLength(1));
    expect(close.bodies[0]).toEqual({
      harvest_id: POSITION_HARVEST_ID,
      products: [{ product_id: POSITION_PRODUCT_ID, surplus_price_per_sack: 12_000, excluded_ticket_ids: [] }],
    });
  });

  it("adds the negative to the loads and never says no load is included (AC-17, N28, N30, N35)", async () => {
    const user = userEvent.setup();
    servePreview(() => aPreview({ products: [aPreviewProduct({ company_stock: NEGATIVE })] }));
    serveClosings(() => []);
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    expect(await screen.findByText(/O saldo negativo do estoque da companhia entra sempre na sobra\./)).toBeInTheDocument();
    expect(sumLine("Sobra técnica")).toBe("Sobra técnica763,55 sc (45.813,13 kg)");
    expect(screen.getByText(/o dinheiro de verdade vem das vendas das cargas/)).toBeInTheDocument();

    await user.click(screen.getByRole("checkbox", { name: "Incluir todas as cargas de Soja" }));
    expect(sumLine("Sobra técnica")).toBe("Sobra técnica406,90 sc (24.414,13 kg)");
    expect(screen.queryByText("Nenhuma carga incluída: não há sobra técnica.")).not.toBeInTheDocument();
    expect(screen.queryByText(/o dinheiro de verdade vem das vendas das cargas/)).not.toBeInTheDocument();
    expect(screen.getByLabelText("Preço da sobra")).toBeInTheDocument();
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("closes a negative-only sobra with the keyboard: focus goes into the dialog and back on Escape", async () => {
    const user = userEvent.setup();
    servePreview(() => aPreview({ products: [aPreviewProduct({ tickets: [], company_stock: NEGATIVE })] }));
    serveClosings(() => []);
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    const trigger = await screen.findByRole("button", { name: "Fechar safra" });
    trigger.focus();
    await user.keyboard("{Enter}");
    const dialog = await screen.findByRole("alertdialog", { name: "Fechar a safra Soja 2025/26?" });
    expect(dialog.contains(document.activeElement)).toBe(true);
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(trigger).toHaveFocus();
  });

  it("asks for the price of a sobra made only of the negative", async () => {
    const user = userEvent.setup();
    servePreview(() =>
      aPreview({ products: [aPreviewProduct({ tickets: [], company_stock: NEGATIVE, price_per_sack: null, board_price_id: null })] }),
    );
    serveClosings(() => []);
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    await user.click(await screen.findByRole("button", { name: "Fechar safra" }));
    expect(await screen.findByText("Informe o preço da sobra por saca.")).toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  it("tells, on the closing, how much of the sobra covered the negative (N33, N34)", async () => {
    serveClosing(() =>
      aClosing({
        products: [aClosingProduct({ tickets: [], company_stock: NEGATIVE, surplus_quantity: -NEGATIVE, surplus_value: 4_882_800 })],
      }),
    );
    serveClosings(() => [aClosing()]);
    renderPage(<HarvestClosingPage id={CLOSING_ID} />);

    expect(
      await screen.findByText("Desta sobra, 406,90 sc cobriram o saldo negativo do estoque da companhia.", {
        normalizer: (value) => value.replace(/[  ]/g, " "),
      }),
    ).toBeInTheDocument();
    expect(screen.queryByRole("table", { name: /Cargas que formaram a sobra/ })).not.toBeInTheDocument();
    expect(screen.queryByText(/As cargas voltam para o estoque/)).not.toBeInTheDocument();
    expect(
      screen.getByText(
        "Cargas recusadas e saldo negativo do estoque da companhia depois do fechamento não entram aqui. Registre-os à mão (um ajuste de estoque e, depois, o relançamento do ticket) ou, se for o dono, reabra a safra e feche de novo.",
      ),
    ).toBeInTheDocument();
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("shows N35 with loads and a negative balance even without the harvest's start date", async () => {
    servePreview(() => aPreview({ harvest_starts_on: null, products: [aPreviewProduct({ company_stock: NEGATIVE })] }));
    serveClosings(() => []);
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    expect(await screen.findByText("O saldo negativo do estoque da companhia entra sempre na sobra.")).toBeInTheDocument();
    expect(screen.queryByText(/Entram só cargas de saída/)).not.toBeInTheDocument();
  });

  it("does not draw N25 on a recorded closing, where the negative already became sobra", async () => {
    serveClosing(() =>
      aClosing({
        products: [aClosingProduct({ tickets: [], company_stock: NEGATIVE, surplus_quantity: -NEGATIVE, surplus_value: 4_882_826 })],
      }),
    );
    serveClosings(() => [aClosing()]);
    renderPage(<HarvestClosingPage id={CLOSING_ID} />);

    await screen.findByText(/Desta sobra, .* cobriram o saldo negativo do estoque da companhia\./);
    expect(screen.queryByText(/saiu mais grão do que o estoque tinha/)).not.toBeInTheDocument();
  });

  it("gives a non-owner the last line without reopening (N34)", async () => {
    serveClosing(() => aClosing());
    serveClosings(() => [aClosing()]);
    renderPage(<HarvestClosingPage id={CLOSING_ID} />, { membership: restrictedTo("finance_report:read") });

    expect(
      await screen.findByText(
        "Cargas recusadas e saldo negativo do estoque da companhia depois do fechamento não entram aqui. Registre-os à mão: um ajuste de estoque e, depois, o relançamento do ticket.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByText(/ou, se for o dono, reabra a safra/)).not.toBeInTheDocument();
  });
});
