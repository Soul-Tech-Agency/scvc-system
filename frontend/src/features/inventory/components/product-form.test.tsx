import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aProduct, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { renderPage } from "../test/helpers";
import { ProductCreatePage, ProductEditPage } from "./product-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const PACKAGE = "Quilos por embalagem (saco ou big bag) (opcional)";

async function choose(field: string, option: string) {
  await userEvent.click(screen.getByRole("combobox", { name: field }));
  await userEvent.click(await screen.findByRole("option", { name: option }));
}

async function chooseSeedInKilos() {
  await choose("Categoria", "Sementes");
  await choose("Cultura", "Soja");
  await userEvent.click(screen.getByRole("radio", { name: "Quilograma (kg)" }));
}

function captureRegister() {
  const bodies: unknown[] = [];
  server.use(
    http.post("/products", async ({ request, response }) => {
      bodies.push(await request.json());
      return response(201).json({ data: aProduct() });
    }),
  );
  return bodies;
}

describe("ProductCreatePage", () => {
  beforeEach(() => resetNavigation());

  it("starts on the category, fixes the unit of grain, and suggests the name", async () => {
    const bodies = captureRegister();
    const success = vi.spyOn(notify, "success");
    renderPage(<ProductCreatePage />);

    await waitFor(() => expect(screen.getByRole("combobox", { name: "Categoria" })).toHaveFocus());
    expect(screen.getByRole("combobox", { name: "Tipo" })).toBeDisabled();
    expect(screen.getByText("Escolha a categoria primeiro.")).toBeInTheDocument();
    expect(screen.getByText("Categoria, tipo e unidade não poderão ser alterados depois.")).toBeInTheDocument();

    await choose("Categoria", "Grãos");
    expect(screen.getByText("Quilograma (kg). Grãos são sempre em quilos.")).toBeInTheDocument();
    expect(screen.getByText("O estoque de grãos também aparece em sacas (sc) de 60 kg.")).toBeInTheDocument();
    await choose("Cultura", "Soja");
    expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue("Soja");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar produto" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/estoque/produtos"));
    expect(bodies).toEqual([{ name: "Soja", category: "grain", subcategory: "soybean", unit: "kilogram" }]);
    expect(success).toHaveBeenCalledWith("Produto cadastrado.");
  });

  it("asks for the unit when the category allows several, and keeps a typed name", async () => {
    const bodies = captureRegister();
    renderPage(<ProductCreatePage />);

    await choose("Categoria", "Fertilizantes");
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "Ureia 46%");
    await choose("Tipo", "Ureia");
    expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue("Ureia 46%");
    expect(screen.getByRole("radio", { name: "Litro (L)" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar produto" }));

    expect(await screen.findByText("Escolha a unidade.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Quilograma (kg)" }));
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar produto" }));

    await waitFor(() =>
      expect(bodies).toEqual([{ name: "Ureia 46%", category: "fertilizer", subcategory: "urea", unit: "kilogram" }]),
    );
  });

  it("does not carry an automatic unit over as a choice", async () => {
    renderPage(<ProductCreatePage />);

    await choose("Categoria", "Grãos");
    await choose("Categoria", "Sementes");
    await choose("Cultura", "Soja");

    expect(screen.getByRole("radio", { name: "Quilograma (kg)" })).not.toBeChecked();
    expect(screen.getByRole("radio", { name: "Unidade (un)" })).not.toBeChecked();
    await userEvent.click(screen.getByRole("radio", { name: "Unidade (un)" }));
    await choose("Cultura", "Milho");
    expect(screen.getByRole("radio", { name: "Unidade (un)" })).toBeChecked();
  });

  it("shows the fuel's own unit and has no type for Outros", async () => {
    const bodies = captureRegister();
    renderPage(<ProductCreatePage />);

    await choose("Categoria", "Combustíveis");
    await choose("Combustível", "Diesel S10");
    expect(screen.getByText("Litro (L). O combustível define a unidade.")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue("Diesel S10");

    await choose("Categoria", "Outros");
    expect(screen.queryByRole("combobox", { name: "Tipo" })).toBeNull();
    expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue("");
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "Lona");
    await userEvent.click(screen.getByRole("radio", { name: "Unidade (un)" }));
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar produto" }));

    await waitFor(() => expect(bodies).toEqual([{ name: "Lona", category: "other", unit: "unit" }]));
  });

  it("shows every missing field on submit and focuses the first", async () => {
    renderPage(<ProductCreatePage />);

    await userEvent.click(screen.getByRole("button", { name: "Cadastrar produto" }));

    expect(await screen.findByText("Escolha a categoria.")).toBeInTheDocument();
    expect(screen.getByText("Informe o nome.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Categoria" })).toHaveFocus());
  });

  it("puts a duplicate name under Nome", async () => {
    server.use(
      http.post("/products", ({ response }) =>
        response(409).json(
          errorBody("product_name_in_use", "Já existe um produto com este nome nesta companhia."),
        ),
      ),
    );
    renderPage(<ProductCreatePage />);

    await choose("Categoria", "Grãos");
    await choose("Cultura", "Milho");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar produto" }));

    expect(await screen.findByText("Já existe um produto com este nome nesta companhia.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Nome" })).toHaveFocus());
    expect(router.push).not.toHaveBeenCalled();
  });

  it("puts a 422 invalid under its field", async () => {
    server.use(
      http.post("/products", ({ response }) =>
        response(422).json(errorBody("invalid", "Escolha uma cultura válida.", "subcategory")),
      ),
    );
    renderPage(<ProductCreatePage />);

    await choose("Categoria", "Grãos");
    await choose("Cultura", "Soja");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar produto" }));

    expect(await screen.findByText("Escolha uma cultura válida.")).toBeInTheDocument();
  });

  it("saves and starts another, keeping the category", async () => {
    const bodies = captureRegister();
    renderPage(<ProductCreatePage />);

    await choose("Categoria", "Grãos");
    await choose("Cultura", "Soja");
    await userEvent.click(screen.getAllByRole("button", { name: "Salvar e cadastrar outro" })[0]);

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(await screen.findByText("Produto cadastrado. Formulário limpo, categoria mantida.")).toBeInTheDocument();
    expect(router.push).not.toHaveBeenCalled();
    expect(screen.getByRole("combobox", { name: "Categoria" })).toHaveTextContent("Grãos");
    expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue("");
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Cultura" })).toHaveFocus());

    await choose("Cultura", "Milho");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar produto" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/estoque/produtos"));
  });

  it("puts the focus on Tipo after saving and starting another, whatever the type's label", async () => {
    captureRegister();
    renderPage(<ProductCreatePage />);

    await choose("Categoria", "Fertilizantes");
    await choose("Tipo", "Ureia");
    await userEvent.click(screen.getByRole("radio", { name: "Quilograma (kg)" }));
    await userEvent.click(screen.getAllByRole("button", { name: "Salvar e cadastrar outro" })[0]);

    expect(await screen.findByText("Produto cadastrado. Formulário limpo, categoria mantida.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Tipo" })).toHaveFocus());
    expect(screen.getByRole("combobox", { name: "Tipo" })).toHaveTextContent("Escolha o tipo");
  });

  it("puts the focus on Nome after saving another of Outros, which has no Tipo", async () => {
    captureRegister();
    renderPage(<ProductCreatePage />);

    await choose("Categoria", "Outros");
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "Lona");
    await userEvent.click(screen.getByRole("radio", { name: "Unidade (un)" }));
    await userEvent.click(screen.getAllByRole("button", { name: "Salvar e cadastrar outro" })[0]);

    expect(await screen.findByText("Produto cadastrado. Formulário limpo, categoria mantida.")).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Tipo" })).toBeNull();
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Nome" })).toHaveFocus());
  });

  it("asks for the weight of the package only for seeds in kg, and sends nothing while it is hidden", async () => {
    const bodies = captureRegister();
    renderPage(<ProductCreatePage />);

    await choose("Categoria", "Sementes");
    await choose("Cultura", "Soja");
    expect(screen.queryByRole("textbox", { name: PACKAGE })).toBeNull();

    await userEvent.click(screen.getByRole("radio", { name: "Quilograma (kg)" }));
    expect(screen.getByRole("textbox", { name: PACKAGE })).toHaveAccessibleDescription(
      "Por enquanto só fica guardado: a compra e o estoque continuam em quilos.",
    );
    expect(screen.getByText("Campos da embalagem mostrados")).toBeInTheDocument();
    await userEvent.type(screen.getByRole("textbox", { name: PACKAGE }), "20");

    await userEvent.click(screen.getByRole("radio", { name: "Unidade (un)" }));
    expect(screen.queryByRole("textbox", { name: PACKAGE })).toBeNull();
    expect(screen.getByText("Campos da embalagem ocultos")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar produto" }));

    await waitFor(() =>
      expect(bodies).toEqual([{ name: "Soja", category: "seed", subcategory: "soybean", unit: "unit" }]),
    );
  });

  it("hides the weight of the package when the category is no longer Sementes", async () => {
    renderPage(<ProductCreatePage />);

    await chooseSeedInKilos();
    await choose("Categoria", "Fertilizantes");

    expect(screen.queryByRole("textbox", { name: PACKAGE })).toBeNull();
    expect(screen.getByText("Campos da embalagem ocultos")).toBeInTheDocument();
    await choose("Tipo", "Ureia");
    expect(screen.getByRole("radio", { name: "Quilograma (kg)" })).toBeChecked();
    expect(screen.queryByRole("textbox", { name: PACKAGE })).toBeNull();
  });

  it("sends the weight of the package in grams, and starts another without it", async () => {
    const bodies = captureRegister();
    renderPage(<ProductCreatePage />);

    await chooseSeedInKilos();
    await userEvent.type(screen.getByRole("textbox", { name: PACKAGE }), "20,5");
    await userEvent.click(screen.getAllByRole("button", { name: "Salvar e cadastrar outro" })[0]);

    expect(await screen.findByText("Produto cadastrado. Formulário limpo, categoria mantida.")).toBeInTheDocument();
    expect(bodies).toEqual([
      { name: "Soja", category: "seed", subcategory: "soybean", unit: "kilogram", package_grams: 20_500 },
    ]);
    await choose("Cultura", "Milho");
    await userEvent.click(screen.getByRole("radio", { name: "Quilograma (kg)" }));
    expect(screen.getByRole("textbox", { name: PACKAGE })).toHaveValue("");
  });

  it("refuses a weight of zero and a fourth decimal, and takes a blank", async () => {
    const bodies = captureRegister();
    renderPage(<ProductCreatePage />);

    await chooseSeedInKilos();
    const weight = screen.getByRole("textbox", { name: PACKAGE });
    await userEvent.type(weight, "0");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar produto" }));
    expect(await screen.findByText("Informe um peso maior que zero, ou deixe em branco.")).toBeInTheDocument();
    await waitFor(() => expect(weight).toHaveFocus());

    await userEvent.clear(weight);
    await userEvent.type(weight, "20,1234");
    expect(await screen.findByText("Use até 3 casas decimais.")).toBeInTheDocument();
    expect(bodies).toEqual([]);

    await userEvent.clear(weight);
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar produto" }));
    await waitFor(() =>
      expect(bodies).toEqual([{ name: "Soja", category: "seed", subcategory: "soybean", unit: "kilogram" }]),
    );
  });

  it("puts a 422 invalid of the weight under its field, with the focus on it", async () => {
    server.use(
      http.post("/products", ({ response }) =>
        response(422).json(errorBody("invalid", "Confira o peso da embalagem.", "package_grams")),
      ),
    );
    renderPage(<ProductCreatePage />);

    await chooseSeedInKilos();
    await userEvent.type(screen.getByRole("textbox", { name: PACKAGE }), "20");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar produto" }));

    expect(await screen.findByText("Confira o peso da embalagem.")).toBeInTheDocument();
    const weight = screen.getByRole("textbox", { name: PACKAGE });
    expect(weight).toHaveAccessibleDescription("Confira o peso da embalagem.");
    await waitFor(() => expect(weight).toHaveFocus());
  });

  it("is forbidden without product:create", () => {
    renderPage(<ProductCreatePage />, { membership: restrictedTo("product:read") });

    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });
});

