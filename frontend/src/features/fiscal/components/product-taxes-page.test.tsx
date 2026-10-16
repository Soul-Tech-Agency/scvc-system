import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aProduct, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { aProductTax } from "../test/factories";
import { renderPage } from "../test/helpers";
import { ProductTaxesPage, joinRows } from "./product-taxes-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const soja = aProduct({ id: "p-soja", name: "Soja", category: "grain", subcategory: "soybean" });
const milho = aProduct({ id: "p-milho", name: "Milho", category: "grain", subcategory: "corn" });
const sojaTax = aProductTax({ product_id: "p-soja", product_name: "Soja" });
const orphanTax = aProductTax({ product_id: "p-old", product_name: null, category: null, subcategory: null, ncm: "10059010" });

function serve({
  products = [soja, milho],
  taxes = [sojaTax],
  productTotal,
}: { products?: ReturnType<typeof aProduct>[]; taxes?: ReturnType<typeof aProductTax>[]; productTotal?: number } = {}) {
  const pages: string[] = [];
  let currentTaxes = taxes;
  const bodies: unknown[] = [];
  server.use(
    http.get("/products", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      pages.push(query.toString());
      const search = query.get("search");
      const data = search ? products.filter((product) => product.name.includes(search)) : products;
      return response(200).json({
        data,
        meta: { page: Number(query.get("page") ?? 1), per_page: 100, total: productTotal ?? data.length },
      });
    }),
    http.get("/product-taxes", ({ response }) =>
      response(200).json({ data: currentTaxes, meta: { page: 1, per_page: 100, total: currentTaxes.length } }),
    ),
    http.patch("/product-taxes/{product_id}", async ({ request, params, response }) => {
      const body = await request.json();
      bodies.push(body);
      const saved = aProductTax({
        product_id: params.product_id,
        product_name: "Milho",
        subcategory: "corn",
        ncm: body.ncm ?? "",
        unit: body.unit ?? "KG",
      });
      currentTaxes = [...currentTaxes, saved];
      return response(200).json({ data: saved });
    }),
  );
  return { pages, bodies };
}

describe("joinRows", () => {
  it("puts the products without NCM first, then by name", () => {
    const rows = joinRows([soja, milho, aProduct({ id: "a", name: "Arroz" })], [sojaTax]);

    expect(rows.map((row) => [row.name, row.ncm])).toEqual([
      ["Arroz", null],
      ["Milho", null],
      ["Soja", "12019000"],
    ]);
  });
});

describe("ProductTaxesPage", () => {
  it("shows ForbiddenState without product_tax:read", () => {
    renderPage(<ProductTaxesPage />, { membership: restrictedTo("product:read") });

    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("joins the products with their fiscal data, missing NCM first", async () => {
    serve({ taxes: [sojaTax, orphanTax] });
    renderPage(<ProductTaxesPage />);

    const table = await screen.findByRole("table", { name: "Dados fiscais dos produtos" });
    const rows = within(table).getAllByRole("row");
    expect(rows[1]).toHaveTextContent("Milho");
    expect(rows[1]).toHaveTextContent("Sem NCM");
    expect(rows[1]).toHaveTextContent("—");
    expect(within(rows[1]).getByRole("link", { name: "Milho" })).toHaveAttribute("href", "/estoque/produtos/p-milho");
    expect(rows[2]).toHaveTextContent("Produto removido");
    expect(rows[2]).toHaveTextContent("1005.90.10");
    expect(rows[3]).toHaveTextContent("Soja");
    expect(rows[3]).toHaveTextContent("1201.90.00");
    expect(rows[3]).toHaveTextContent("KG");
    expect(screen.getByText("3 produtos · 1 sem NCM")).toBeInTheDocument();
  });

  it("filters on the screen by name and by fiscal data", async () => {
    serve();
    renderPage(<ProductTaxesPage />, { searchParams: "?fiscal=false" });

    const table = await screen.findByRole("table");
    expect(within(table).getAllByRole("row")).toHaveLength(2);
    expect(table).toHaveTextContent("Milho");
  });

  it("shows the filtered empty state", async () => {
    serve();
    renderPage(<ProductTaxesPage />, { searchParams: "?busca=cafe" });

    expect(await screen.findByRole("heading", { name: "Nada encontrado" })).toBeInTheDocument();
    expect(screen.getByText("Nenhum produto corresponde à busca ou ao filtro.")).toBeInTheDocument();
  });

  it("shows the empty state with the way to register a product", async () => {
    serve({ products: [], taxes: [] });
    renderPage(<ProductTaxesPage />);

    expect(await screen.findByRole("heading", { name: "Nenhum produto cadastrado" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Cadastrar produto" })).toHaveAttribute("href", "/estoque/produtos/novo");
  });

  it("lists only the fiscal data without product:read, and says why", async () => {
    const { pages } = serve();
    renderPage(<ProductTaxesPage />, { membership: restrictedTo("product_tax:read") });

    expect(
      await screen.findByText(
        "Você não tem permissão para ver os produtos, então a lista mostra só os que já têm dados fiscais.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("table")).toHaveTextContent("Soja");
    expect(screen.getByRole("table")).not.toHaveTextContent("Milho");
    expect(pages).toEqual([]);
  });

  it("reads every page of the catalogue up to 1.000 and then asks the stock", async () => {
    const many = Array.from({ length: 100 }, (_, index) => aProduct({ id: `p${index}`, name: `Produto ${index}` }));
    const { pages } = serve({ products: many, productTotal: 1_500 });
    renderPage(<ProductTaxesPage />);

    expect(
      await screen.findByText("A lista mostra os primeiros 1.000 produtos. Use a busca para achar os outros."),
    ).toBeInTheDocument();
    expect(pages).toHaveLength(10);
  });

  it("informs the NCM of a product", async () => {
    const success = vi.spyOn(notify, "success");
    const { bodies } = serve();
    renderPage(<ProductTaxesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações de Milho" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Informar NCM" }));
    const dialog = await screen.findByRole("dialog", { name: "Dados fiscais de Milho" });
    const ncm = within(dialog).getByRole("textbox", { name: "NCM" });
    expect(ncm).toHaveFocus();
    expect(within(dialog).getByRole("textbox", { name: "Unidade na nota" })).toHaveValue("KG");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    expect(await within(dialog).findByText("Informe o NCM.")).toBeInTheDocument();

    await userEvent.type(ncm, "100590");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    expect(await within(dialog).findByText("NCM inválido. Use 8 números.")).toBeInTheDocument();

    await userEvent.type(ncm, "10");
    expect(ncm).toHaveValue("1005.90.10");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(bodies).toEqual([{ ncm: "10059010", unit: "KG" }]);
    await waitFor(() => expect(screen.getByText("2 produtos")).toBeInTheDocument());
  });

  it("puts a 422 invalid of the unit under its field", async () => {
    serve();
    server.use(
      http.patch("/product-taxes/{product_id}", ({ response }) =>
        response(422).json(errorBody("invalid", "A unidade na nota deve ter de 1 a 6 caracteres.", "unit")),
      ),
    );
    renderPage(<ProductTaxesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações de Soja" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Editar dados fiscais" }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));

    expect(await within(dialog).findByText("A unidade na nota deve ter de 1 a 6 caracteres.")).toBeInTheDocument();
  });

  it("shows the API's message when the list fails", async () => {
    serve();
    server.use(
      http.get("/product-taxes", ({ response }) =>
        response(422).json(errorBody("invalid", "Página inválida.")),
      ),
    );
    renderPage(<ProductTaxesPage />);

    expect(await screen.findByText("Página inválida.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });
});
