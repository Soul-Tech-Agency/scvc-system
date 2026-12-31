import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { aPartner, aProduct, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import {
  aCard,
  ACCOUNT_ID,
  DIESEL_ID,
  EXPENSE_ID,
  INPUT_PURCHASE_ID,
  PARTNER_ID,
  aCategory,
  anAccount,
  anInputPurchase,
} from "../test/factories";
import { renderPage, serveAccounts, serveCategories, servePartners, serveProducts } from "../test/helpers";
import { InputPurchaseFormPage } from "./input-purchase-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

const posto = aPartner({ id: PARTNER_ID, name: "Posto Boa Estrada", types: ["customer"] });
const diesel = aProduct({ id: DIESEL_ID, name: "Diesel S10", category: "fuel", subcategory: "diesel_s10", unit: "liter" });
const soy = aProduct();

function setup() {
  servePartners([posto]);
  serveProducts([diesel, soy]);
  serveCategories([aCategory({ name: "Combustível" })]);
  serveAccounts([anAccount(), aCard({ has_bills: true })]);
  const bodies: unknown[] = [];
  server.use(
    http.post("/input-purchases", async ({ request, response }) => {
      bodies.push(await request.json());
      return response(201).json({ data: anInputPurchase() });
    }),
  );
  return bodies;
}

async function choose(field: string, option: string) {
  await userEvent.click(screen.getByRole("combobox", { name: field }));
  await userEvent.click(await screen.findByRole("option", { name: new RegExp(`^${option}`) }));
}

async function fillHeader() {
  await choose("Fornecedor", "Posto Boa Estrada");
  await userEvent.type(screen.getByRole("textbox", { name: "Nota (opcional)" }), "123456");
  await choose("Categoria", "Combustível");
}

async function fillItem() {
  await choose("Produto do item 1", "Diesel S10");
  await userEvent.type(screen.getByRole("textbox", { name: "Quantidade do item 1" }), "2000");
  await userEvent.type(screen.getByRole("textbox", { name: "Custo total do item 1" }), "1200000");
}

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/ /g, " ");
}

