import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { afterEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { POSITION_HARVEST_ID, POSITION_PRODUCT_ID } from "../test/employee-payments";
import { chooseBeyondStock, renderPage } from "../test/helpers";
import {
  CLOSING_ID,
  TICKET_1201,
  TICKET_1202,
  aClosing,
  aPreview,
  aPreviewProduct,
  serveClose,
  serveClosing,
  serveClosings,
  servePreview,
} from "../test/harvest-closings";
import { HarvestClosingFormPage } from "./harvest-closing-form-page";
import { HarvestClosingPage } from "./harvest-closing-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const SEARCH = `?safra=${POSITION_HARVEST_ID}`;

function text(element: Element | null | undefined): string {
  return (element?.textContent ?? "").replace(/[  ]/g, " ");
}

function sumLine(label: string): string {
  return text(screen.getByText(label, { selector: "dt" }).parentElement);
}

afterEach(() => {
  resetNavigation();
  vi.restoreAllMocks();
});

describe("Fechar safra (QA)", () => {
  it("discounts the company's own stock from the sobra (AC-5)", async () => {
    servePreview(() => aPreview({ products: [aPreviewProduct({ company_stock: 6_000_000 })] }));
    serveClosings(() => []);
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    expect(await screen.findByText("Cargas incluídas", { selector: "dt" })).toBeInTheDocument();
    expect(sumLine("Cargas incluídas")).toBe("Cargas incluídas346,65 sc (20.799 kg)");
    expect(sumLine("Menos o estoque da companhia na safra")).toBe("Menos o estoque da companhia na safra100,00 sc (6.000 kg)");
    expect(sumLine("Saiu além do estoque")).toBe("Saiu além do estoque246,65 sc (14.799 kg)");
    await chooseBeyondStock();
    expect(text(screen.getByText("Valor da sobra").parentElement)).toBe("Valor da sobraR$ 29.598,00");
  });

  it("adds the company's own negative stock to the loads, as the closing does", async () => {
    servePreview(() =>
      aPreview({ products: [aPreviewProduct({ company_stock: -6_000_000, missing_quantity: 26_799_000 })] }),
    );
    serveClosings(() => []);
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    expect(await screen.findByText("Cargas incluídas", { selector: "dt" })).toBeInTheDocument();
    expect(sumLine("Mais o estoque negativo da companhia na safra")).toBe(
      "Mais o estoque negativo da companhia na safra100,00 sc (6.000 kg)",
    );
    expect(sumLine("Saiu além do estoque")).toBe("Saiu além do estoque446,65 sc (26.799 kg)");
  });

  it("closes without a price when the company's stock covers the loads", async () => {
    const user = userEvent.setup();
    servePreview(() => aPreview({ products: [aPreviewProduct({ company_stock: 30_000_000 })] }));
    serveClosings(() => []);
    const close = serveClose(() => aClosing());
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    expect(await screen.findByText("Saiu além do estoque", { selector: "dt" })).toBeInTheDocument();
    expect(sumLine("Saiu além do estoque")).toBe("Saiu além do estoque0,00 sc (0 kg)");
    expect(screen.queryByRole("radio")).not.toBeInTheDocument();
    expect(screen.queryByLabelText("Preço da sobra")).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Fechar safra" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Fechar a safra Soja 2025/26?" });
    expect(
      within(dialog).getByText(
        "Os tickets 1201 e 1202 são lançados de novo e viram vendas: o estoque da companhia já cobre essas cargas.",
      ),
    ).toBeInTheDocument();
    expect(within(dialog).queryByText(/sobra técnica\)/)).not.toBeInTheDocument();
    expect(within(dialog).queryByText(/não tem estorno/)).not.toBeInTheDocument();
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);

    await user.click(within(dialog).getByRole("button", { name: "Fechar safra" }));
    await waitFor(() => expect(close.bodies).toHaveLength(1));
    expect(close.bodies[0]).toEqual({
      harvest_id: POSITION_HARVEST_ID,
      products: [{ product_id: POSITION_PRODUCT_ID, beyond_stock: null, beyond_stock_quantity: 0, surplus_price_per_sack: null, excluded_ticket_ids: [] }],
    });
  });

  it("leaves every load out from the header checkbox", async () => {
    const user = userEvent.setup();
    servePreview(() => aPreview());
    serveClosings(() => []);
    const close = serveClose(() => aClosing());
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    await user.click(await screen.findByRole("checkbox", { name: "Incluir todas as cargas de Soja" }));
    expect(screen.getByRole("checkbox", { name: "Incluir o ticket 1201" })).not.toBeChecked();
    expect(screen.getByText("Nenhuma carga incluída.")).toBeInTheDocument();
    expect(screen.getByText("0 de 2 cargas incluídas. As que você tirar continuam recusadas pelo estoque.")).toBeInTheDocument();
    expect(screen.queryByLabelText("Preço da sobra")).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Fechar safra" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(within(dialog).queryByText(/viram? vendas?/)).not.toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Fechar safra" }));
    await waitFor(() => expect(close.bodies).toHaveLength(1));
    expect(close.bodies[0]).toEqual({
      harvest_id: POSITION_HARVEST_ID,
      products: [
        {
          product_id: POSITION_PRODUCT_ID,
          beyond_stock: null,
          beyond_stock_quantity: 0,
          surplus_price_per_sack: null,
          excluded_ticket_ids: [TICKET_1201, TICKET_1202],
        },
      ],
    });
  });

  it("puts the lousa's price back", async () => {
    const user = userEvent.setup();
    servePreview(() => aPreview());
    serveClosings(() => []);
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    await chooseBeyondStock();
    const price = await screen.findByLabelText("Preço da sobra");
    await user.clear(price);
    await user.type(price, "10000");
    await user.tab();
    expect(text(screen.getByText("Valor da sobra").parentElement)).toBe("Valor da sobraR$ 34.665,00");
    await user.click(screen.getByRole("button", { name: /Voltar para a lousa \(R\$.120,00\)/ }));
    expect(price).toHaveValue("120,00");
    expect(screen.queryByRole("button", { name: /Voltar para a lousa/ })).not.toBeInTheDocument();
  });

  it("shows the closing in force when the close answers already closed", async () => {
    const user = userEvent.setup();
    const message = "A safra Soja 2025/26 já foi fechada em 30/04/2026. Reabra o fechamento para fechar de novo.";
    servePreview(() => aPreview());
    let closings: ReturnType<typeof aClosing>[] = [];
    serveClosings(() => closings);
    serveClose(() => {
      closings = [aClosing()];
      return { status: 422, body: { error: { code: "harvest_already_closed", message } } };
    });
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    await chooseBeyondStock();
    await user.click(await screen.findByRole("button", { name: "Fechar safra" }));
    const dialog = await screen.findByRole("alertdialog");
    await user.click(within(dialog).getByRole("button", { name: "Fechar safra" }));
    expect(await within(dialog).findByText(message)).toBeInTheDocument();
    expect(await within(dialog).findByRole("link", { name: "Ver o fechamento" })).toHaveAttribute(
      "href",
      `/comercial/fechamentos-de-safra/${CLOSING_ID}`,
    );
    expect(within(dialog).getByRole("button", { name: "Fechar safra" })).toBeDisabled();
  });

  it("shows a forbidden close as a toast", async () => {
    const user = userEvent.setup();
    const error = vi.spyOn(notify, "error");
    servePreview(() => aPreview());
    serveClosings(() => []);
    serveClose(() => ({ status: 403, body: { error: { code: "forbidden", message: "Você não tem permissão para isso." } } }));
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    await chooseBeyondStock();
    await user.click(await screen.findByRole("button", { name: "Fechar safra" }));
    await user.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Fechar safra" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith("Você não tem permissão para isso."));
  });

  it("goes to the closing without showing the harvest as already closed", async () => {
    const user = userEvent.setup();
    const message = "A safra Soja 2025/26 já foi fechada em 30/04/2026. Reabra o fechamento para fechar de novo.";
    let closed = false;
    servePreview(() => (closed ? { status: 422, body: { error: { code: "harvest_already_closed", message } } } : aPreview()));
    serveClosings(() => []);
    serveClose(() => {
      closed = true;
      return aClosing();
    });
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    await chooseBeyondStock();
    await user.click(await screen.findByRole("button", { name: "Fechar safra" }));
    await user.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Fechar safra" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/comercial/fechamentos-de-safra/${CLOSING_ID}`));
    expect(screen.queryByText(message)).not.toBeInTheDocument();
  });

  it("hides Ver a safra on a conflict from a member who may not see the harvests", async () => {
    const user = userEvent.setup();
    servePreview(() => aPreview());
    serveClose(() => ({ status: 409, body: { error: { code: "conflict", message: "Outra pessoa fechou a safra agora." } } }));
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH, membership: restrictedTo("harvest_closing:create") });

    await chooseBeyondStock("Cobrir com entrada");
    await user.click(await screen.findByRole("button", { name: "Fechar safra" }));
    const dialog = await screen.findByRole("alertdialog");
    await user.click(within(dialog).getByRole("button", { name: "Fechar safra" }));
    expect(await within(dialog).findByText("Outra pessoa fechou a safra agora.")).toBeInTheDocument();
    expect(within(dialog).queryByRole("link", { name: "Ver a safra" })).not.toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Fechar safra" })).toBeDisabled();
  });

  it("goes back to the harvest on Cancelar", async () => {
    const user = userEvent.setup();
    servePreview(() => aPreview());
    serveClosings(() => []);
    renderPage(<HarvestClosingFormPage />, { searchParams: SEARCH });

    await user.click(await screen.findByRole("button", { name: "Cancelar" }));
    expect(router.push).toHaveBeenCalledWith(`/estoque/safras/${POSITION_HARVEST_ID}`);
  });
});

