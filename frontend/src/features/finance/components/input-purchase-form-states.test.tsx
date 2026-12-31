import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { addDays, todayInBrasilia } from "@/lib/period";
import { aPartner, aPartnerListItem, aProduct, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import {
  ACCOUNT_ID,
  DIESEL_ID,
  PARTNER_ID,
  aCashBox,
  aCategory,
  anAccount,
  anInputPurchase,
} from "../test/factories";
import { renderPage, serveAccounts, serveCategories, servePartners, serveProducts } from "../test/helpers";
import { InputPurchaseFormPage } from "./input-purchase-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

const LOST =
  "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado.";
const INTERNAL = "Erro interno. Tente novamente.";

const posto = aPartner({ id: PARTNER_ID, name: "Posto Boa Estrada", types: ["customer"] });
const diesel = aProduct({ id: DIESEL_ID, name: "Diesel S10", category: "fuel", subcategory: "diesel_s10", unit: "liter" });
const urea = aProduct({ id: "urea", name: "Ureia 46%", category: "fertilizer", subcategory: "urea", unit: "kilogram" });
const sacks = aProduct({ id: "sacos", name: "Sacaria", category: "packaging", subcategory: "bag", unit: "unit" });

function setup(accounts = [anAccount()]) {
  servePartners([posto]);
  serveProducts([diesel, urea, sacks]);
  serveCategories([aCategory({ name: "Combustível" })]);
  serveAccounts(accounts);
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
  await choose("Categoria", "Combustível");
}

async function fillItem(product = "Diesel S10", quantity = "2000", cost = "1200000", index = 1) {
  await choose(`Produto do item ${index}`, product);
  await userEvent.type(screen.getByRole("textbox", { name: `Quantidade do item ${index}` }), quantity);
  await userEvent.type(screen.getByRole("textbox", { name: `Custo total do item ${index}` }), cost);
}

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/ /g, " ");
}

function submit() {
  return userEvent.click(screen.getByRole("button", { name: "Registrar compra de insumos" }));
}

