import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aProduct, errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { lastQuery, renderPage, serveProducts } from "../test/helpers";
import { ProductsPage } from "./products-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const soja = aProduct({ id: "p1" });
const diesel = aProduct({ id: "p2", name: "Diesel S10", category: "fuel", subcategory: "diesel_s10", unit: "liter" });
const lona = aProduct({ id: "p3", name: "Lona", category: "other", subcategory: null, unit: "unit" });

async function openActions(name: string) {
  await userEvent.click(await screen.findByRole("button", { name: `Ações de ${name}` }));
  return screen.getByRole("menu");
}

describe("ProductsPage", () => {
  beforeEach(() => resetNavigation());

  it("lists the products with their category, type, and unit", async () => {
    serveProducts(() => [soja, diesel, lona], 58);
    renderPage(<ProductsPage />);

    expect(screen.getByRole("heading", { level: 1, name: "Produtos" })).toBeInTheDocument();
    const table = await screen.findByRole("table", { name: "Lista de produtos" });
    const rows = within(table).getAllByRole("row");
    expect(within(rows[1]).getByRole("link", { name: "Soja" })).toHaveAttribute("href", "/estoque/produtos/p1");
    expect(rows[1]).toHaveTextContent("Grãos");
    expect(within(rows[2]).getByTitle("litro")).toHaveTextContent("L");
    expect(rows[3]).toHaveTextContent("Outros");
    expect(rows[3]).toHaveTextContent("—");
    expect(screen.getByText("58 produtos")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Novo produto" })).toHaveAttribute("href", "/estoque/produtos/novo");
  });

  it("searches and filters by category through the URL, going back to page 1", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const served = serveProducts((query) => (query.get("search") ? [diesel] : [soja, diesel]));
    renderPage(<ProductsPage />, { searchParams: "?pagina=2", onUrlUpdate });

    await screen.findByRole("table", { name: "Lista de produtos" });
    expect(lastQuery(served).get("page")).toBe("2");
    await userEvent.type(screen.getByRole("textbox", { name: "Buscar produtos" }), "diesel{Enter}");

    await waitFor(() => expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe("?busca=diesel"));
    await waitFor(() => expect(lastQuery(served).get("search")).toBe("diesel"));
    expect(screen.getByRole("combobox", { name: "Tipo: Todos" })).toBeDisabled();
    expect(screen.getByText("Escolha uma categoria.")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("combobox", { name: "Categoria: Todas" }));
    await userEvent.click(await screen.findByRole("option", { name: "Combustíveis" }));
    await waitFor(() => expect(lastQuery(served).get("category")).toBe("fuel"));
    expect(screen.getByRole("combobox", { name: "Tipo: Todos" })).toBeEnabled();
  });

  it("names the type filter Cultura for grains", async () => {
    serveProducts(() => [soja]);
    renderPage(<ProductsPage />, { searchParams: "?categoria=grain" });

    expect(await screen.findByRole("combobox", { name: "Cultura: Todos" })).toBeEnabled();
  });

  it("invites to register the first product, only for who may", async () => {
    serveProducts(() => []);
    const { unmount } = renderPage(<ProductsPage />);

    expect(await screen.findByRole("heading", { name: "Nenhum produto cadastrado" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Cadastrar produto" })).toBeInTheDocument();
    unmount();

    renderPage(<ProductsPage />, { membership: restrictedTo("product:read") });
    expect(await screen.findByRole("heading", { name: "Nenhum produto cadastrado" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Cadastrar produto" })).toBeNull();
    expect(screen.queryByRole("link", { name: "Novo produto" })).toBeNull();
  });

  it("says nothing was found and clears the filters", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    serveProducts(() => []);
    renderPage(<ProductsPage />, { searchParams: "?busca=xyz", onUrlUpdate });

    expect(await screen.findByRole("heading", { name: "Nada encontrado" })).toBeInTheDocument();
    await userEvent.click(screen.getAllByRole("button", { name: "Limpar filtros" })[0]);

    await waitFor(() => expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe(""));
  });

  it("shows the API's message with a retry, and the forbidden state on 403", async () => {
    server.use(
      http.get("/products", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno. Tente novamente.")),
      ),
    );
    const { unmount } = renderPage(<ProductsPage />);
    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
    unmount();

    server.use(
      http.get("/products", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage(<ProductsPage />);
    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("shows the forbidden state to a member without product:read", () => {
    renderPage(<ProductsPage />, { membership: restrictedTo("partner:read") });

    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("offers only the row actions the member may use", async () => {
    serveProducts(() => [soja]);
    renderPage(<ProductsPage />, { membership: restrictedTo("product:read", "movement:read") });

    const menu = await openActions("Soja");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
      "Ver",
      "Ver movimentos",
    ]);
    expect(within(menu).getByRole("menuitem", { name: "Ver movimentos" })).toHaveAttribute(
      "href",
      "/estoque/movimentos?produto=p1&safra=todas",
    );
  });

  it("removes a product after confirming and focuses the heading", async () => {
    let products = [soja, diesel];
    serveProducts(() => products);
    server.use(
      http.delete("/products/{id}", ({ response }) => {
        products = [diesel];
        return response(200).json({ data: soja });
      }),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<ProductsPage />);

    const menu = await openActions("Soja");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
      "Editar",
      "Ver saldos",
      "Ver movimentos",
      "Ver histórico",
      "Remover",
    ]);
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Remover" }));
    const dialog = screen.getByRole("alertdialog", { name: "Remover o produto Soja?" });
    expect(dialog).toHaveTextContent("O estoque dele precisa estar zerado.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(success).toHaveBeenCalledWith("Produto removido.");
    await waitFor(() => expect(screen.queryByRole("link", { name: "Soja" })).toBeNull());
    await waitFor(() => expect(screen.getByRole("heading", { level: 1, name: "Produtos" })).toHaveFocus());
  });

  it("keeps the dialog open when the product still has stock, with the way out", async () => {
    serveProducts(() => [soja]);
    server.use(
      http.delete("/products/{id}", ({ response }) =>
        response(422).json(
          errorBody("product_has_stock", "O produto ainda tem estoque. Zere os saldos dele antes de remover."),
        ),
      ),
    );
    renderPage(<ProductsPage />);

    await userEvent.click(within(await openActions("Soja")).getByRole("menuitem", { name: "Remover" }));
    const dialog = screen.getByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    expect(await within(dialog).findByText("O produto ainda tem estoque. Zere os saldos dele antes de remover.")).toBeInTheDocument();
    expect(dialog).toHaveTextContent("Zere o estoque do produto com uma saída, uma perda ou um ajuste, e tente de novo.");
    expect(within(dialog).getByRole("link", { name: "Ver saldos do produto" })).toHaveAttribute(
      "href",
      "/estoque/saldos?produto=p1&safra=todas",
    );
  });

  it("keeps the dialog open when the product is a residue product, with the link to its page", async () => {
    serveProducts(() => [diesel]);
    const refusal =
      "Este produto é o resíduo da limpeza de Milho. Tire-o da página Resíduo da limpeza antes de remover.";
    server.use(
      http.delete("/products/{id}", ({ response }) =>
        response(422).json(errorBody("product_is_residue_product", refusal)),
      ),
    );
    renderPage(<ProductsPage />);

    await userEvent.click(within(await openActions("Diesel S10")).getByRole("menuitem", { name: "Remover" }));
    const dialog = screen.getByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    expect(await within(dialog).findByText(refusal)).toBeInTheDocument();
    expect(within(dialog).getByRole("link", { name: "Abrir Resíduo da limpeza" })).toHaveAttribute(
      "href",
      "/estoque/residuo-da-limpeza",
    );
  });

  it("closes the dialog and reads the list again when the product was already removed", async () => {
    const served = serveProducts(() => [soja]);
    server.use(
      http.delete("/products/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderPage(<ProductsPage />);

    await userEvent.click(within(await openActions("Soja")).getByRole("menuitem", { name: "Remover" }));
    const before = served.queries.length;
    await userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    await waitFor(() => expect(served.queries.length).toBeGreaterThan(before));
  });

  it("shows list rows on a phone", async () => {
    setViewportWidth(360);
    serveProducts(() => [diesel]);
    renderPage(<ProductsPage />);

    const list = await screen.findByRole("list", { name: "Lista de produtos" });
    expect(within(list).getByRole("link", { name: "Diesel S10" })).toBeInTheDocument();
    expect(list).toHaveTextContent("Combustíveis · Diesel S10");
  });
});