describe("InputPurchaseFormPage", () => {
  beforeEach(() => resetNavigation());

  it("asks for what the nota must have", async () => {
    setup();
    renderPage(<InputPurchaseFormPage />);
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Fornecedor" })).toHaveFocus());
    await userEvent.click(screen.getByRole("button", { name: "Registrar compra de insumos" }));
    expect(await screen.findByText("Corrija os campos marcados para continuar.")).toBeInTheDocument();
    expect(screen.getByText("Escolha o fornecedor.")).toBeInTheDocument();
    expect(screen.getByText("Escolha a categoria.")).toBeInTheDocument();
    expect(screen.getByText("Escolha o produto.")).toBeInTheDocument();
    expect(screen.getByText("Informe o custo. Use R$ 0,00 se não houver.")).toBeInTheDocument();
    expect(screen.getAllByText("O total da compra precisa ser maior que zero.").length).toBeGreaterThan(0);
    expect(screen.getByRole("combobox", { name: "Fornecedor" })).toHaveFocus();
  });

  it("registers the nota with its items and one parcela that follows the total", async () => {
    const bodies = setup();
    const success = vi.spyOn(notify, "success");
    renderPage(<InputPurchaseFormPage />);
    await fillHeader();
    await fillItem();

    expect(plain(screen.getByText(/\/ L$/))).toBe("R$ 6,00 / L");
    expect(plain(screen.getByText(/^Total da compra/, { ignore: "[role=status]" }))).toBe("Total da compra: R$ 12.000,00");
    expect(screen.getByRole("textbox", { name: "Valor da parcela 1" })).toHaveValue("12.000,00");
    expect(
      plain(screen.getByText(/^A conta a pagar será descrita/)),
    ).toMatch(/^A conta a pagar será descrita como “Compra de insumos \(NF 123456\) em \d{2}\/\d{2}\/\d{4}”\.$/);

    await userEvent.click(screen.getByRole("button", { name: "Registrar compra de insumos" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/financeiro/compras-de-insumos/${INPUT_PURCHASE_ID}`));
    expect(success).toHaveBeenCalledWith("Compra de insumos registrada.");
    expect(bodies).toEqual([
      {
        supplier_id: PARTNER_ID,
        purchased_on: todayInBrasilia(),
        category_id: EXPENSE_ID,
        invoice_number: "123456",
        items: [{ product_id: DIESEL_ID, quantity: 2_000_000, cost: 1_200_000 }],
        installments: [{ due_on: todayInBrasilia(), amount: 1_200_000 }],
      },
    ]);
  });

  it("adds the freight of the same nota to what the supplier is paid", async () => {
    const bodies = setup();
    renderPage(<InputPurchaseFormPage />);
    await fillHeader();
    await fillItem();
    await userEvent.click(screen.getByRole("radio", { name: "Na mesma nota" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Valor do frete" }), "100000");
    expect(plain(screen.getByText(/^A pagar ao fornecedor/))).toBe("A pagar ao fornecedor, com o frete: R$ 13.000,00.");
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Valor da parcela 1" })).toHaveValue("13.000,00"));
    await userEvent.click(screen.getByRole("button", { name: "Registrar compra de insumos" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({
      freight: { value: 100_000 },
      installments: [{ due_on: todayInBrasilia(), amount: 1_300_000 }],
    });
  });

  it("sends a carrier's freight apart from the supplier's parcelas", async () => {
    const bodies = setup();
    renderPage(<InputPurchaseFormPage />);
    await fillHeader();
    await fillItem();
    await userEvent.click(screen.getByRole("radio", { name: "De uma transportadora" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Valor do frete" }), "100000");
    await choose("Transportadora", "Posto Boa Estrada");
    await userEvent.click(screen.getByRole("button", { name: "Registrar compra de insumos" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({
      freight: { value: 100_000, carrier_id: PARTNER_ID, due_on: todayInBrasilia() },
      installments: [{ due_on: todayInBrasilia(), amount: 1_200_000 }],
    });
  });

  it("does not offer a carrier's freight without freight:create", () => {
    setup();
    renderPage(<InputPurchaseFormPage />, { membership: restrictedTo("input_purchase:create") });
    expect(screen.getByRole("radio", { name: "Na mesma nota" })).toBeInTheDocument();
    expect(screen.queryByRole("radio", { name: "De uma transportadora" })).not.toBeInTheDocument();
    expect(
      screen.getByText(/Para frete de transportadora, peça a um dono “Fretes: Criar”\.$/),
    ).toBeInTheDocument();
  });

  it("registers a purchase already paid from an account", async () => {
    const bodies = setup();
    renderPage(<InputPurchaseFormPage />);
    await fillHeader();
    await fillItem();
    await userEvent.click(screen.getByRole("radio", { name: "Já foi pago" }));
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Pago com a conta" })).toHaveTextContent("Sicredi Principal"),
    );
    expect(plain(screen.getByText(/^A conta a pagar nasce já paga/))).toMatch(
      /^A conta a pagar nasce já paga: sai R\$ 12\.000,00 da conta Sicredi Principal em \d{2}\/\d{2}\/\d{4}\.$/,
    );
    expect(screen.queryByRole("textbox", { name: "Valor da parcela 1" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Registrar compra de insumos" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ paid_from: { account_id: ACCOUNT_ID, settled_on: todayInBrasilia() } });
    expect(bodies[0]).not.toHaveProperty("installments");
  });

  it("shows a grain product disabled and places the API's grain refusal under the product", async () => {
    setup();
    server.use(
      http.post("/input-purchases", ({ response }) =>
        response(422).json(
          errorBody(
            "product_is_grain",
            "Uma compra de insumos não leva grão: a compra de grão do produtor é registrada em Compras.",
          ),
        ),
      ),
    );
    renderPage(<InputPurchaseFormPage />);
    await userEvent.click(screen.getByRole("combobox", { name: "Produto do item 1" }));
    const option = await screen.findByRole("option", { name: /^Soja/ });
    expect(option).toHaveAttribute("aria-disabled", "true");
    expect(option).toHaveTextContent("É grão: use a compra de grão.");
    await userEvent.keyboard("{Escape}");

    await fillHeader();
    await fillItem();
    await userEvent.click(screen.getByRole("button", { name: "Registrar compra de insumos" }));
    expect(await screen.findByText("Use a compra de grão.")).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Produto do item 1" })).toHaveAttribute("aria-invalid", "true");
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Produto do item 1" })).toHaveFocus());
  });

  it("adds and removes items, focusing the new item's product", async () => {
    setup();
    renderPage(<InputPurchaseFormPage />);
    await userEvent.click(screen.getByRole("button", { name: "Adicionar item" }));
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Produto do item 2" })).toHaveFocus());
    await userEvent.click(screen.getByRole("button", { name: "Remover o item 2" }));
    expect(screen.queryByRole("combobox", { name: "Produto do item 2" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Remover o item 1" })).not.toBeInTheDocument();
  });

  it("registers another, keeping the date and the category", async () => {
    const bodies = setup();
    renderPage(<InputPurchaseFormPage />);
    await fillHeader();
    await fillItem();
    await userEvent.click(screen.getAllByRole("button", { name: "Registrar e adicionar outra" })[0]);
    await waitFor(() => expect(bodies).toHaveLength(1));
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Fornecedor" })).toHaveFocus());
    expect(screen.getByRole("combobox", { name: "Categoria" })).toHaveTextContent("Combustível");
    expect(screen.getByRole("textbox", { name: "Nota (opcional)" })).toHaveValue("");
    expect(screen.getByText("Compra de insumos registrada. Formulário limpo.")).toBeInTheDocument();
    const table = screen.getByRole("table", { name: "Itens" });
    expect(within(table).getByRole("textbox", { name: "Custo total do item 1" })).toHaveValue("");
  });

  it("keeps the button disabled without permission to read the products", () => {
    setup();
    renderPage(<InputPurchaseFormPage />, {
      membership: restrictedTo("input_purchase:create", "partner:read", "category:read"),
    });
    expect(screen.getAllByText("Você não tem permissão para ver os produtos.").length).toBeGreaterThan(0);
    expect(screen.getByRole("button", { name: "Registrar compra de insumos" })).toBeDisabled();
  });
});