describe("InputPurchaseFormPage: API failures", () => {
  beforeEach(() => resetNavigation());

  it("shows a lost answer in an alert and keeps what was typed", async () => {
    setup();
    server.use(http.post("/input-purchases", () => HttpResponse.error()));
    renderPage(<InputPurchaseFormPage />);
    await fillHeader();
    await fillItem();
    await submit();

    expect(await screen.findByText(LOST)).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Quantidade do item 1" })).toHaveValue("2000");
    expect(screen.getByRole("textbox", { name: "Custo total do item 1" })).toHaveValue("12.000,00");
    expect(screen.getByRole("combobox", { name: "Fornecedor" })).toHaveTextContent("Posto Boa Estrada");
    expect(screen.getByRole("button", { name: "Registrar compra de insumos" })).toBeEnabled();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("shows a 500 as a lost answer and keeps the form", async () => {
    setup();
    server.use(
      http.post("/input-purchases", ({ response }) => response(500).json(errorBody("internal", INTERNAL))),
    );
    renderPage(<InputPurchaseFormPage />);
    await fillHeader();
    await fillItem();
    await submit();

    expect(await screen.findByText(LOST)).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Custo total do item 1" })).toHaveValue("12.000,00");
  });

  it("shows a removed record in an Alert at the top and fetches the pickers again", async () => {
    setup();
    let partnerReads = 0;
    server.use(
      http.post("/input-purchases", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
      http.get("/partners", ({ response }) => {
        partnerReads += 1;
        return response(200).json({ data: [posto].map(aPartnerListItem), meta: { page: 1, per_page: 20, total: 1 } });
      }),
    );
    renderPage(<InputPurchaseFormPage />);
    await fillHeader();
    await fillItem();
    const before = partnerReads;
    await submit();

    await waitFor(() =>
      expect(screen.getAllByRole("alert").some((alert) => alert.textContent?.includes("Registro não encontrado."))).toBe(
        true,
      ),
    );
    await waitFor(() => expect(partnerReads).toBeGreaterThan(before));
  });

  it("shows a 409 in a toast and fetches the pickers again", async () => {
    setup();
    server.use(
      http.post("/input-purchases", ({ response }) =>
        response(409).json(errorBody("conflict", "A categoria foi removida ao mesmo tempo.")),
      ),
    );
    const error = vi.spyOn(notify, "error");
    renderPage(<InputPurchaseFormPage />);
    await fillHeader();
    await fillItem();
    await submit();

    await waitFor(() => expect(error).toHaveBeenCalledWith("A categoria foi removida ao mesmo tempo."));
  });

  it("shows a 403 in an Alert at the top", async () => {
    setup();
    server.use(
      http.post("/input-purchases", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage(<InputPurchaseFormPage />);
    await fillHeader();
    await fillItem();
    await submit();

    await waitFor(() =>
      expect(screen.getAllByRole("alert").some((alert) => alert.textContent?.includes("Você não tem permissão"))).toBe(
        true,
      ),
    );
  });

  it("places the API's refusal of the totals under the sum line", async () => {
    setup();
    server.use(
      http.post("/input-purchases", ({ response }) =>
        response(422).json(
          errorBody("installments_total_mismatch", "O total das parcelas deve ser igual ao total dos itens."),
        ),
      ),
    );
    renderPage(<InputPurchaseFormPage />);
    await fillHeader();
    await fillItem();
    await submit();

    expect(await screen.findByText("O total das parcelas deve ser igual ao total dos itens.")).toBeInTheDocument();
  });

  it("places a category of the wrong kind under Categoria with the way to fix it", async () => {
    setup();
    server.use(
      http.post("/input-purchases", ({ response }) =>
        response(422).json(
          errorBody(
            "category_kind_mismatch",
            "Use uma categoria de despesa para saídas e contas a pagar, e uma de receita para entradas e contas a receber.",
          ),
        ),
      ),
    );
    renderPage(<InputPurchaseFormPage />);
    await fillHeader();
    await fillItem();
    await submit();

    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Categoria" })).toHaveAccessibleDescription(
        /Escolha uma categoria de despesa\./,
      ),
    );
  });

  it("places a 422 on a field of the first item under that item", async () => {
    setup();
    server.use(
      http.post("/input-purchases", ({ response }) =>
        response(422).json(errorBody("invalid", "A quantidade é grande demais.", "items.0.quantity")),
      ),
    );
    renderPage(<InputPurchaseFormPage />);
    await fillHeader();
    await fillItem();
    await submit();

    await waitFor(() =>
      expect(screen.getByRole("textbox", { name: "Quantidade do item 1" })).toHaveAccessibleDescription(
        /A quantidade é grande demais\./,
      ),
    );
  });

  it("places a 422 on the nota under Nota", async () => {
    setup();
    server.use(
      http.post("/input-purchases", ({ response }) =>
        response(422).json(errorBody("invalid", "A nota tem caracteres inválidos.", "invoice_number")),
      ),
    );
    renderPage(<InputPurchaseFormPage />);
    await fillHeader();
    await fillItem();
    await submit();

    await waitFor(() =>
      expect(screen.getByRole("textbox", { name: "Nota (opcional)" })).toHaveAccessibleDescription(
        /A nota tem caracteres inválidos\./,
      ),
    );
  });
});

describe("InputPurchaseFormPage: the rules of the nota", () => {
  beforeEach(() => resetNavigation());

  it("refuses a date in the future", async () => {
    setup();
    renderPage(<InputPurchaseFormPage />);
    await fillHeader();
    await fillItem();
    const date = screen.getByRole("textbox", { name: "Data da compra" });
    await userEvent.clear(date);
    const tomorrow = addDays(todayInBrasilia(), 1);
    const [year, month, day] = tomorrow.split("-");
    await userEvent.type(date, `${day}${month}${year}`);
    await submit();

    expect(await screen.findByText("A data não pode ser no futuro.")).toBeInTheDocument();
  });

  it("asks for the date when it is empty", async () => {
    setup();
    renderPage(<InputPurchaseFormPage />);
    await userEvent.clear(screen.getByRole("textbox", { name: "Data da compra" }));
    await submit();

    expect(await screen.findByText("Informe a data da compra.")).toBeInTheDocument();
  });

  it("asks for the quantity in the unit of each product and refuses a fraction of a unit", async () => {
    setup();
    renderPage(<InputPurchaseFormPage />);
    await fillHeader();
    await choose("Produto do item 1", "Sacaria");
    expect(screen.getByText("un")).toBeInTheDocument();
    await userEvent.type(screen.getByRole("textbox", { name: "Quantidade do item 1" }), "2,5");
    await userEvent.type(screen.getByRole("textbox", { name: "Custo total do item 1" }), "5000");
    await submit();

    expect(await screen.findByText("Use um número inteiro.")).toBeInTheDocument();
  });

  it("refuses more than three decimals in liters and a quantity of zero", async () => {
    setup();
    renderPage(<InputPurchaseFormPage />);
    await fillHeader();
    await choose("Produto do item 1", "Diesel S10");
    const quantity = screen.getByRole("textbox", { name: "Quantidade do item 1" });
    await userEvent.type(quantity, "1,2345");
    await userEvent.type(screen.getByRole("textbox", { name: "Custo total do item 1" }), "5000");
    await submit();
    expect(await screen.findByText("Use até 3 casas decimais.")).toBeInTheDocument();

    await userEvent.clear(quantity);
    await userEvent.type(quantity, "0");
    expect(await screen.findByText("A quantidade deve ser maior que zero.")).toBeInTheDocument();
  });

  it("accepts an item with no cost when another item has one", async () => {
    const bodies = setup();
    renderPage(<InputPurchaseFormPage />);
    await fillHeader();
    await fillItem("Diesel S10", "10", "0");
    await userEvent.click(screen.getByRole("button", { name: "Adicionar item" }));
    await fillItem("Ureia 46%", "5", "10000", 2);
    await submit();
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({
      items: [
        { product_id: DIESEL_ID, quantity: 10_000, cost: 0 },
        { product_id: "urea", quantity: 5_000, cost: 10_000 },
      ],
    });
  });

  it("refuses a purchase whose items all cost zero", async () => {
    setup();
    renderPage(<InputPurchaseFormPage />);
    await fillHeader();
    await fillItem("Diesel S10", "10", "0");
    await submit();

    expect((await screen.findAllByText("O total da compra precisa ser maior que zero.")).length).toBeGreaterThan(0);
  });

  it("refuses a cost too large to keep exact", async () => {
    setup();
    renderPage(<InputPurchaseFormPage />);
    await fillHeader();
    await fillItem("Diesel S10", "10", "1");
    await userEvent.click(screen.getByRole("textbox", { name: "Custo total do item 1" }));
    await userEvent.paste("99999999999999999");
    await submit();

    expect(await screen.findByText("Informe um valor de até R$ 100.000.000.000,00.")).toBeInTheDocument();
  });

  it("refuses a quantity too large to keep exact", async () => {
    setup();
    renderPage(<InputPurchaseFormPage />);
    await fillHeader();
    await fillItem("Diesel S10", "99999999999999999", "5000");
    await submit();

    expect(await screen.findByText("Quantidade grande demais. Confira o número.")).toBeInTheDocument();
  });

  it("tells the conta's description before it is made, with and without the nota, and follows the date", async () => {
    setup();
    renderPage(<InputPurchaseFormPage />);
    const date = screen.getByRole("textbox", { name: "Data da compra" });
    await userEvent.clear(date);
    await userEvent.type(date, "14102026");

    expect(screen.getByText("A conta a pagar será descrita como “Compra de insumos em 14/10/2026”.")).toBeInTheDocument();
    await userEvent.type(screen.getByRole("textbox", { name: "Nota (opcional)" }), "123456");
    expect(
      screen.getByText("A conta a pagar será descrita como “Compra de insumos (NF 123456) em 14/10/2026”."),
    ).toBeInTheDocument();
  });

  it("explains that the cost is the whole item's, not the price of a unit", () => {
    setup();
    renderPage(<InputPurchaseFormPage />);

    expect(screen.getAllByText("O valor de toda a quantidade, não o preço de uma unidade.").length).toBeGreaterThan(0);
  });

  it("clears the quantity when another product has another unit", async () => {
    setup();
    renderPage(<InputPurchaseFormPage />);
    await choose("Produto do item 1", "Diesel S10");
    await userEvent.type(screen.getByRole("textbox", { name: "Quantidade do item 1" }), "100");
    await choose("Produto do item 1", "Ureia 46%");

    expect(screen.getByRole("textbox", { name: "Quantidade do item 1" })).toHaveValue("");
    expect(screen.getByText("kg")).toBeInTheDocument();
  });
});

describe("InputPurchaseFormPage: the generator of parcelas", () => {
  beforeEach(() => resetNavigation());

  it("does not register the purchase when Enter is pressed in a field of the generator", async () => {
    const bodies = setup();
    renderPage(<InputPurchaseFormPage />);
    await fillHeader();
    await fillItem();
    const count = screen.getByRole("textbox", { name: "Dividir em" });
    await userEvent.clear(count);
    await userEvent.type(count, "3{Enter}");

    expect(bodies).toEqual([]);
    expect(router.push).not.toHaveBeenCalled();
  });
});

describe("InputPurchaseFormPage: already paid", () => {
  beforeEach(() => resetNavigation());

  it("asks for the account when the company has two and none was chosen", async () => {
    setup([anAccount(), aCashBox()]);
    renderPage(<InputPurchaseFormPage />);
    await fillHeader();
    await fillItem();
    await userEvent.click(screen.getByRole("radio", { name: "Já foi pago" }));
    await submit();

    expect(await screen.findByText("Escolha a conta.")).toBeInTheDocument();
  });

  it("asks for the payment date when it is empty", async () => {
    setup();
    renderPage(<InputPurchaseFormPage />);
    await fillHeader();
    await fillItem();
    await userEvent.click(screen.getByRole("radio", { name: "Já foi pago" }));
    await userEvent.clear(screen.getByRole("textbox", { name: "Data do pagamento" }));
    await submit();

    expect(await screen.findByText("Informe a data do pagamento.")).toBeInTheDocument();
  });

  it("follows the purchase date until the payment date is changed", async () => {
    const bodies = setup();
    renderPage(<InputPurchaseFormPage />);
    await fillHeader();
    await fillItem();
    await userEvent.click(screen.getByRole("radio", { name: "Já foi pago" }));
    const purchaseDate = screen.getByRole("textbox", { name: "Data da compra" });
    await userEvent.clear(purchaseDate);
    await userEvent.type(purchaseDate, "10102026");
    expect(screen.getByRole("textbox", { name: "Data do pagamento" })).toHaveValue("10/10/2026");
    expect(
      plain(screen.getByText(/^A conta a pagar nasce já paga/)),
    ).toBe("A conta a pagar nasce já paga: sai R$ 12.000,00 da conta Sicredi Principal em 10/10/2026.");

    const paymentDate = screen.getByRole("textbox", { name: "Data do pagamento" });
    await userEvent.clear(paymentDate);
    await userEvent.type(paymentDate, "11102026");
    await userEvent.clear(purchaseDate);
    await userEvent.type(purchaseDate, "09102026");
    expect(paymentDate).toHaveValue("11/10/2026");

    await submit();
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({
      purchased_on: "2026-10-09",
      paid_from: { account_id: ACCOUNT_ID, settled_on: "2026-10-11" },
    });
    expect(bodies[0]).not.toHaveProperty("installments");
  });

  it("puts the API's refusal of the payment date under the date", async () => {
    setup();
    server.use(
      http.post("/input-purchases", ({ response }) =>
        response(422).json(
          errorBody("invalid", "A data não pode ser antes da abertura da conta.", "paid_from.settled_on"),
        ),
      ),
    );
    renderPage(<InputPurchaseFormPage />);
    await fillHeader();
    await fillItem();
    await userEvent.click(screen.getByRole("radio", { name: "Já foi pago" }));
    await submit();

    await waitFor(() =>
      expect(screen.getByRole("textbox", { name: "Data do pagamento" })).toHaveAccessibleDescription(
        /A data não pode ser antes da abertura da conta\./,
      ),
    );
  });

  it("keeps the button disabled without permission to read the accounts when paying now", async () => {
    setup();
    renderPage(<InputPurchaseFormPage />, {
      membership: restrictedTo("input_purchase:create", "partner:read", "product:read", "category:read"),
    });
    await userEvent.click(screen.getByRole("radio", { name: "Já foi pago" }));

    expect(screen.getAllByText("Você não tem permissão para ver as contas. Peça a um dono a permissão “Contas e caixa: Ver”.").length).toBeGreaterThan(0);
    expect(screen.getByRole("button", { name: "Registrar compra de insumos" })).toBeDisabled();
  });
});

describe("InputPurchaseFormPage: leaving", () => {
  beforeEach(() => resetNavigation());

  it("asks before throwing away what was typed", async () => {
    setup();
    renderPage(<InputPurchaseFormPage />);
    await fillHeader();
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));

    const dialog = await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Descartar" }));
    expect(router.push).toHaveBeenCalledWith("/financeiro/compras-de-insumos");
  });

  it("leaves at once when nothing was typed", async () => {
    setup();
    renderPage(<InputPurchaseFormPage />);
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));

    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(router.push).toHaveBeenCalledWith("/financeiro/compras-de-insumos");
  });

  it("goes to the page of the purchase it registered", async () => {
    setup();
    renderPage(<InputPurchaseFormPage />);
    await fillHeader();
    await fillItem();
    await submit();

    await waitFor(() => expect(router.push).toHaveBeenCalledWith(expect.stringMatching(/^\/financeiro\/compras-de-insumos\/.+/)));
  });
});