describe("ProductEditPage", () => {
  beforeEach(() => resetNavigation());

  const diesel = aProduct({ id: "p2", name: "Diesel S10", category: "fuel", subcategory: "diesel_s10", unit: "liter" });
  const seed = aProduct({ id: "p3", name: "Semente de soja", category: "seed", package_grams: 20_000 });

  function serveProduct(product = diesel) {
    server.use(http.get("/products/{id}", ({ response }) => response(200).json({ data: product })));
  }

  function captureUpdate() {
    const bodies: unknown[] = [];
    server.use(
      http.patch("/products/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: seed });
      }),
    );
    return bodies;
  }

  it("shows the fixed values and renames the product", async () => {
    serveProduct();
    let body: unknown = null;
    server.use(
      http.patch("/products/{id}", async ({ request, response }) => {
        body = await request.json();
        return response(200).json({ data: { ...diesel, name: "Diesel comum" } });
      }),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<ProductEditPage id="p2" />);

    expect(await screen.findByRole("heading", { level: 1, name: "Diesel S10" })).toBeInTheDocument();
    expect(screen.getByText("Combustíveis")).toBeInTheDocument();
    expect(screen.getByText("Litro (L)")).toBeInTheDocument();
    expect(screen.getByText("Categoria, tipo e unidade não podem ser alterados.")).toBeInTheDocument();
    const name = screen.getByRole("textbox", { name: "Nome" });
    await userEvent.clear(name);
    await userEvent.type(name, "Diesel comum");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/estoque/produtos"));
    expect(body).toEqual({ name: "Diesel comum" });
    expect(success).toHaveBeenCalledWith("Alterações salvas.");
  });

  it("offers Atualizar on a conflict and reads the product again", async () => {
    let reads = 0;
    server.use(
      http.get("/products/{id}", ({ response }) => {
        reads += 1;
        return response(200).json({ data: reads > 1 ? { ...diesel, name: "Diesel novo" } : diesel });
      }),
      http.patch("/products/{id}", ({ response }) =>
        response(409).json(errorBody("conflict", "O registro foi alterado ao mesmo tempo. Atualize e tente de novo.")),
      ),
    );
    renderPage(<ProductEditPage id="p2" />);

    await userEvent.type(await screen.findByRole("textbox", { name: "Nome" }), " X");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("O registro foi alterado ao mesmo tempo. Atualize e tente de novo.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Atualizar" }));

    await waitFor(() => expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue("Diesel novo"));
  });

  it.each([
    ["a new weight of the package", null, "20,5", { package_grams: 20_500 }],
    ["null for an emptied weight", 20_000, null, { package_grams: null }],
  ])("sends only %s", async (_what, saved, typed, body) => {
    serveProduct({ ...seed, package_grams: saved });
    const bodies = captureUpdate();
    renderPage(<ProductEditPage id="p3" />);

    const weight = await screen.findByRole("textbox", { name: PACKAGE });
    expect(weight).toHaveValue(saved === null ? "" : "20");
    expect(weight).toHaveAccessibleDescription(
      "Por enquanto só fica guardado: a compra e o estoque continuam em quilos. Mudar este peso não altera saldos, compras nem recebimentos já salvos.",
    );
    await userEvent.clear(weight);
    if (typed !== null) await userEvent.type(weight, typed);
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/estoque/produtos"));
    expect(bodies).toEqual([body]);
  });

  it("leaves the weight out when only the name changes, even if an older server does not send it", async () => {
    server.use(
      http.get("/products/{id}", ({ response }) =>
        response.untyped(Response.json({ data: { ...seed, package_grams: undefined } })),
      ),
    );
    const bodies = captureUpdate();
    renderPage(<ProductEditPage id="p3" />);

    expect(await screen.findByRole("textbox", { name: PACKAGE })).toHaveValue("");
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), " 2");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(bodies).toEqual([{ name: "Semente de soja 2" }]));
  });

  it("reads the weight again after a conflict", async () => {
    let reads = 0;
    server.use(
      http.get("/products/{id}", ({ response }) => {
        reads += 1;
        return response(200).json({ data: reads > 1 ? { ...seed, package_grams: 25_000 } : seed });
      }),
      http.patch("/products/{id}", ({ response }) =>
        response(409).json(errorBody("conflict", "O registro foi alterado ao mesmo tempo. Atualize e tente de novo.")),
      ),
    );
    renderPage(<ProductEditPage id="p3" />);

    const weight = await screen.findByRole("textbox", { name: PACKAGE });
    await userEvent.clear(weight);
    await userEvent.type(weight, "30");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await userEvent.click(await screen.findByRole("button", { name: "Atualizar" }));

    await waitFor(() => expect(screen.getByRole("textbox", { name: PACKAGE })).toHaveValue("25"));
  });

  it.each([
    ["a seed counted in units", { ...seed, unit: "unit", package_grams: null }],
    ["another category", diesel],
  ])("has no weight of the package for %s", async (_what, product) => {
    serveProduct(product);
    renderPage(<ProductEditPage id="p3" />);

    expect(await screen.findByRole("textbox", { name: "Nome" })).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: PACKAGE })).toBeNull();
  });

  it.each([
    [20_000, "20 kg"],
    [null, "não informado"],
  ])("shows the weight of the package in the read-only view (%s)", async (saved, text) => {
    serveProduct({ ...seed, package_grams: saved });
    renderPage(<ProductEditPage id="p3" />, { membership: restrictedTo("product:read") });

    expect((await screen.findByText("Quilos por embalagem")).nextElementSibling).toHaveTextContent(text);
    expect(screen.queryByRole("textbox")).toBeNull();
  });

  it("is read-only without product:update", async () => {
    serveProduct();
    renderPage(<ProductEditPage id="p2" />, { membership: restrictedTo("product:read") });

    expect(await screen.findByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeInTheDocument();
    expect(screen.queryByRole("textbox")).toBeNull();
    expect(screen.getByRole("button", { name: "Voltar" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Remover produto" })).toBeNull();
  });

  it("offers Remover produto in the read-only view to who may delete", async () => {
    serveProduct();
    renderPage(<ProductEditPage id="p2" />, { membership: restrictedTo("product:read", "product:delete") });

    expect(await screen.findByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Remover produto" })).toBeInTheDocument();
  });

  it("removes the product from its page", async () => {
    serveProduct();
    server.use(http.delete("/products/{id}", ({ response }) => response(200).json({ data: diesel })));
    renderPage(<ProductEditPage id="p2" />);

    await userEvent.click(await screen.findByRole("button", { name: "Remover produto" }));
    await userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/estoque/produtos"));
  });

  it("shows the not-found state for a removed product", async () => {
    server.use(
      http.get("/products/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderPage(<ProductEditPage id="gone" />);

    expect(await screen.findByRole("heading", { name: "Registro não encontrado" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para produtos" })).toHaveAttribute("href", "/estoque/produtos");
  });
});