describe("Reabrir safra (QA)", () => {
  async function openReopen(user: ReturnType<typeof userEvent.setup>) {
    await user.click(await screen.findByRole("button", { name: "Mais ações do fechamento" }));
    await user.click(await screen.findByRole("menuitem", { name: "Reabrir safra" }));
    return screen.findByRole("dialog", { name: "Reabrir a safra Soja 2025/26?" });
  }

  it("has no serious axe violation with the dialog open", async () => {
    const user = userEvent.setup();
    serveClosing(() => aClosing());
    serveClosings(() => [aClosing()]);
    renderPage(<HarvestClosingPage id={CLOSING_ID} />);

    const dialog = await openReopen(user);
    await user.click(within(dialog).getByRole("button", { name: "Reabrir safra" }));
    expect(await within(dialog).findByText("Informe o motivo da reabertura.")).toBeInTheDocument();
    expect(within(dialog).getByLabelText("Motivo da reabertura")).toHaveAccessibleDescription(
      expect.stringContaining("Informe o motivo da reabertura.") as unknown as string,
    );
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
  });

  it("refuses a reason over the technical ceiling", async () => {
    const user = userEvent.setup();
    serveClosing(() => aClosing());
    serveClosings(() => [aClosing()]);
    renderPage(<HarvestClosingPage id={CLOSING_ID} />);

    const dialog = await openReopen(user);
    const reason = within(dialog).getByLabelText("Motivo da reabertura");
    await user.click(reason);
    await user.paste("a".repeat(10_001));
    await user.click(within(dialog).getByRole("button", { name: "Reabrir safra" }));
    expect(await within(dialog).findByText("O motivo é longo demais. Resuma o texto.")).toBeInTheDocument();
  });

  it("sends the same reason again after a lost connection", async () => {
    const user = userEvent.setup();
    const error = vi.spyOn(notify, "error");
    serveClosing(() => aClosing());
    serveClosings(() => [aClosing()]);
    let calls = 0;
    server.use(
      http.post("/harvest-closings/{id}/reopen", () => {
        calls += 1;
        return HttpResponse.error();
      }),
    );
    renderPage(<HarvestClosingPage id={CLOSING_ID} />);

    const dialog = await openReopen(user);
    await user.type(within(dialog).getByLabelText("Motivo da reabertura"), "Compra registrada depois");
    await user.click(within(dialog).getByRole("button", { name: "Reabrir safra" }));
    expect(
      await within(dialog).findByText("Sem conexão com o servidor. Confira a internet e tente de novo."),
    ).toBeInTheDocument();
    expect(within(dialog).getByLabelText("Motivo da reabertura")).toHaveValue("Compra registrada depois");
    expect(calls).toBe(1);

    await user.click(within(dialog).getByRole("button", { name: "Reabrir safra" }));
    await waitFor(() => expect(calls).toBe(2));
    expect(error).not.toHaveBeenCalled();
  });
});
