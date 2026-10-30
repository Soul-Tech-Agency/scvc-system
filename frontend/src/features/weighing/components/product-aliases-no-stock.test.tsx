import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, setLocation } from "@/test/navigation";

import { aProductAlias, aScale } from "../test/factories";
import { lastQuery, renderPage, serveProductAliases, serveScales } from "../test/helpers";
import { ProductAliasesPage } from "./product-aliases-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const lenha = aProductAlias({ id: "pa7", name: "LENHA", external_id: "7" });
const marked = aProductAlias({ id: "pa8", name: "LENHA EUCALIPTO", external_id: "8", no_stock: true });
const soja = aProductAlias({ id: "pa1", name: "SOJA", external_id: "1", product_id: "p9", product_name: "Soja" });

async function openMenu(name: string) {
  await userEvent.click(await screen.findByRole("button", { name }));
  return screen.findByRole("menu");
}

describe("ProductAliasesPage: não vai ao estoque (firewood AC-5, AC-6)", () => {
  beforeEach(() => {
    resetNavigation();
    setLocation("/balanca/codigos/produtos");
    serveScales([aScale()]);
    vi.restoreAllMocks();
  });

  it("states the mark in the list, without a link button", async () => {
    serveProductAliases([marked]);
    renderPage(<ProductAliasesPage />, { searchParams: "?vinculado=todos" });

    const row = within(await screen.findByRole("table")).getAllByRole("row")[1];
    expect(row).toHaveTextContent("Não vai ao estoque");
    expect(row).not.toHaveTextContent("Sem vínculo");
    expect(within(row).queryByRole("button", { name: /Vincular/ })).not.toBeInTheDocument();
  });

  it("offers to mark an unlinked code, explains the effect, and sends only no_stock", async () => {
    serveProductAliases([lenha]);
    const success = vi.spyOn(notify, "success");
    const bodies: unknown[] = [];
    server.use(
      http.patch("/product-aliases/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: { ...lenha, no_stock: true } });
      }),
    );
    renderPage(<ProductAliasesPage />);

    const menu = await openMenu("Ações de LENHA (código 7)");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Marcar «não vai ao estoque»" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Marcar «LENHA» como «não vai ao estoque»?" });
    expect(dialog).toHaveTextContent("passam a «Fora do estoque», sem alerta");
    expect(dialog).toHaveTextContent("ficam de fora do total de sacas");
    expect(dialog).toHaveTextContent("Os que já foram lançados no estoque não mudam.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Marcar" }));

    await waitFor(() => expect(bodies).toEqual([{ no_stock: true }]));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Código marcado como não vai ao estoque."));
  });

  it("blocks the mark on a code linked to a product, saying to undo the link first", async () => {
    serveProductAliases([soja]);
    renderPage(<ProductAliasesPage />, { searchParams: "?vinculado=todos" });

    const menu = await openMenu("Ações de SOJA (código 1)");
    const item = within(menu).getByRole("menuitem", { name: /Marcar «não vai ao estoque»/ });
    expect(item).toHaveAttribute("aria-disabled", "true");
    expect(item).toHaveTextContent("Desfaça o vínculo antes.");
  });

  it("offers only the unmark on a marked code, and sends no_stock false", async () => {
    serveProductAliases([marked]);
    const success = vi.spyOn(notify, "success");
    const bodies: unknown[] = [];
    server.use(
      http.patch("/product-aliases/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: { ...marked, no_stock: false } });
      }),
    );
    renderPage(<ProductAliasesPage />, { searchParams: "?vinculado=todos" });

    const menu = await openMenu("Ações de LENHA EUCALIPTO (código 8)");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
      "Desmarcar «não vai ao estoque»",
      "Ver tickets",
      "Ver histórico",
    ]);
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Desmarcar «não vai ao estoque»" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(dialog).toHaveTextContent("Os que já ficaram «Fora do estoque» continuam como estão.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Desmarcar" }));

    await waitFor(() => expect(bodies).toEqual([{ no_stock: false }]));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Marca removida."));
  });

  it("shows the API's message when the mark is refused with no_stock_with_product", async () => {
    serveProductAliases([lenha]);
    server.use(
      http.patch("/product-aliases/{id}", ({ response }) =>
        response(422).json(
          errorBody("no_stock_with_product", "Desvincule o produto antes de marcar como não vai ao estoque."),
        ),
      ),
    );
    renderPage(<ProductAliasesPage />);

    const menu = await openMenu("Ações de LENHA (código 7)");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Marcar «não vai ao estoque»" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Marcar" }));

    expect(
      await within(dialog).findByText("Desvincule o produto antes de marcar como não vai ao estoque."),
    ).toBeInTheDocument();
  });

  it("filters by no_stock and sends the flag to the API", async () => {
    const served = serveProductAliases([marked]);
    renderPage(<ProductAliasesPage />, { searchParams: "?vinculado=todos&semestoque=true" });

    expect(await screen.findByRole("combobox", { name: "Estoque: Não vão ao estoque" })).toBeInTheDocument();
    await waitFor(() => expect(lastQuery(served).get("no_stock")).toBe("true"));
  });

  it("does not send no_stock when the filter is off", async () => {
    const served = serveProductAliases([lenha]);
    renderPage(<ProductAliasesPage />);

    await screen.findByRole("combobox", { name: "Estoque: Todos" });
    expect(lastQuery(served).has("no_stock")).toBe(false);
  });
});
