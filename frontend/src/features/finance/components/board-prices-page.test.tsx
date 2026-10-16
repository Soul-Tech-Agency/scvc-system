import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aProduct, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { BOARD_PRICE_ID, CORN_ID, SOY_ID, aBoardPrice } from "../test/factories";
import { renderPage, serveBoardPrices, serveProducts, type Served } from "../test/helpers";
import { BoardPricesPage } from "./board-prices-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

const soyNow = aBoardPrice({ price_per_sack: 12_150, effective_at: "2026-03-10T17:00:00Z", created_at: "2026-03-10T17:02:00Z" });
const soyMorning = aBoardPrice({ id: "bp2", effective_at: "2026-03-10T11:00:00Z", created_at: "2026-03-10T10:58:00Z" });
const corn = aBoardPrice({
  id: "bp3",
  product_id: CORN_ID,
  product_name: "Milho",
  price_per_sack: 5_800,
  effective_at: "2026-03-10T11:00:00Z",
});

function historyOf(record: Served): URLSearchParams | undefined {
  return record.queries.filter((query) => !query.has("in_effect_at")).at(-1);
}

function plain(element: Element | null | undefined): string {
  return (element?.textContent ?? "").replace(/ /g, " ");
}

function setup({ current = [soyNow, corn], history = [soyNow, soyMorning, corn] } = {}) {
  serveProducts([aProduct({ id: SOY_ID }), aProduct({ id: CORN_ID, name: "Milho", subcategory: "corn" })]);
  return serveBoardPrices((query) => (query.has("in_effect_at") ? current : history));
}

describe("BoardPricesPage", () => {
  it("shows the lousa in effect now and the history of the last 7 days", async () => {
    const prices = setup();
    renderPage(<BoardPricesPage />);

    const current = await screen.findByRole("table", { name: "Lousa em vigor agora" });
    expect(plain(within(current).getAllByRole("row")[1])).toContain("Soja");
    expect(plain(within(current).getAllByRole("row")[1])).toContain("R$ 121,50 / sc");
    expect(within(current).getByRole("button", { name: "Atualizar a lousa de Soja" })).toBeInTheDocument();
    const history = await screen.findByRole("table", { name: "Histórico da lousa" });
    expect(within(history).getAllByRole("row")).toHaveLength(4);
    expect(within(history).getByRole("button", { name: "Ações da lousa de Soja de 10/03/2026 14:00" })).toBeInTheDocument();
    expect(screen.getByText("A lousa não se edita: um preço novo é uma lousa nova.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Editar/ })).not.toBeInTheDocument();

    const inEffect = prices.queries.find((query) => query.has("in_effect_at"));
    expect(inEffect?.get("per_page")).toBe("100");
    expect(inEffect?.get("in_effect_at")).toMatch(/-03:00$/);
    const list = prices.queries.filter((query) => !query.has("in_effect_at")).at(-1);
    expect(list?.get("from")).toMatch(/T00:00:00\.000-03:00$/);
    expect(list?.get("to")).toMatch(/T23:59:59\.999-03:00$/);
  });

  it("opens the dialog with the product of the row and offers the row actions", async () => {
    setup();
    renderPage(<BoardPricesPage />, { membership: restrictedTo("board_price:read", "board_price:create", "purchase:read") });

    await userEvent.click(await screen.findByRole("button", { name: "Atualizar a lousa de Milho" }));
    const dialog = await screen.findByRole("dialog", { name: "Lançar lousa" });
    await waitFor(() => expect(within(dialog).getByRole("textbox", { name: "Preço por saca" })).toHaveFocus());
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));

    await userEvent.click(screen.getByRole("button", { name: "Ações da lousa de Soja de 10/03/2026 08:00" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getByRole("menuitem", { name: "Lançar outra lousa de Soja" })).toBeInTheDocument();
    expect(within(menu).getByRole("menuitem", { name: "Ver compras de Soja" })).toHaveAttribute(
      "href",
      `/comercial/compras?produto=${SOY_ID}`,
    );
    expect(within(menu).queryByRole("menuitem", { name: "Remover" })).not.toBeInTheDocument();
    expect(within(menu).queryByRole("menuitem", { name: "Ver histórico" })).not.toBeInTheDocument();
  });

  it("is read only without board_price:create", async () => {
    setup();
    renderPage(<BoardPricesPage />, { membership: restrictedTo("board_price:read") });
    await screen.findByRole("table", { name: "Lousa em vigor agora" });
    expect(screen.queryByRole("button", { name: "Lançar lousa" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Atualizar a lousa/ })).not.toBeInTheDocument();
  });

  it("explains the lousa when none was ever posted", async () => {
    setup({ current: [], history: [] });
    renderPage(<BoardPricesPage />);
    expect(await screen.findByRole("heading", { name: "Nenhuma lousa lançada" })).toBeInTheDocument();
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: "Lançar lousa" })).toHaveLength(2);
  });

  it("says when the filters find nothing and clears them", async () => {
    const prices = setup({ history: [] });
    renderPage(<BoardPricesPage />, { searchParams: `?produto=${CORN_ID}&periodo=hoje` });
    expect(await screen.findByRole("heading", { name: "Nada encontrado" })).toBeInTheDocument();
    expect(historyOf(prices)?.get("product_id")).toBe(CORN_ID);
    await userEvent.click(screen.getAllByRole("button", { name: "Limpar filtros" })[0] as HTMLElement);
    await waitFor(() => expect(historyOf(prices)?.has("product_id")).toBe(false));
    expect(historyOf(prices)?.get("from")).not.toBeNull();
  });

  it("removes an entry and explains one already used", async () => {
    const success = vi.spyOn(notify, "success");
    setup();
    let attempts = 0;
    server.use(
      http.delete("/board-prices/{id}", ({ response }) => {
        attempts += 1;
        if (attempts === 1) {
          return response(422).json(
            errorBody("board_price_in_use", "A lousa já foi usada por uma compra ou venda e não pode ser removida."),
          );
        }
        return response(200).json({ data: soyMorning });
      }),
    );
    renderPage(<BoardPricesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações da lousa de Soja de 10/03/2026 08:00" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover a lousa de Soja de 10/03/2026 08:00?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("A lousa já foi usada por uma compra ou venda e não pode ser removida.");
    expect(alert).toHaveTextContent(
      "Uma compra ou venda já usou este preço. Para corrigir o preço de agora, lance uma lousa nova.",
    );

    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Lousa removida."));
    await waitFor(() => expect(screen.getByRole("heading", { name: "Histórico" })).toHaveFocus());
    expect(attempts).toBe(2);
    expect(BOARD_PRICE_ID).toBeTruthy();
  });

  it("shows the forbidden state without board_price:read", () => {
    setup();
    renderPage(<BoardPricesPage />, { membership: restrictedTo("contract:read") });
    expect(screen.getByRole("heading", { name: /permissão/i })).toBeInTheDocument();
  });

  it("shows the API's message when the history fails", async () => {
    serveProducts([]);
    server.use(
      http.get("/board-prices", ({ request, response }) => {
        if (new URL(request.url).searchParams.has("in_effect_at")) {
          return response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 1 } });
        }
        return response(500).json(errorBody("internal", "Erro interno. Tente novamente."));
      }),
    );
    renderPage(<BoardPricesPage />);
    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });
});
