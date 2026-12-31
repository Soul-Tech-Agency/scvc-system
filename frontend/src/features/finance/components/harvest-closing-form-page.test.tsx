import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { afterEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { aCompany } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany, restrictedTo } from "@/test/render";
import { resetNavigation, router } from "@/test/navigation";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";

import { POSITION_HARVEST_ID, POSITION_PRODUCT_ID } from "../test/employee-payments";
import { chooseBeyondStock, renderPage } from "../test/helpers";
import {
  CLOSING_ID,
  TICKET_1202,
  aClosing,
  aClosingTicket,
  aPreview,
  aPreviewProduct,
  serveClose,
  serveClosings,
  servePreview,
} from "../test/harvest-closings";
import { HarvestClosingFormPage, ticketCodes, unpricedText } from "./harvest-closing-form-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const SEARCH = `?safra=${POSITION_HARVEST_ID}`;
const REFUSES =
  "Compras, retiradas e tickets digitados à mão, e o estorno de uma compra ou de um movimento digitado à mão, são recusados até um dono reabrir a safra. Vendas e tickets da balança continuam sendo aceitos.";

function text(element: Element | null | undefined): string {
  return (element?.textContent ?? "").replace(/[\u00a0\u202f]/g, " ");
}

function errorBody(code: string, message: string, field?: string) {
  return { error: { code, message, ...(field ? { field } : {}) } };
}

afterEach(() => {
  resetNavigation();
  vi.restoreAllMocks();
});

