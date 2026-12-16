import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import type { Product } from "@/lib/records/products";
import { aProduct, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany, restrictedTo } from "@/test/render";

import { ProductCombobox, type ProductComboboxProps } from "./product-combobox";

const soja = aProduct();
const diesel = aProduct({
  id: "01960000-0000-7000-8000-0000000000d2",
  name: "Diesel S10",
  category: "fuel",
  subcategory: "diesel_s10",
  unit: "liter",
});

function Picker({
  initial = null,
  onPick = vi.fn(),
  ...props
}: Partial<ProductComboboxProps> & {
  initial?: string | null;
  onPick?: (value: string | null, product: Product | null) => void;
}) {
  const [value, setValue] = useState<string | null>(initial);
  return (
    <>
      {props.variant === "filter" ? null : <label htmlFor="produto">Produto</label>}
      <ProductCombobox
        id="produto"
        value={value}
        onChange={(next, product) => {
          setValue(next);
          onPick(next, product);
        }}
        {...props}
      />
    </>
  );
}

function listProducts(products: Product[], seen: URL[] = []) {
  return http.get("/products", ({ request, response }) => {
    seen.push(new URL(request.url));
    return response(200).json(pageOf(products, 20));
  });
}

describe("ProductCombobox", () => {
  it("reads nothing until it opens, then lists the products with their category, type, and unit", async () => {
    const seen: URL[] = [];
    server.use(listProducts([soja, diesel], seen));
    const onPick = vi.fn();
    renderInCompany(<Picker onPick={onPick} />);

    const trigger = screen.getByRole("combobox", { name: "Produto" });
    expect(trigger).toHaveTextContent("Escolha o produto");
    expect(seen).toHaveLength(0);

    await userEvent.click(trigger);

    const option = await screen.findByRole("option", { name: /Diesel S10/ });
    expect(option).toHaveTextContent("Combustíveis · Diesel S10 · L");
    expect(screen.getByRole("option", { name: /Soja/ })).toHaveTextContent("Grãos · Soja · kg");
    expect(screen.getByText("2 produtos")).toHaveClass("sr-only");
    expect(seen[0]?.searchParams.get("per_page")).toBe("20");
    expect(seen[0]?.searchParams.has("search")).toBe(false);

    await userEvent.click(option);

    expect(onPick).toHaveBeenCalledWith(diesel.id, diesel);
    expect(screen.getByRole("combobox", { name: "Produto" })).toHaveTextContent("Diesel S10");
  });

  it("searches through the API", async () => {
    const seen: URL[] = [];
    server.use(listProducts([soja], seen));
    renderInCompany(<Picker />);

    await userEvent.click(screen.getByRole("combobox", { name: "Produto" }));
    await screen.findByRole("option", { name: /Soja/ });
    await userEvent.type(screen.getByRole("combobox", { name: "Buscar produto" }), "soj");

    await waitFor(() => expect(seen.at(-1)?.searchParams.get("search")).toBe("soj"));
  });

  it("shows the name of a product chosen before, read by its id", async () => {
    server.use(
      http.get("/products/{id}", ({ params, response }) =>
        response(200).json({ data: aProduct({ id: params.id, name: "Milho" }) }),
      ),
    );
    renderInCompany(<Picker initial="01960000-0000-7000-8000-0000000000d9" />);

    expect(screen.getByTestId("combobox-selected-skeleton")).toBeInTheDocument();
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Produto" })).toHaveTextContent("Milho"),
    );
    expect(screen.getByRole("combobox", { name: "Produto" })).toHaveAttribute("title", "Milho");
  });

  it("says nothing was found and offers to register a product to who may", async () => {
    server.use(listProducts([]));
    renderInCompany(<Picker />);

    await userEvent.click(screen.getByRole("combobox", { name: "Produto" }));

    expect(await screen.findByText("Nenhum produto encontrado.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Cadastrar produto" })).toHaveAttribute(
      "href",
      "/estoque/produtos/novo",
    );
  });

  it("opens registering a product in another tab when the screen asks", async () => {
    server.use(listProducts([]));
    renderInCompany(<Picker createInNewTab />);

    await userEvent.click(screen.getByRole("combobox", { name: "Produto" }));

    const link = await screen.findByRole("link", { name: "Cadastrar produto (abre em outra aba)" });
    expect(link).toHaveAttribute("href", "/estoque/produtos/novo");
    expect(link).toHaveAttribute("target", "_blank");
  });

  it("offers no link to who may not register products", async () => {
    server.use(listProducts([]));
    renderInCompany(<Picker />, { membership: restrictedTo("product:read") });

    await userEvent.click(screen.getByRole("combobox", { name: "Produto" }));

    expect(await screen.findByText("Nenhum produto encontrado.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Cadastrar produto" })).toBeNull();
  });

  it("is replaced by a sentence for who may not read products", () => {
    renderInCompany(<Picker />, { membership: restrictedTo("movement:create") });

    expect(screen.queryByRole("combobox")).toBeNull();
    expect(screen.getByText("Você não tem permissão para ver os produtos.")).toBeInTheDocument();
  });

  it("offers to try again when the list fails", async () => {
    let calls = 0;
    server.use(
      http.get("/products", ({ response }) => {
        calls += 1;
        return calls === 1
          ? response(500).json(errorBody("internal", "Erro interno. Tente novamente."))
          : response(200).json(pageOf([soja], 20));
      }),
    );
    renderInCompany(<Picker />);

    await userEvent.click(screen.getByRole("combobox", { name: "Produto" }));
    await userEvent.click(
      await screen.findByRole("option", { name: "Não foi possível carregar. Tentar de novo." }),
    );

    expect(await screen.findByRole("option", { name: /Soja/ })).toBeInTheDocument();
  });

  it("says when there are more products than listed", async () => {
    server.use(
      http.get("/products", ({ response }) =>
        response(200).json({ data: [soja], meta: { page: 1, per_page: 20, total: 35 } }),
      ),
    );
    renderInCompany(<Picker />);

    await userEvent.click(screen.getByRole("combobox", { name: "Produto" }));

    expect(await screen.findByText("Digite para encontrar outros.")).toBeInTheDocument();
  });

  it("filters by category and type, keeps one unit, and disables options with a reason", async () => {
    const seen: URL[] = [];
    const sementeUn = aProduct({
      id: "01960000-0000-7000-8000-0000000000d3",
      name: "Semente de milho",
      category: "seed",
      subcategory: "corn",
      unit: "unit",
    });
    const sementeKg = aProduct({
      id: "01960000-0000-7000-8000-0000000000d4",
      name: "Semente de milho a granel",
      category: "seed",
      subcategory: "corn",
      unit: "kilogram",
    });
    server.use(listProducts([sementeUn, sementeKg], seen));
    renderInCompany(
      <Picker
        category="seed"
        subcategory="corn"
        unit="kilogram"
        optionState={() => ({ disabled: true, note: "Medido em quilos." })}
      />,
    );

    await userEvent.click(screen.getByRole("combobox", { name: "Produto" }));

    const option = await screen.findByRole("option", { name: /Semente de milho a granel/ });
    expect(option).toHaveAttribute("aria-disabled", "true");
    expect(option).toHaveTextContent("Medido em quilos.");
    expect(screen.queryByRole("option", { name: /^Semente de milho Sementes/ })).toBeNull();
    expect(screen.getAllByRole("option")).toHaveLength(1);
    expect(seen[0]?.searchParams.get("category")).toBe("seed");
    expect(seen[0]?.searchParams.get("subcategory")).toBe("corn");
  });

  it("asks 100 rows when it keeps one unit and shows at most 20 of them", async () => {
    const seen: URL[] = [];
    const kilos = Array.from({ length: 30 }, (_, n) =>
      aProduct({ id: `01960000-0000-7000-8000-${String(n).padStart(12, "0")}`, name: `Grão ${n}` }),
    );
    server.use(
      http.get("/products", ({ request, response }) => {
        seen.push(new URL(request.url));
        return response(200).json(pageOf([diesel, ...kilos], 100));
      }),
    );
    renderInCompany(<Picker unit="kilogram" />);
    await userEvent.click(screen.getByRole("combobox", { name: "Produto" }));
    await screen.findByRole("option", { name: /Grão 0/ });
    expect(seen[0]?.searchParams.get("per_page")).toBe("100");
    expect(screen.queryByRole("option", { name: /Diesel S10/ })).not.toBeInTheDocument();
    expect(screen.getAllByRole("option")).toHaveLength(20);
  });

  it("reads the products of another company, without the link to register", async () => {
    const companies: (string | null)[] = [];
    server.use(
      http.get("/products", ({ request, response }) => {
        companies.push(request.headers.get("X-Company-Id"));
        return response(200).json(pageOf([], 20));
      }),
    );
    renderInCompany(<Picker companyId="01960000-0000-7000-8000-0000000000c9" />);

    await userEvent.click(screen.getByRole("combobox", { name: "Produto" }));

    expect(await screen.findByText("Nenhum produto encontrado.")).toBeInTheDocument();
    expect(companies).toEqual(["01960000-0000-7000-8000-0000000000c9"]);
    expect(screen.queryByRole("link", { name: "Cadastrar produto" })).toBeNull();
  });

  it("works as a filter with Todos os produtos first", async () => {
    server.use(listProducts([soja]));
    const onPick = vi.fn();
    renderInCompany(
      <Picker variant="filter" label="Produto" allOptionLabel="Todos os produtos" onPick={onPick} />,
    );

    const trigger = screen.getByRole("combobox", { name: "Produto: Todos" });
    await userEvent.click(trigger);
    const options = await screen.findAllByRole("option");
    expect(options[0]).toHaveTextContent("Todos os produtos");

    await userEvent.click(screen.getByRole("option", { name: /Soja/ }));
    expect(screen.getByRole("combobox", { name: "Produto: Soja" })).toBeInTheDocument();

    await userEvent.click(screen.getByRole("combobox", { name: "Produto: Soja" }));
    await userEvent.click(await screen.findByRole("option", { name: "Todos os produtos" }));

    expect(onPick).toHaveBeenLastCalledWith(null, null);
    expect(screen.getByRole("combobox", { name: "Produto: Todos" })).toBeInTheDocument();
  });

  it("clears an optional choice", async () => {
    server.use(listProducts([soja]));
    const onPick = vi.fn();
    renderInCompany(<Picker clearLabel="Limpar produto" onPick={onPick} />);

    await userEvent.click(screen.getByRole("combobox", { name: "Produto" }));
    await userEvent.click(await screen.findByRole("option", { name: /Soja/ }));
    await userEvent.click(screen.getByRole("button", { name: "Limpar produto" }));

    expect(onPick).toHaveBeenLastCalledWith(null, null);
    expect(screen.getByRole("combobox", { name: "Produto" })).toHaveTextContent("Escolha o produto");
  });

  it("opens as a bottom sheet titled by the field on a phone", async () => {
    const { setViewportWidth } = await import("@/test/match-media");
    setViewportWidth(360);
    server.use(listProducts([soja]));
    renderInCompany(<Picker />);

    await userEvent.click(screen.getByRole("combobox", { name: "Produto" }));

    const sheet = screen.getByRole("dialog", { name: "Produto" });
    expect(await within(sheet).findByRole("option", { name: /Soja/ })).toBeInTheDocument();
  });
});