describe("HarvestClosingFormPage", () => {
  it("proposes the refused loads and leaves the choice open, then takes the lousa as the price (AC-1)", async () => {
    servePreview(() => aPreview());
    serveClosings(() => []);
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    expect(await screen.findByRole("heading", { level: 1, name: "Fechar safra Soja 2025/26" })).toBeInTheDocument();
    expect(screen.getByText("01/09/2025 a 30/04/2026")).toBeInTheDocument();
    expect(
      screen.getByText(`O fechamento guarda a posição da safra como ela está agora, e o que foi guardado não muda. ${REFUSES}`),
    ).toBeInTheDocument();
    const loads = screen.getByRole("table", { name: "Cargas recusadas por falta de saldo, de Soja" });
    expect(within(loads).getByRole("checkbox", { name: "Incluir o ticket 1201" })).toBeChecked();
    expect(within(loads).getByRole("checkbox", { name: "Incluir todas as cargas de Soja" })).toBeChecked();
    expect(screen.getByText("2 de 2 cargas incluídas. As que você tirar continuam recusadas pelo estoque.")).toBeInTheDocument();
    expect(text(screen.getByText("Saiu além do estoque", { selector: "dt" }).parentElement)).toBe("Saiu além do estoque346,65 sc (20.799 kg)");
    const choices = screen.getByRole("group", { name: "O que fazer com o grão de Soja que saiu além do estoque?" });
    for (const option of within(choices).getAllByRole("radio")) expect(option).not.toBeChecked();
    expect(screen.queryByLabelText("Preço da sobra")).not.toBeInTheDocument();
    expect(text(screen.getByRole("heading", { name: "Resultado total" }).parentElement)).toBe(
      "Resultado total—não calculadoFalta escolher o que fazer com o grão que saiu além do estoque, de Soja.",
    );

    await chooseBeyondStock();
    expect(screen.getByLabelText("Preço da sobra")).toHaveValue("120,00");
    expect(text(screen.getByText("Valor da sobra").parentElement)).toBe("Valor da sobraR$ 41.598,00");
    const total = screen.getByRole("heading", { name: "Resultado total" }).parentElement;
    expect(text(total)).toContain("R$ 60.598,00");
    expect(text(total)).toContain("Resultado bruto R$ 19.000,00  +  Sobra técnica R$ 41.598,00");
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("says there is nothing to close in a harvest without products", async () => {
    servePreview(() => aPreview({ products: [] }));
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    expect(await screen.findByRole("heading", { name: "Nada nesta safra ainda" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Fechar safra" })).not.toBeInTheDocument();
  });

  it("recomputes the sobra when a load is left out and closes with it (AC-6)", async () => {
    const user = userEvent.setup();
    const success = vi.spyOn(notify, "success");
    servePreview(() => aPreview());
    serveClosings(() => []);
    const close = serveClose(() => aClosing());
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    await chooseBeyondStock();
    await user.click(screen.getByRole("checkbox", { name: "Incluir o ticket 1202" }));
    expect(screen.getByRole("checkbox", { name: "Incluir todas as cargas de Soja" })).toHaveAttribute("aria-checked", "mixed");
    expect(text(screen.getByText("Saiu além do estoque", { selector: "dt" }).parentElement)).toBe("Saiu além do estoque250,00 sc (15.000 kg)");
    expect(text(screen.getByText("Valor da sobra").parentElement)).toBe("Valor da sobraR$ 30.000,00");

    await user.click(screen.getByRole("button", { name: "Fechar safra" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Fechar a safra Soja 2025/26?" });
    expect(within(dialog).getByText("O estoque da companhia ganha 250,00 sc de Soja (sobra técnica).")).toBeInTheDocument();
    expect(within(dialog).getByText("O ticket 1201 volta para o estoque e vira venda para o comprador.")).toBeInTheDocument();
    expect(within(dialog).getByText("Deixado de fora, de Soja: o ticket 1202 continua recusado e sem venda.")).toBeInTheDocument();
    expect(within(dialog).getByText(REFUSES)).toBeInTheDocument();
    expect(within(dialog).getByText(/Um dono pode reabrir a safra depois/)).toHaveTextContent(
      "O ajuste da sobra não tem estorno; se estiver errado, corrija com outro ajuste.",
    );
    expect(within(dialog).getByRole("button", { name: "Cancelar" })).toHaveFocus();

    await user.click(within(dialog).getByRole("button", { name: "Fechar safra" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/comercial/fechamentos-de-safra/${CLOSING_ID}`));
    expect(close.bodies[0]).toEqual({
      harvest_id: POSITION_HARVEST_ID,
      products: [
        {
          product_id: POSITION_PRODUCT_ID,
          beyond_stock: "technical_surplus",
          beyond_stock_quantity: 15_000_000,
          surplus_price_per_sack: 12_000,
          excluded_ticket_ids: [TICKET_1202],
        },
      ],
    });
    expect(success).toHaveBeenCalledWith("Safra fechada.");
  });

  it("covers with an entry: asks no price and closes with the loads refused", async () => {
    const user = userEvent.setup();
    servePreview(() =>
      aPreview({
        products: [
          aPreviewProduct({ company_stock: 6_000_000, missing_quantity: 14_799_000, surplus_quantity: 0, price_per_sack: null, board_price_id: null }),
        ],
      }),
    );
    serveClosings(() => []);
    const close = serveClose(() => aClosing());
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    expect(await screen.findByRole("heading", { name: "Cargas recusadas de Soja" })).toBeInTheDocument();
    expect(text(screen.getByText("Saiu além do estoque", { selector: "dt" }).parentElement)).toBe("Saiu além do estoque246,65 sc (14.799 kg)");
    await chooseBeyondStock("Cobrir com entrada");
    expect(screen.queryByLabelText("Preço da sobra")).not.toBeInTheDocument();
    expect(text(screen.getByRole("heading", { name: "Resultado total" }).parentElement)).toBe(
      "Resultado totalR$ 19.000,00Resultado bruto R$ 19.000,00",
    );
    expect(await seriousAxeViolations(document.body)).toEqual([]);

    await user.click(screen.getByRole("button", { name: "Fechar safra" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(
      within(dialog).getByText("Falta entrada de 246,65 sc de Soja: os tickets 1201 e 1202 continuam recusados, sem venda, até alguém relançar."),
    ).toBeInTheDocument();
    expect(within(dialog).queryByText(/sobra técnica/)).not.toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Fechar safra" }));
    await waitFor(() => expect(close.bodies).toHaveLength(1));
    expect(close.bodies[0]).toEqual({
      harvest_id: POSITION_HARVEST_ID,
      products: [
        {
          product_id: POSITION_PRODUCT_ID,
          beyond_stock: "missing_entry",
          beyond_stock_quantity: 14_799_000,
          surplus_price_per_sack: null,
          excluded_ticket_ids: [],
        },
      ],
    });
  });

  it("posts the loads again, without a choice, once those left fit in the stock", async () => {
    const user = userEvent.setup();
    servePreview(() =>
      aPreview({ products: [aPreviewProduct({ company_stock: 15_000_000, missing_quantity: 5_799_000, surplus_quantity: 0 })] }),
    );
    serveClosings(() => []);
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    await user.click(await screen.findByRole("checkbox", { name: "Incluir o ticket 1202" }));
    expect(text(screen.getByText("Saiu além do estoque", { selector: "dt" }).parentElement)).toBe("Saiu além do estoque0,00 sc (0 kg)");
    expect(screen.queryByRole("radio")).not.toBeInTheDocument();
    expect(screen.getByText("Deixadas de fora: continuam recusadas e sem venda.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Fechar safra" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(
      within(dialog).getByText("O ticket 1201 é lançado de novo e vira venda: o estoque da companhia já cobre essa carga."),
    ).toBeInTheDocument();
    expect(
      within(dialog).getByText("Deixado de fora, de Soja: o ticket 1202 continua recusado e sem venda."),
    ).toBeInTheDocument();
    expect(within(dialog).queryByText(/Falta entrada/)).not.toBeInTheDocument();
  });

  it("still says the loads stay refused when every one is left out", async () => {
    const user = userEvent.setup();
    servePreview(() =>
      aPreview({ products: [aPreviewProduct({ company_stock: 0, missing_quantity: 20_799_000, surplus_quantity: 0 })] }),
    );
    serveClosings(() => []);
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    await user.click(await screen.findByRole("checkbox", { name: "Incluir todas as cargas de Soja" }));

    expect(screen.getByText("Deixadas de fora: continuam recusadas e sem venda.")).toBeInTheDocument();
    expect(screen.queryByText(/registre a entrada que falta/)).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Fechar safra" }));
    expect(
      within(await screen.findByRole("alertdialog")).getByText(
        "Deixados de fora, de Soja: os tickets 1201 e 1202 continuam recusados e sem venda.",
      ),
    ).toBeInTheDocument();
  });

  it("asks for the sobra's price and asks before the harvest's end (AC-14, AC-16)", async () => {
    const user = userEvent.setup();
    servePreview(() =>
      aPreview({ harvest_ends_on: "2099-04-30", products: [aPreviewProduct({ price_per_sack: null, board_price_id: null })] }),
    );
    serveClosings(() => []);
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    await chooseBeyondStock();
    expect(await screen.findByText(/Não há lousa de Soja em vigor. Digite o preço da sobra./)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Fechar safra" }));
    expect(await screen.findByText("Informe o preço da sobra por saca.")).toBeInTheDocument();
    expect(screen.getByLabelText("Preço da sobra")).toHaveFocus();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();

    await user.type(screen.getByLabelText("Preço da sobra"), "11000");
    await user.click(screen.getByRole("button", { name: "Fechar safra" }));
    const dialog = await screen.findByRole("alertdialog", { name: "A safra termina em 30/04/2099. Fechar mesmo assim?" });
    expect(within(dialog).getByText("Você está fechando antes do fim da safra.")).toBeInTheDocument();
  });

  it.each([
    { api: "that answers null", surplus_value: null, total_result: null },
    { api: "from before #113, that answers 0", surplus_value: 0, total_result: 1_900_000 },
  ])("shows no total while the sobra has no price, with an API $api (#113 AC-8)", async ({ surplus_value, total_result }) => {
    const user = userEvent.setup();
    servePreview(() =>
      aPreview({ total_result, products: [aPreviewProduct({ price_per_sack: null, board_price_id: null, surplus_value })] }),
    );
    serveClosings(() => []);
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    await chooseBeyondStock();
    const price = await screen.findByLabelText("Preço da sobra");
    const total = screen.getByRole("heading", { name: "Resultado total" }).parentElement;
    const expectMissing = () => {
      expect(text(screen.getByText("Valor da sobra").parentElement)).toBe("Valor da sobra—não calculado");
      expect(text(total)).toBe("Resultado total—não calculadoFalta o preço da sobra de Soja.");
    };
    expectMissing();
    expect(await seriousAxeViolations(document.body)).toEqual([]);

    await user.type(price, "11800");
    expect(text(screen.getByText("Valor da sobra").parentElement)).toBe("Valor da sobraR$ 40.904,70");
    expect(text(total)).toBe("Resultado totalR$ 59.904,70Resultado bruto R$ 19.000,00  +  Sobra técnica R$ 40.904,70");

    await user.clear(price);
    expectMissing();
    await user.type(price, "0");
    expectMissing();
    await user.clear(price);
    await user.type(price, "99999999999999");
    expectMissing();
  });

  it("names every product whose sobra has no price, and asks none for a product without loads (#113 AC-8, AC-9)", async () => {
    const user = userEvent.setup();
    const unpriced = { price_per_sack: null, board_price_id: null, surplus_value: null };
    servePreview(() =>
      aPreview({
        total_result: null,
        products: [
          aPreviewProduct({ ...unpriced, product_id: "p-soy", product_name: "Soja", tickets: [aClosingTicket({ product_id: "p-soy" })] }),
          aPreviewProduct({
            ...unpriced,
            product_id: "p-corn",
            product_name: "Milho",
            tickets: [aClosingTicket({ product_id: "p-corn", ticket_id: TICKET_1202, ticket_scale_code: "1202" })],
          }),
        ],
      }),
    );
    serveClosings(() => []);
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    const both = "Falta escolher o que fazer com o grão que saiu além do estoque, de Soja e Milho.";
    expect(await screen.findByText(both)).toBeInTheDocument();
    const surplusOf = (name: string) =>
      within(screen.getByRole("group", { name: `O que fazer com o grão de ${name} que saiu além do estoque?` })).getByRole("radio", {
        name: "Sobra técnica",
      });
    await user.click(surplusOf("Soja"));
    expect(
      screen.getByText("Falta escolher o que fazer com o grão que saiu além do estoque, de Milho. Falta o preço da sobra de Soja."),
    ).toBeInTheDocument();
    await user.click(surplusOf("Milho"));
    expect(screen.getByText("Falta o preço da sobra de Soja e Milho.")).toBeInTheDocument();
    await user.click(screen.getByRole("checkbox", { name: "Incluir todas as cargas de Soja" }));
    expect(screen.getByText("Falta o preço da sobra de Milho.")).toBeInTheDocument();
    await user.click(screen.getByRole("checkbox", { name: "Incluir todas as cargas de Milho" }));
    expect(screen.queryByLabelText("Preço da sobra")).not.toBeInTheDocument();
    expect(text(screen.getByRole("heading", { name: "Resultado total" }).parentElement)).toBe(
      "Resultado totalR$ 38.000,00Resultado bruto R$ 38.000,00",
    );
  });

  it("refuses a price of 0 on its field, without confirming or sending (#113 AC-10)", async () => {
    const user = userEvent.setup();
    servePreview(() => aPreview({ products: [aPreviewProduct({ price_per_sack: null, board_price_id: null, surplus_value: null })] }));
    serveClosings(() => []);
    const close = serveClose(() => aClosing());
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    await chooseBeyondStock();
    await user.type(await screen.findByLabelText("Preço da sobra"), "0");
    await user.click(screen.getByRole("button", { name: "Fechar safra" }));
    expect(await screen.findByText("Informe um valor maior que zero.")).toBeInTheDocument();
    expect(screen.getByLabelText("Preço da sobra")).toHaveFocus();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(close.bodies).toEqual([]);
  });

  it("puts a price refused by the API under its field (AC-16)", async () => {
    const user = userEvent.setup();
    servePreview(() => aPreview());
    serveClosings(() => []);
    serveClose(() => ({ status: 422, body: errorBody("invalid", "O preço é grande demais.", "products.0.surplus_price_per_sack") }));
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });
    await chooseBeyondStock();

    await user.click(await screen.findByRole("button", { name: "Fechar safra" }));
    const dialog = await screen.findByRole("alertdialog");
    await user.click(within(dialog).getByRole("button", { name: "Fechar safra" }));
    expect(await screen.findByText("O preço é grande demais.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByLabelText("Preço da sobra")).toHaveFocus());
  });

  it("refreshes the loads when the proposal changed", async () => {
    const user = userEvent.setup();
    let reads = 0;
    servePreview(() => {
      reads += 1;
      return reads === 1 ? aPreview() : aPreview({ products: [aPreviewProduct({ tickets: aPreview().products[0]?.tickets.slice(0, 1) ?? [] })] });
    });
    serveClosings(() => []);
    serveClose(() => ({ status: 422, body: errorBody("invalid", "Ticket não proposto.", "products.0.excluded_ticket_ids") }));
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    await chooseBeyondStock();
    await user.click(screen.getByRole("checkbox", { name: "Incluir o ticket 1202" }));
    await user.click(screen.getByRole("button", { name: "Fechar safra" }));
    const dialog = await screen.findByRole("alertdialog");
    await user.click(within(dialog).getByRole("button", { name: "Fechar safra" }));
    expect(
      await within(dialog).findByText("As cargas propostas mudaram. A lista foi atualizada: confira e feche de novo."),
    ).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("checkbox", { name: "Incluir o ticket 1202" })).not.toBeInTheDocument());
    expect(within(dialog).getByRole("button", { name: "Fechar safra" })).toBeDisabled();
  });

  it("does not close without a choice, and says so on the field", async () => {
    const user = userEvent.setup();
    servePreview(() => aPreview());
    serveClosings(() => []);
    const close = serveClose(() => aClosing());
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    await user.click(await screen.findByRole("button", { name: "Fechar safra" }));
    expect(await screen.findByText("Escolha “Sobra técnica” ou “Cobrir com entrada”.")).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Sobra técnica" })).toHaveFocus();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(close.bodies).toEqual([]);
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("offers the sobra only to an owner", async () => {
    servePreview(() => aPreview());
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH, membership: restrictedTo("harvest_closing:create") });

    const surplus = await screen.findByRole("radio", { name: "Sobra técnica" });
    expect(surplus).toBeDisabled();
    expect(surplus).toHaveAccessibleDescription(/^Só o dono pode escolher/);
    expect(screen.getByRole("radio", { name: "Cobrir com entrada" })).toBeEnabled();
  });

  it.each([
    ["Sobra técnica", "technical_surplus", 12_000, "O estoque da companhia ganha 100,00 sc de Soja (sobra técnica)."],
    [
      "Cobrir com entrada",
      "missing_entry",
      null,
      "Falta entrada de 100,00 sc de Soja: o saldo da companhia continua negativo até você lançá-la.",
    ],
  ] as const)("asks the same of the company's own negative stock, without any load: %s", async (choice, sent, price, line) => {
    const user = userEvent.setup();
    servePreview(() =>
      aPreview({ products: [aPreviewProduct({ company_stock: -6_000_000, missing_quantity: 6_000_000, tickets: [] })] }),
    );
    serveClosings(() => []);
    const close = serveClose(() => aClosing());
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    expect(await screen.findByRole("heading", { name: "Estoque negativo de Soja" })).toBeInTheDocument();
    await chooseBeyondStock(choice);
    await user.click(screen.getByRole("button", { name: "Fechar safra" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(within(dialog).getByText(line)).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Fechar safra" }));
    await waitFor(() => expect(close.bodies).toHaveLength(1));
    expect(close.bodies[0]).toEqual({
      harvest_id: POSITION_HARVEST_ID,
      products: [
        {
          product_id: POSITION_PRODUCT_ID,
          beyond_stock: sent,
          beyond_stock_quantity: 6_000_000,
          surplus_price_per_sack: price,
          excluded_ticket_ids: [],
        },
      ],
    });
  });

  it("refreshes the figures when the stock went beyond what the form knew", async () => {
    const user = userEvent.setup();
    let reads = 0;
    servePreview(() => {
      reads += 1;
      return aPreview({ products: [aPreviewProduct({ company_stock: reads === 1 ? 30_000_000 : 0 })] });
    });
    serveClosings(() => []);
    serveClose(() => ({ status: 422, body: errorBody("invalid", "Escolha.", "products.0.beyond_stock") }));
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    await user.click(await screen.findByRole("button", { name: "Fechar safra" }));
    const dialog = await screen.findByRole("alertdialog");
    await user.click(within(dialog).getByRole("button", { name: "Fechar safra" }));
    expect(
      await within(dialog).findByText("O estoque da safra mudou. Os números foram atualizados: confira e feche de novo."),
    ).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    expect(await screen.findByRole("radio", { name: "Sobra técnica" })).not.toBeChecked();
  });

  it("shows the new quantity and asks again when a load was refused after the preview (AC-35)", async () => {
    const user = userEvent.setup();
    let reads = 0;
    servePreview(() => {
      reads += 1;
      return aPreview({ products: [aPreviewProduct({ company_stock: reads === 1 ? 5_799_000 : 0 })] });
    });
    serveClosings(() => []);
    const close = serveClose(() => ({ status: 422, body: errorBody("invalid", "Mudou.", "products.0.beyond_stock") }));
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });
    await chooseBeyondStock();
    await user.click(screen.getByRole("button", { name: "Fechar safra" }));
    const dialog = await screen.findByRole("alertdialog");
    await user.click(within(dialog).getByRole("button", { name: "Fechar safra" }));

    expect(
      await within(dialog).findByText("O estoque da safra mudou. Os números foram atualizados: confira e feche de novo."),
    ).toBeInTheDocument();
    expect(close.bodies[0]).toMatchObject({ products: [{ beyond_stock_quantity: 15_000_000 }] });
    expect(within(dialog).getByRole("button", { name: "Fechar safra" })).toBeDisabled();
    await user.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    expect(text((await screen.findByText("Saiu além do estoque", { selector: "dt" })).parentElement)).toBe(
      "Saiu além do estoque346,65 sc (20.799 kg)",
    );
    expect(screen.getByRole("radio", { name: "Sobra técnica" })).not.toBeChecked();
  });

  it("shows a conflict and a lost connection inside the confirmation (AC-13)", async () => {
    const user = userEvent.setup();
    servePreview(() => aPreview());
    serveClosings(() => []);
    serveClose(() => ({ status: 409, body: errorBody("conflict", "Outra pessoa fechou a safra agora.") }));
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });
    await chooseBeyondStock();

    await user.click(await screen.findByRole("button", { name: "Fechar safra" }));
    let dialog = await screen.findByRole("alertdialog");
    await user.click(within(dialog).getByRole("button", { name: "Fechar safra" }));
    expect(await within(dialog).findByText("Outra pessoa fechou a safra agora.")).toBeInTheDocument();
    expect(within(dialog).getByRole("link", { name: "Ver a safra" })).toHaveAttribute(
      "href",
      `/estoque/safras/${POSITION_HARVEST_ID}`,
    );
    expect(within(dialog).getByRole("button", { name: "Fechar safra" })).toBeDisabled();

    await user.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    server.use(http.post("/harvest-closings", () => HttpResponse.error()));
    await user.click(screen.getByRole("button", { name: "Fechar safra" }));
    dialog = await screen.findByRole("alertdialog");
    await user.click(within(dialog).getByRole("button", { name: "Fechar safra" }));
    expect(
      await within(dialog).findByText("Sem conexão com o servidor. Confira a internet e tente de novo."),
    ).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Fechar safra" })).toBeEnabled();
  });

  it("offers the closing in force when the harvest is already closed (AC-13)", async () => {
    const message = "A safra Soja 2025/26 já foi fechada em 30/04/2026. Reabra o fechamento para fechar de novo.";
    servePreview(() => ({ status: 422, body: errorBody("harvest_already_closed", message) }));
    serveClosings(() => [aClosing()]);
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(await screen.findByRole("link", { name: "Ver o fechamento" })).toHaveAttribute(
      "href",
      `/comercial/fechamentos-de-safra/${CLOSING_ID}`,
    );
    expect(screen.queryByRole("button", { name: "Fechar safra" })).not.toBeInTheDocument();
  });

  it("names the product in the unpriced warning when the harvest has more than one", async () => {
    servePreview(() =>
      aPreview({
        partial: true,
        products: [
          aPreviewProduct({ product_id: "p-soy", product_name: "Soja", tickets: [], sold_unpriced: 18_000_000 }),
          aPreviewProduct({ product_id: "p-corn", product_name: "Milho", tickets: [] }),
        ],
      }),
    );
    serveClosings(() => []);
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    expect(
      await screen.findByText(/Há 300,00 sc de Soja vendidas sem preço: o resultado fica parcial./),
    ).toBeInTheDocument();
  });

  it("says when there is no refused load and warns about unpriced grain (AC-8, AC-15)", async () => {
    servePreview(() => aPreview({ partial: true, products: [aPreviewProduct({ tickets: [], sold_unpriced: 18_000_000 })] }));
    serveClosings(() => []);
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    expect(
      await screen.findByText("Nenhuma carga da companhia foi recusada por falta de saldo."),
    ).toBeInTheDocument();
    expect(screen.getByText(/Há 300,00 sc vendidas sem preço: o resultado fica parcial./)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /Ver vendas sem preço.*abre em outra aba/ })).toHaveAttribute("target", "_blank");
    expect(screen.queryByLabelText("Preço da sobra")).not.toBeInTheDocument();
  });

  it.each([
    [1, "1 ticket ficou de fora", /Ver o ticket.*abre em outra aba/],
    [2, "2 tickets ficaram de fora", /Ver os tickets.*abre em outra aba/],
  ])("says how many tickets the review of the old ones left out (%i)", async (tickets_in_review, words, link) => {
    servePreview(() => aPreview({ tickets_in_review }));
    serveClosings(() => []);
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    expect(await screen.findByText(new RegExp(`^${words}`))).toBeInTheDocument();
    expect(screen.getByRole("link", { name: link })).toHaveAttribute("href", "/balanca/revisao?aba=mes-fechado");
  });

  it.each([
    [1, "1 ticket manual desta safra espera aprovação.*só pode ser aprovado se um dono reabrir a safra\\.$", /Ver o ticket.*abre em outra aba/],
    [3, "3 tickets manuais desta safra esperam aprovação.*só podem ser aprovados se um dono reabrir a safra\\.$", /Ver os tickets.*abre em outra aba/],
  ])("says how many manual tickets wait for approval, without blocking (%i)", async (tickets_awaiting_approval, words, link) => {
    servePreview(() => aPreview({ tickets_awaiting_approval }));
    serveClosings(() => []);
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    expect(await screen.findByText(new RegExp(`^${words}`))).toBeInTheDocument();
    expect(screen.getByRole("link", { name: link })).toHaveAttribute(
      "href",
      "/balanca/tickets?situacao=esperando_aprovacao&periodo=todos",
    );
    expect(screen.getByRole("button", { name: "Fechar safra" })).toBeEnabled();
  });

  it("tells a harvest closed and reopened before, with its history", async () => {
    servePreview(() => aPreview({ products: [aPreviewProduct({ carried_surplus_quantity: 20_799_000, carried_surplus_value: 4_159_800 })] }));
    serveClosings(() => [aClosing({ status: "reopened" })]);
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    expect(await screen.findByText("Esta safra já foi fechada e reaberta")).toBeInTheDocument();
    expect(await screen.findByRole("link", { name: "Ver o histórico de fechamentos" })).toHaveAttribute(
      "href",
      `/comercial/fechamentos-de-safra/${CLOSING_ID}`,
    );
    expect(screen.getByText("Sobra já lançada: 346,65 sc (20.799 kg) · R$ 41.598,00")).toBeInTheDocument();
    expect(
      screen.getByText(
        /inclui as cargas recusadas depois do anterior e as que ficaram sem entrada ou de fora\. Confira a lista\.$/,
      ),
    ).toBeInTheDocument();

    await chooseBeyondStock();
    await userEvent.click(screen.getByRole("button", { name: "Fechar safra" }));
    expect(
      within(await screen.findByRole("alertdialog")).getByText(
        /^Este fechamento inclui as cargas recusadas depois do fechamento .+ e as que ficaram sem entrada ou de fora\./,
      ),
    ).toBeInTheDocument();
  });

  it("takes every load, on a phone, from a box outside the hidden header", async () => {
    setViewportWidth(360);
    servePreview(() => aPreview());
    serveClosings(() => []);
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    const all = await screen.findByRole("checkbox", { name: "Incluir todas as cargas de Soja" });
    expect(screen.getByRole("table", { name: /^Cargas recusadas/ })).not.toContainElement(all);
    expect(screen.getByText("Incluir todas as cargas")).toHaveAttribute("for", all.id);
    await userEvent.click(all);
    expect(all).not.toBeChecked();
    expect(screen.getByRole("checkbox", { name: "Incluir o ticket 1201" })).not.toBeChecked();
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("hides the choice on a farm with nothing beyond the stock", async () => {
    servePreview(() => aPreview({ products: [aPreviewProduct({ tickets: [] })] }));
    serveClosings(() => []);
    renderInCompany(
      <NuqsTestingAdapter searchParams={SEARCH}>
        <HarvestClosingFormPage />
      </NuqsTestingAdapter>,
      { company: aCompany({ kind: "farm" }) },
    );
    expect(await screen.findByRole("heading", { level: 1, name: "Fechar safra Soja 2025/26" })).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Cargas recusadas de Soja" })).not.toBeInTheDocument();
  });

  it("sends a member without the reports to a notice after closing", async () => {
    const user = userEvent.setup();
    servePreview(() => aPreview());
    serveClose(() => aClosing());
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH, membership: restrictedTo("harvest_closing:create") });

    await chooseBeyondStock("Cobrir com entrada");
    await user.click(await screen.findByRole("button", { name: "Fechar safra" }));
    await user.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Fechar safra" }));
    expect(await screen.findByText("Peça a quem pode ver os relatórios financeiros para abrir o fechamento.")).toBeInTheDocument();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("refuses without the permission and goes to the harvests without a harvest", async () => {
    const { unmount } = renderPage(<HarvestClosingFormPage />, {
      searchParams: SEARCH,
      membership: restrictedTo("finance_report:read"),
    });
    expect(await screen.findByRole("heading", { name: /permissão/i })).toBeInTheDocument();
    unmount();

    renderPage(<HarvestClosingFormPage />);
    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/estoque/safras"));
  });

  it("shows a removed harvest as not found", async () => {
    servePreview(() => ({ status: 404, body: errorBody("not_found", "Não encontrado.") }));
    serveClosings(() => []);
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });
    expect(await screen.findByRole("heading", { name: "Safra não encontrada" })).toBeInTheDocument();
  });
});

describe("the company's grain outside the harvest", () => {
  const TITLE = "Grão da companhia fora desta safra";
  const OLDER_ID = "01960000-0000-7000-8000-0000000007h1";
  const withoutHarvest = { harvest_id: null, harvest_name: null, quantity: 6_000_000, earlier: true };
  const older = { harvest_id: OLDER_ID, harvest_name: "Soja 2024/25", quantity: 2_400_000, earlier: true };
  const newer = {
    harvest_id: "01960000-0000-7000-8000-0000000007h2",
    harvest_name: "Soja 2026/27",
    quantity: 1_800_000,
    earlier: false,
  };

  async function findNotice() {
    return within((await screen.findByText(TITLE)).parentElement!);
  }

  function beyond() {
    return text(screen.getByText("Saiu além do estoque", { selector: "dt" }).parentElement);
  }

  it("says where it is and how to bring it, and leaves the account as it was", async () => {
    servePreview(() => aPreview({ products: [aPreviewProduct({ outside_stock: [withoutHarvest, older, newer] })] }));
    serveClosings(() => []);
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    const notice = await findNotice();
    for (const [name, amount, harvest] of [
      ["Sem safra", "100,00 sc", "sem-safra"],
      ["Soja 2024/25", "40,00 sc", OLDER_ID],
    ]) {
      expect(notice.getByText(`${name}: ${amount}`)).toBeInTheDocument();
      expect(notice.getByRole("link", { name: `Registrar correção de safra (${name}, abre em outra aba)` })).toHaveAttribute(
        "href",
        `/estoque/movimentos/novo?tipo=transfer&produto=${POSITION_PRODUCT_ID}&dono=companhia&safra=${harvest}`,
      );
    }
    expect(notice.getByText("Soja 2026/27: 30,00 sc")).toBeInTheDocument();
    expect(notice.getAllByRole("link")).toHaveLength(2);
    expect(
      notice.getByText(
        "No movimento, escolha “Correção de dono ou safra” e, em “Para”, a safra Soja 2025/26. Passe no máximo o que saiu além do estoque e volte aqui: a conta se atualiza.",
      ),
    ).toBeInTheDocument();
    expect(notice.getByText(/^Se a safra de origem já foi fechada/)).toBeInTheDocument();
    expect(notice.getByText(/^De safra que começou depois: não passe para esta/)).toBeInTheDocument();
    expect(beyond()).toBe("Saiu além do estoque346,65 sc (20.799 kg)");
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("sends who can't correct the stock to who can", async () => {
    servePreview(() => aPreview({ products: [aPreviewProduct({ outside_stock: [older] })] }));
    renderPage(<HarvestClosingFormPage />, {
      searchParams: SEARCH,
      membership: restrictedTo(
        "harvest_closing:create",
        "stock_balance:read",
        "stock_entry_exit:create",
        "product:read",
        "harvest:read",
      ),
    });

    const notice = await findNotice();
    expect(
      notice.getByText("Peça a quem pode corrigir o estoque para passar este grão para a safra Soja 2025/26."),
    ).toBeInTheDocument();
    expect(notice.queryByRole("link")).not.toBeInTheDocument();
    expect(notice.queryByText(/Correção de dono ou safra|safra de origem/)).not.toBeInTheDocument();
  });

  it.each([
    ["none is outside", { outside_stock: [] }],
    ["the person can't see the balances", { outside_stock: null }],
    ["the stock covers the loads", { outside_stock: [withoutHarvest], company_stock: 30_000_000 }],
  ])("says nothing when %s", async (_, product) => {
    servePreview(() => aPreview({ products: [aPreviewProduct(product)] }));
    serveClosings(() => []);
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    expect(await screen.findByText("Saiu além do estoque", { selector: "dt" })).toBeInTheDocument();
    expect(screen.queryByText(TITLE)).not.toBeInTheDocument();
  });

  it("goes away with the loads left out, and speaks of no closed harvest for grain without one", async () => {
    servePreview(() => aPreview({ products: [aPreviewProduct({ outside_stock: [withoutHarvest] })] }));
    serveClosings(() => []);
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    expect((await findNotice()).queryByText(/safra de origem/)).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("checkbox", { name: "Incluir todas as cargas de Soja" }));
    expect(screen.queryByText(TITLE)).not.toBeInTheDocument();
  });

  it("updates the account once the grain was brought and the page reads again", async () => {
    let brought = false;
    servePreview(() =>
      aPreview({
        products: [aPreviewProduct(brought ? { company_stock: 6_000_000 } : { outside_stock: [withoutHarvest] })],
      }),
    );
    serveClosings(() => []);
    const { queryClient } = renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    await findNotice();
    brought = true;
    await act(() => queryClient.invalidateQueries());
    await waitFor(() => expect(beyond()).toBe("Saiu além do estoque246,65 sc (14.799 kg)"));
    expect(screen.queryByText(TITLE)).not.toBeInTheDocument();
  });
});

describe("closing texts", () => {
  it("lists ticket codes and unpriced sacas", () => {
    expect(ticketCodes(["1201"])).toBe("1201");
    expect(ticketCodes(["1201", "1202"])).toBe("1201 e 1202");
    expect(ticketCodes(["1", "2", "3"])).toBe("1, 2 e 3");
    expect(ticketCodes(["1", "2", "3", "4", "5"])).toBe("1, 2, 3 e mais 2");
    expect(text({ textContent: unpricedText(60_000, "sold") } as Element)).toBe("1,00 sc vendida sem preço");
    expect(text({ textContent: unpricedText(18_000_000, "bought") } as Element)).toBe("300,00 sc compradas sem preço");
  });
});
